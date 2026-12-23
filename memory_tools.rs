//! Opt-in working-set trimming and cache maintenance.
use crate::monitor::MIB;
use std::{
    collections::VecDeque,
    io::{self, Write},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::SystemInformation::GetLocalTime,
        System::{
            Performance::*, ProcessStatus::*, RemoteDesktop::ProcessIdToSessionId, Threading::*,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
};

pub const WORKING: u8 = 1;
// Fail closed on legacy combinations. A system request must never silently become a session trim.
pub fn target_mask(value: u8) -> u8 {
    if value == WORKING {
        WORKING
    } else {
        0
    }
}
const COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub targets: u8,
    pub threshold_on: bool,
    pub percent: u8,
    pub timer_on: bool,
    pub minutes: u16,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            targets: WORKING,
            threshold_on: false,
            percent: 80,
            timer_on: false,
            minutes: 30,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Memory {
    pub available: u64,
    pub total: u64,
    pub cache: u64,
    pub committed: u64,
    pub limit: u64,
}
impl Memory {
    pub fn read() -> Option<Self> {
        unsafe {
            let mut info: PERFORMANCE_INFORMATION = zeroed();
            info.cb = size_of::<PERFORMANCE_INFORMATION>() as u32;
            if K32GetPerformanceInfo(&mut info, info.cb) == 0 || info.PhysicalTotal == 0 {
                return None;
            }
            let bytes = |pages: usize| (pages as u64).saturating_mul(info.PageSize as u64);
            Some(Self {
                available: bytes(info.PhysicalAvailable),
                total: bytes(info.PhysicalTotal),
                cache: bytes(info.SystemCache),
                committed: bytes(info.CommitTotal),
                limit: bytes(info.CommitLimit),
            })
        }
    }

    pub fn percent(&self) -> f64 {
        (self.total.saturating_sub(self.available)) as f64 * 100. / self.total as f64
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PageLists {
    pub standby: Option<f64>,
    pub modified: Option<f64>,
}

struct PageCounters {
    query: isize,
    counters: [isize; 4],
}

impl PageCounters {
    fn open() -> Self {
        let mut pdh = Self {
            query: 0,
            counters: [0; 4],
        };
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut pdh.query) == 0 {
                let names = [
                    w!("\\Memory\\Standby Cache Core Bytes"),
                    w!("\\Memory\\Standby Cache Normal Priority Bytes"),
                    w!("\\Memory\\Standby Cache Reserve Bytes"),
                    w!("\\Memory\\Modified Page List Bytes"),
                ];
                for (name, counter) in names.into_iter().zip(&mut pdh.counters) {
                    if PdhAddEnglishCounterW(pdh.query, name, 0, counter) != 0 {
                        *counter = 0;
                    }
                }
            }
        }
        pdh
    }

    fn read(&self) -> Option<PageLists> {
        unsafe {
            if self.query == 0 || PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let bytes = |counter| {
                let mut v: PDH_FMT_COUNTERVALUE = zeroed();
                if counter != 0
                    && PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, null_mut(), &mut v) == 0
                    && v.CStatus <= 1
                {
                    let n = v.Anonymous.doubleValue;
                    (n.is_finite() && n >= 0.).then_some(n)
                } else {
                    None
                }
            };
            let [core, normal, reserve, modified] = self.counters.map(bytes);
            Some(PageLists {
                standby: core.zip(normal).zip(reserve).map(|((a, b), c)| a + b + c),
                modified,
            })
        }
    }
}

impl Drop for PageCounters {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Manual,
    Threshold,
    Timer,
}
impl Trigger {
    pub fn label(self) -> &'static str {
        match self {
            Self::Manual => "手动",
            Self::Threshold => "达到阈值",
            Self::Timer => "按时间",
        }
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub trigger: Trigger,
    pub time: String,
    pub single: Option<(u32, u64)>,
    pub resident: Option<(u64, u64)>,
    pub skipped: u32,
    pub observed: Option<(u64, Option<u64>, u64)>,
    faults_before: Option<u32>,
    pub fault_delta: Option<u32>,
    finished: Instant,
    pub trimmed: u32,
    pub denied: u32,
    pub working_error: Option<String>,
    pub work_attempted: bool,
    pub before: Option<Memory>,
    pub after: Option<Memory>,
    pub pages_before: Option<PageLists>,
    pub pages_after: Option<PageLists>,
}
impl Outcome {
    pub fn awaiting(&self) -> bool {
        self.finished.elapsed().as_secs() < 15 && self.observed.is_none()
    }
    pub fn follow_up(&mut self) {
        if self.observed.is_some() || self.after.is_none() {
            return;
        }
        let elapsed = self.finished.elapsed().as_secs();
        if elapsed < 5 {
            return;
        }
        if let Some(m) = Memory::read() {
            let working = self.single.and_then(|(pid, born)| {
                let handle = checked_handle(pid, Some(born), false).ok()?;
                let counters = process_memory(&handle)?;
                self.fault_delta = self
                    .faults_before
                    .map(|n| counters.PageFaultCount.wrapping_sub(n));
                Some(counters.WorkingSetSize as u64)
            });
            self.observed = Some((m.available, working, elapsed));
        }
    }

    pub fn change_mib(&self) -> Option<f64> {
        Some((self.after?.available as f64 - self.before?.available as f64) / MIB)
    }

    pub fn page_changes(&self) -> Option<String> {
        let (before, after) = (self.pages_before?, self.pages_after?);
        let standby = before
            .standby
            .zip(after.standby)
            .map(|(a, b)| format!("待机页 {:.0} → {:.0} MiB", a / MIB, b / MIB));
        let modified = before
            .modified
            .zip(after.modified)
            .map(|(a, b)| format!("修改页 {:.1} → {:.1} MiB", a / MIB, b / MIB));
        if standby.is_none() && modified.is_none() {
            return None;
        }
        Some(
            [standby, modified]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
        )
    }

    pub fn summary(&self) -> String {
        let mut results = Vec::new();
        if self.work_attempted {
            results.push(if let Some(err) = &self.working_error {
                format!("工作集 {err}")
            } else if let Some((pid, _)) = self.single {
                match self.resident {
                    Some((a, b)) => format!(
                        "PID {pid}  ·  工作集 {:.1} → {:.1} MiB",
                        a as f64 / MIB,
                        b as f64 / MIB
                    ),
                    None => format!("PID {pid}  ·  已修剪，工作集读数不可用"),
                }
            } else {
                format!(
                    "已修剪 {}  ·  已排除 {}  ·  跳过 {}",
                    self.trimmed, self.skipped, self.denied
                )
            });
        }
        results.join(" · ")
    }

    pub fn has_failure(&self) -> bool {
        self.working_error.is_some()
    }
}

pub struct Cleaner {
    pub options: Options,
    pub history: VecDeque<Outcome>,
    pub history_open: bool,
    pub scroll: crate::scroll::Scroll,
    pub excluded: Vec<String>,
    pub pages: Option<PageLists>,
    live: Option<PageCounters>,
    pub state: Option<Memory>,
    work: Option<Receiver<Outcome>>,
    armed: bool,
    since: Instant,
    last_start: Option<Instant>,
    pub failed: bool,
}
impl Cleaner {
    pub fn new() -> Self {
        Self {
            options: Options::default(),
            history: VecDeque::new(),
            history_open: false,
            scroll: Default::default(),
            excluded: Vec::new(),
            pages: None,
            live: None,
            state: None,
            work: None,
            armed: true,
            since: Instant::now(),
            last_start: None,
            failed: false,
        }
    }

    pub fn busy(&self) -> bool {
        self.work.is_some()
    }

    pub fn armed_again(&mut self) {
        self.since = Instant::now();
        self.armed = true;
    }

    pub fn running_auto(&self) -> bool {
        self.options.threshold_on || self.options.timer_on
    }

    pub fn observe_pages(&mut self, show: bool) {
        if show {
            self.pages = self.live.get_or_insert_with(PageCounters::open).read();
        } else {
            self.live = None;
            self.pages = None;
        }
    }
    pub fn pending(&self) -> bool {
        self.history
            .iter()
            .take_while(|r| r.finished.elapsed().as_secs() < 15)
            .any(|r| r.after.is_some() && r.observed.is_none())
    }
    pub fn record(&mut self, done: Outcome) {
        self.state = done.after.or(self.state);
        self.history.push_front(done);
        self.history.truncate(100);
        self.scroll
            .layout(169., 368., self.history.len() as f32 * 92.);
        self.scroll.jump(0.);
    }
    pub fn write_history(&self, mut out: impl Write) -> io::Result<usize> {
        writeln!(out,"\u{feff}local_time,trigger,pid,trimmed,protected,skipped,available_before_B,available_after_B,available_followup_B,followup_s,working_before_B,working_after_B,working_followup_B,standby_before_B,standby_after_B,modified_before_B,modified_after_B,process_page_faults_delta,result\r")?;
        let field = |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or_default();
        for r in self.history.iter().rev() {
            let mut line = vec![
                r.time.clone(),
                r.trigger.label().into(),
                field(r.single.map(|p| p.0 as u64)),
                r.trimmed.to_string(),
                r.skipped.to_string(),
                r.denied.to_string(),
            ];
            line.extend(
                [
                    r.before.map(|m| m.available),
                    r.after.map(|m| m.available),
                    r.observed.map(|x| x.0),
                    r.observed.map(|x| x.2),
                    r.resident.map(|x| x.0),
                    r.resident.map(|x| x.1),
                    r.observed.and_then(|x| x.1),
                    r.pages_before.and_then(|p| p.standby).map(|n| n as u64),
                    r.pages_after.and_then(|p| p.standby).map(|n| n as u64),
                    r.pages_before.and_then(|p| p.modified).map(|n| n as u64),
                    r.pages_after.and_then(|p| p.modified).map(|n| n as u64),
                    r.fault_delta.map(u64::from),
                ]
                .map(field),
            );
            writeln!(
                out,
                "{},\"{}\"\r",
                line.join(","),
                r.summary().replace('"', "\"\"")
            )?;
        }
        out.flush()?;
        Ok(self.history.len())
    }

    pub fn refresh(&mut self) {
        self.state = Memory::read();
        for item in self
            .history
            .iter_mut()
            .take_while(|r| r.finished.elapsed().as_secs() < 15)
        {
            item.follow_up();
        }
        if let Some(work) = &self.work {
            match work.try_recv() {
                Ok(done) => {
                    self.record(done);
                    self.work = None;
                    self.failed = false;
                }
                Err(TryRecvError::Disconnected) => {
                    self.work = None;
                    self.failed = true;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
    }

    pub fn automatic(&mut self, now: Instant) {
        if self.busy() || !self.running_auto() {
            return;
        }
        let pct = self.state.map(|m| m.percent());
        if pct.is_some_and(|p| p <= f64::from(self.options.percent.saturating_sub(5))) {
            self.armed = true;
        }
        if let Some(t) = self.due(now, pct) {
            self.start(t);
        }
    }

    fn due(&self, now: Instant, pct: Option<f64>) -> Option<Trigger> {
        if self
            .last_start
            .is_some_and(|last| now.duration_since(last) < COOLDOWN)
        {
            return None;
        }
        if self.options.threshold_on
            && self.armed
            && pct.is_some_and(|v| v >= f64::from(self.options.percent))
        {
            return Some(Trigger::Threshold);
        }
        (self.options.timer_on
            && now.duration_since(self.since)
                >= Duration::from_secs(u64::from(self.options.minutes) * 60))
        .then_some(Trigger::Timer)
    }

    pub fn chosen_targets(&self, _cause: Trigger) -> u8 {
        target_mask(self.options.targets)
    }
    pub fn start(&mut self, cause: Trigger) {
        self.launch(cause, None);
    }
    pub fn single(&mut self, pid: u32, born: u64) {
        self.launch(Trigger::Manual, Some((pid, born)));
    }
    fn launch(&mut self, cause: Trigger, single: Option<(u32, u64)>) {
        let options = if single.is_some() {
            WORKING
        } else {
            self.chosen_targets(cause)
        };
        if self.busy() || options == 0 {
            return;
        }
        let exclude = self.excluded.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let launch = std::thread::Builder::new()
            .name("memory-cleanup".into())
            .spawn(move || {
                let _ = tx.send(clean(options, cause, single, &exclude));
            });
        self.last_start = Some(Instant::now());
        self.since = Instant::now();
        if cause == Trigger::Threshold {
            self.armed = false;
        }
        if launch.is_ok() {
            self.work = Some(rx);
            self.failed = false;
        } else {
            self.failed = true;
        }
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn checked_handle(pid: u32, born: Option<u64>, trim: bool) -> Result<Handle, &'static str> {
    unsafe {
        let own = GetCurrentProcessId();
        let (mut current, mut target) = (0, 0);
        if pid == 0
            || pid == own
            || ProcessIdToSessionId(own, &mut current) == 0
            || ProcessIdToSessionId(pid, &mut target) == 0
            || current != target
        {
            return Err("只允许处理本会话中的其他程序");
        }
        let h = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | if trim { PROCESS_SET_QUOTA } else { 0 },
            0,
            pid,
        );
        if h.is_null() {
            return Err("进程已退出或权限不足");
        }
        let handle = Handle(h);
        if ProcessIdToSessionId(pid, &mut target) == 0 || target != current {
            return Err("进程会话已改变");
        }
        let mut critical = 0;
        if IsProcessCritical(h, &mut critical) == 0 || critical != 0 {
            return Err("关键进程或无法确认进程状态");
        }
        if let Some(expected) = born {
            let (mut b, mut e, mut k, mut u) = (zeroed(), zeroed(), zeroed(), zeroed());
            if GetProcessTimes(h, &mut b, &mut e, &mut k, &mut u) == 0
                || (((b.dwHighDateTime as u64) << 32) | b.dwLowDateTime as u64) != expected
            {
                return Err("进程已更换，请重新选择");
            }
        }
        Ok(handle)
    }
}

fn process_memory(h: &Handle) -> Option<PROCESS_MEMORY_COUNTERS> {
    unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS = zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        (K32GetProcessMemoryInfo(h.0, &mut m, m.cb) != 0).then_some(m)
    }
}

fn protected(handle: &Handle, excluded: &[String]) -> bool {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle.0, 0, path.as_mut_ptr(), &mut len) } == 0 {
        return true;
    }
    let text = String::from_utf16_lossy(&path[..len as usize]);
    let name = text.rsplit('\\').next().unwrap_or_default().to_lowercase();
    excluded.contains(&name)
}

fn local_stamp() -> String {
    let mut t: SYSTEMTIME = unsafe { zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

fn session_pids() -> io::Result<Vec<u32>> {
    unsafe {
        let own = GetCurrentProcessId();
        let mut session = 0;
        if ProcessIdToSessionId(own, &mut session) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut pids = vec![0u32; 1024];
        loop {
            let capacity = (pids.len() * size_of::<u32>()) as u32;
            let mut filled = 0;
            if K32EnumProcesses(pids.as_mut_ptr(), capacity, &mut filled) == 0 {
                return Err(io::Error::last_os_error());
            }
            if filled < capacity {
                pids.truncate(filled as usize / size_of::<u32>());
                break;
            }
            if pids.len() >= 65536 {
                return Err(io::Error::other("进程列表超过可处理范围"));
            }
            pids.resize(pids.len() * 2, 0);
        }
        pids.retain(|&pid| {
            let mut other = 0;
            pid != 0 && pid != own && ProcessIdToSessionId(pid, &mut other) != 0 && other == session
        });
        Ok(pids)
    }
}

fn eligible_background(resident: Option<usize>) -> bool {
    resident.is_some_and(|n| n >= 64 * 1024 * 1024)
}
fn clean(
    targets: u8,
    trigger: Trigger,
    single: Option<(u32, u64)>,
    excluded: &[String],
) -> Outcome {
    let targets = target_mask(targets);
    let mut done = Outcome {
        trigger,
        time: local_stamp(),
        single,
        faults_before: None,
        fault_delta: None,
        resident: None,
        skipped: 0,
        observed: None,
        finished: Instant::now(),
        trimmed: 0,
        denied: 0,
        working_error: None,
        work_attempted: false,
        before: Memory::read(),
        after: None,
        pages_before: None,
        pages_after: None,
    };
    if targets == 0 {
        done.working_error = Some("未授权的回收范围".into());
        return done;
    }
    if targets & WORKING != 0 {
        done.work_attempted = true;
        match single
            .map(|(pid, _)| Ok(vec![pid]))
            .unwrap_or_else(session_pids)
        {
            Ok(pids) => {
                for pid in pids {
                    let mut foreground = 0;
                    if trigger != Trigger::Manual {
                        unsafe {
                            GetWindowThreadProcessId(GetForegroundWindow(), &mut foreground);
                        }
                    }
                    if foreground == pid {
                        done.skipped += 1;
                        continue;
                    }
                    let h = match checked_handle(pid, single.map(|p| p.1), true) {
                        Ok(h) => h,
                        Err(reason) => {
                            if single.is_some() {
                                done.working_error = Some(reason.into());
                            }
                            done.denied += 1;
                            continue;
                        }
                    };
                    if protected(&h, excluded) {
                        done.skipped += 1;
                        if single.is_some() {
                            done.working_error = Some("受保护或程序名读取失败".into());
                        }
                        continue;
                    }
                    let before = if single.is_some() || trigger != Trigger::Manual {
                        process_memory(&h)
                    } else {
                        None
                    };
                    if trigger != Trigger::Manual
                        && !eligible_background(before.as_ref().map(|m| m.WorkingSetSize))
                    {
                        done.skipped += 1;
                        continue;
                    }
                    if single.is_some() {
                        done.faults_before = before.as_ref().map(|m| m.PageFaultCount);
                    }
                    if unsafe { K32EmptyWorkingSet(h.0) } != 0 {
                        done.trimmed += 1;
                        if single.is_some() {
                            done.resident = before.and_then(|a| {
                                process_memory(&h)
                                    .map(|b| (a.WorkingSetSize as u64, b.WorkingSetSize as u64))
                            });
                        }
                    } else {
                        done.denied += 1;
                        if single.is_some() {
                            done.working_error =
                                Some(format!("修剪失败（{}）", unsafe { GetLastError() }));
                        }
                    }
                }
                if done.trimmed == 0 && done.working_error.is_none() {
                    done.working_error = Some("没有可处理的进程".into());
                }
            }
            Err(e) => done.working_error = Some(format!("错误 {}", e.raw_os_error().unwrap_or(0))),
        }
    }
    done.finished = Instant::now();
    done.after = Memory::read();
    done
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn automatic_cooldown_and_trigger_priority() {
        let now = Instant::now();
        let mut c = Cleaner::new();
        assert_eq!(c.due(now, Some(99.)), None);
        c.options.threshold_on = true;
        assert_eq!(c.due(now, Some(81.)), Some(Trigger::Threshold));
        c.armed = false;
        assert_eq!(c.due(now, Some(99.)), None);
        c.options.timer_on = true;
        c.options.minutes = 5;
        let future = now + Duration::from_secs(301);
        assert_eq!(c.due(future, None), Some(Trigger::Timer));
        c.last_start = Some(future - Duration::from_secs(20));
        assert_eq!(c.due(future, Some(99.)), None);
    }

    #[test]
    fn skips_small_or_unreadable_background_tasks() {
        assert!(!eligible_background(None));
        assert!(!eligible_background(Some(64 * 1024 * 1024 - 1)));
        assert!(eligible_background(Some(64 * 1024 * 1024)));
    }

    #[test]
    fn no_legacy_scope_can_reach_any_cleanup_mode() {
        let mut c = Cleaner::new();
        for bits in 0..=u8::MAX {
            c.options.targets = bits;
            for cause in [Trigger::Manual, Trigger::Threshold, Trigger::Timer] {
                assert_eq!(
                    c.chosen_targets(cause),
                    if bits == WORKING { WORKING } else { 0 }
                );
            }
        }
    }

    #[test]
    fn rejected_scope_cannot_fall_back_to_session() {
        for scope in [0, 2, 3, 8, 16, 32, 63, 255] {
            let out = clean(scope, Trigger::Manual, Some((0, 0)), &[]);
            assert!(out.has_failure() && !out.work_attempted && out.trimmed == 0);
        }
    }

    #[test]
    fn session_toggle_never_enables_legacy_scopes() {
        assert_eq!(target_mask(WORKING), WORKING);
        assert_eq!(target_mask(0), 0);
        assert_eq!(target_mask(63), 0);
    }

    #[test]
    #[ignore]
    fn live_memory_lists() {
        let lists = PageCounters::open()
            .read()
            .expect("PDH Memory counters unavailable");
        assert!(lists.standby.is_some() && lists.modified.is_some());
        println!(
            "Standby bytes {:?}, modified bytes {:?}",
            lists.standby, lists.modified
        );
    }

    #[test]
    #[ignore]
    fn real_working_set_trim() {
        trim_fixture();
    }

    pub(crate) fn trim_fixture() -> Outcome {
        let mut child = std::process::Command::new("build/memory-fixture.exe")
            .spawn()
            .unwrap();
        fn resident(pid: u32) -> Option<usize> {
            unsafe {
                let p = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
                if p.is_null() {
                    return None;
                }
                let h = Handle(p);
                let mut m: PROCESS_MEMORY_COUNTERS = zeroed();
                m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                if K32GetProcessMemoryInfo(h.0, &mut m, m.cb) != 0 {
                    Some(m.WorkingSetSize)
                } else {
                    None
                }
            }
        }
        let mut before = 0;
        for _ in 0..75 {
            std::thread::sleep(Duration::from_millis(50));
            before = resident(child.id()).unwrap_or(0);
            if before >= 120 * 1024 * 1024 {
                break;
            }
        }
        let born = crate::processes::Panel::new(1)
            .find_pid(child.id())
            .unwrap()
            .born;
        let id = Some((child.id(), born));
        assert!(checked_handle(child.id(), Some(born + 1), true).is_err());
        let blocked = clean(WORKING, Trigger::Manual, id, &["memory-fixture.exe".into()]);
        assert_eq!((blocked.trimmed, blocked.skipped), (0, 1));
        let done = clean(WORKING, Trigger::Manual, id, &[]);
        assert!(done.resident.is_some());
        let after = resident(child.id());
        let still_running = child.try_wait().unwrap().is_none();
        let _ = child.kill();
        let _ = child.wait();
        let after = after.expect("Could not read the post-trim working set");
        println!(
            "Fixture working set: {:.2} -> {:.2} MiB. System available delta: {:?} MiB",
            before as f64 / MIB,
            after as f64 / MIB,
            done.change_mib()
        );
        assert!(
            still_running
                && before >= 120 * 1024 * 1024
                && before.saturating_sub(after) > 100 * 1024 * 1024
        );
        assert_eq!(done.trimmed, 1);
        done
    }
}

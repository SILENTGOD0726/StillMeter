//! Live process view and bounded, local-only historical rankings. No per-process handles are retained between samples.
use crate::{
    canvas::*,
    monitor::{GIB, MIB},
    view::{compact, NONE},
};
use std::{
    collections::HashMap,
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    time::Instant,
};
use windows_sys::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation},
    Win32::{
        Foundation::*,
        System::{Threading::*, WindowsProgramming::SYSTEM_PROCESS_INFORMATION as Record},
        UI::WindowsAndMessaging::*,
    },
};

const TOP: f32 = 178.;
const HEIGHT: f32 = 352.;
const ROW: f32 = 44.;
#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub pid: u32,
    pub born: u64,
    cpu: u64,
    read: u64,
    write: u64,
    values: [f64; 4],
    pub window: bool,
    local_session: bool,
}
#[derive(Clone)]
pub struct Closed {
    pub row: Row,
    pub path: PathBuf,
}
pub struct Panel {
    job: Option<crate::workers::Job<(Instant, Option<Vec<Row>>)>>,
    rows: Vec<Row>,
    last: Option<Instant>,
    pub sort: usize,
    pub scroll: crate::scroll::Scroll,
    pub selection: Option<(u32, u64)>,
    pub closed: bool,
    pub apps: bool,
    pub error: bool,
    pub query: String,
    pub searching: bool,
}
unsafe extern "system" fn visible(h: HWND, data: LPARAM) -> i32 {
    if IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() && GetWindowTextLengthW(h) > 0 {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let set = &mut *(data as *mut HashMap<u32, HWND>);
        set.entry(pid).or_insert(h);
    }
    1
}
fn windows() -> HashMap<u32, HWND> {
    let mut map = HashMap::new();
    unsafe {
        EnumWindows(
            Some(visible),
            (&mut map as *mut HashMap<u32, HWND>) as isize,
        );
    }
    map
}
fn snapshot() -> Option<Vec<Row>> {
    enumerate(true)
}
fn enumerate(include_windows: bool) -> Option<Vec<Row>> {
    unsafe {
        // The x64 NT layout places creation/user/kernel times at bytes 32, 40 and 48.
        // The public Windows binding names these slots Reserved1 and Reserved7.
        if size_of::<Record>() != 256 {
            return None;
        }
        let mut buffer = vec![0u64; 131072];
        let mut needed = 0;
        loop {
            let len = (buffer.len() * 8) as u32;
            let status = NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                len,
                &mut needed,
            );
            if status >= 0 {
                break;
            }
            if needed <= len || needed > 64 * 1024 * 1024 {
                return None;
            }
            buffer.resize((needed as usize + 65536) / 8, 0);
        }
        let mut result = Vec::new();
        let mut session = 0;
        let known_session = windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(
            GetCurrentProcessId(),
            &mut session,
        ) != 0;
        if !include_windows && !known_session {
            return None;
        }
        let visible = if include_windows {
            windows()
        } else {
            HashMap::new()
        };
        let base = buffer.as_ptr() as usize;
        let end = base + (needed as usize).min(buffer.len() * 8);
        let mut offset = 0;
        loop {
            if base + offset + size_of::<Record>() > end || offset % 8 != 0 {
                return None;
            }
            let r = &*(buffer.as_ptr().cast::<u8>().add(offset).cast::<Record>());
            let pid = r.UniqueProcessId as u32;
            let start = r.ImageName.Buffer as usize;
            if pid != 0
                && (include_windows || r.SessionId == session)
                && start >= base
                && start % 2 == 0
                && start.saturating_add(r.ImageName.Length as usize) <= end
            {
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(
                    r.ImageName.Buffer,
                    r.ImageName.Length as usize / 2,
                ));
                let name = if include_windows
                    || (name.len() <= 80
                        && !name.contains(['/', '\\'])
                        && !name.chars().any(char::is_control))
                {
                    name
                } else {
                    name.rsplit(['/', '\\'])
                        .next()
                        .unwrap_or("")
                        .chars()
                        .filter(|ch| !ch.is_control())
                        .take(80)
                        .collect()
                };
                let time = |i: usize| u64::from_le_bytes(r.Reserved1[i..i + 8].try_into().unwrap());
                result.push(Row {
                    name,
                    pid,
                    born: time(24),
                    local_session: known_session && r.SessionId == session,
                    cpu: time(32) + time(40),
                    read: r.Reserved7[3] as u64,
                    write: r.Reserved7[4] as u64,
                    values: [f64::NAN, r.WorkingSetSize as f64, f64::NAN, f64::NAN],
                    window: visible.contains_key(&pid)
                        && pid != GetCurrentProcessId()
                        && r.SessionId != 0,
                });
            }
            if r.NextEntryOffset == 0 {
                break;
            }
            if (r.NextEntryOffset as usize) < size_of::<Record>() {
                return None;
            }
            offset += r.NextEntryOffset as usize;
        }
        Some(result)
    }
}

#[derive(Clone)]
pub struct Top {
    pub start: Instant,
    pub end: Instant,
    pub groups: [Vec<(String, f64)>; 3],
}
#[derive(Default)]
pub struct Tracker {
    prior: Option<(Instant, Vec<Row>)>,
    attempt: Option<Instant>,
}
impl Tracker {
    pub fn sample(&mut self, s: &mut crate::monitor::Sample) {
        if s.gap {
            *self = Self::default();
        }
        if self
            .attempt
            .is_some_and(|t| s.tick.saturating_duration_since(t).as_millis() < 900)
        {
            return;
        }
        self.attempt = Some(s.tick);
        let Some(rows) = enumerate(false) else {
            self.prior = None;
            return;
        };
        if let Some((start, prev)) = &self.prior {
            let cores = unsafe { GetActiveProcessorCount(0xffff) }.max(1);
            s.top = rank(*start, s.tick, prev, &rows, cores, s.period_ms).map(std::sync::Arc::new);
        }
        self.prior = Some((s.tick, rows));
    }
}
fn rank(
    start: Instant,
    end: Instant,
    prev: &[Row],
    rows: &[Row],
    cores: u32,
    period_ms: u32,
) -> Option<Top> {
    let dt = end.checked_duration_since(start)?.as_secs_f64();
    let max_gap = (period_ms as f64 * 0.003 + 1.).max(2.);
    if !(0.5..=max_gap).contains(&dt) || cores == 0 {
        return None;
    }
    let old: HashMap<_, _> = prev.iter().map(|r| ((r.pid, r.born), r)).collect();
    let mut groups: [Vec<(&str, f64)>; 3] = std::array::from_fn(|_| Vec::with_capacity(5));
    for r in rows {
        let last = old.get(&(r.pid, r.born));
        let cpu = last
            .and_then(|o| r.cpu.checked_sub(o.cpu))
            .map(|v| (v as f64 / (dt * 100000. * cores as f64)).min(100.));
        let io = last.and_then(|o| {
            Some((r.read.checked_sub(o.read)? as f64 + r.write.checked_sub(o.write)? as f64) / dt)
        });
        for (g, v) in groups.iter_mut().zip([cpu, Some(r.values[1]), io]) {
            let Some(v) = v.filter(|v| v.is_finite() && *v > 0.) else {
                continue;
            };
            let pos = g.partition_point(|item| item.1 >= v);
            if pos < 5 {
                if g.len() == 5 {
                    g.pop();
                }
                g.insert(pos, (&r.name, v));
            }
        }
    }
    let groups = groups.map(|rows| {
        rows.into_iter()
            .map(|(name, v)| (name.to_owned(), v))
            .collect()
    });
    Some(Top { start, end, groups })
}
impl crate::App {
    pub fn ranked(&self) -> Option<&Top> {
        let at = self.review_sample()?.tick;
        let i = self.data.partition_point(|s| s.tick < at);
        for s in self.data.iter().skip(i).take_while(|s| {
            s.tick.duration_since(at).as_millis() <= (u128::from(s.period_ms) * 3 + 1000).max(2000)
        }) {
            if s.gap {
                break;
            }
            if let Some(t) = &s.top {
                return (t.start < at && at <= t.end).then_some(t);
            }
        }
        None
    }
}
#[cfg(test)]
mod history_tests {
    use super::*;
    fn item(pid: u32, cpu: u64, read: u64) -> Row {
        Row {
            name: format!("sample{pid}.exe"),
            pid,
            born: 1,
            cpu,
            read,
            write: 0,
            values: [0., pid as f64 * 1024., 0., 0.],
            window: false,
            local_session: true,
        }
    }
    #[test]
    fn pause_discards_pending_process_rows_and_restarts_rates() {
        use std::time::Duration;
        let mut p = Panel::empty(0);
        let t = Instant::now();
        let at = |seconds| t + Duration::from_secs(seconds);
        p.apply(t, Some(vec![item(42, 0, 0)]));
        p.apply(at(2), Some(vec![item(42, 200_000, 8192)]));
        p.selection = Some((42, 1));
        p.query = "sample42".into();
        p.searching = true;
        let before = p.selected().unwrap().values;
        assert_eq!(before[2], 4096.);
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        p.job = crate::workers::Job::start(
            std::ptr::null_mut(),
            crate::workers::PROCESSES,
            move || {
                let _ = rx.recv();
                (t, Some(vec![item(42, 0, 0)]))
            },
        );
        assert!(p.refreshing());
        p.reset_baseline(true);
        assert!(!p.refreshing());
        tx.send(()).unwrap();
        assert_eq!(p.selected().unwrap().values, before);

        // A manual refresh in the paused frame picker must not bridge the pause either.
        p.apply(at(20), Some(vec![item(42, 900_000, 700_000)]));
        p.reset_baseline(false);
        let no_rates = |panel: &Panel| {
            let values = panel.selected().unwrap().values;
            assert_eq!(values[1], before[1]);
            assert!([0, 2, 3].into_iter().all(|i| values[i].is_nan()));
            assert_eq!(panel.query, "sample42");
            assert!(panel.searching);
        };
        no_rates(&p);
        p.apply(at(32), Some(vec![item(42, 1_000_000, 1_000_000)]));
        no_rates(&p);
        p.apply(at(34), Some(vec![item(42, 1_000_000, 1_000_024)]));
        let resumed = p.selected().unwrap().values;
        assert_eq!((resumed[0], resumed[2], resumed[3]), (0., 12., 0.));
    }
    #[test]
    fn process_rates_require_matching_identity_and_increasing_counters() {
        use std::time::Duration;
        let mut p = Panel::empty(1);
        let t = Instant::now();
        p.apply(t, Some(vec![item(42, 100, 100)]));
        let mut reused = item(42, 200, 200);
        reused.born = 2;
        p.apply(t + Duration::from_secs(2), Some(vec![reused.clone()]));
        assert!(p.rows[0].values[0].is_nan() && p.rows[0].values[2].is_nan());
        reused.read = 10;
        p.apply(t + Duration::from_secs(4), Some(vec![reused]));
        assert!(p.rows[0].values[2].is_nan());
        assert_eq!(p.rows[0].values[0], 0.);
    }
    #[test]
    fn picker_keeps_same_session_only_and_distinguishes_equal_names() {
        let mut p = Panel::empty(0);
        p.rows = vec![
            item(200001, 0, 0),
            item(200002, 0, 0),
            item(200003, 0, 0),
            item(std::process::id(), 0, 0),
            item(200004, 0, 0),
        ];
        for r in &mut p.rows {
            r.name = "ExampleGame.exe".into();
            r.window = true;
        }
        p.rows[1].window = false;
        p.rows[2].local_session = false;
        p.rows[4].born = 0;
        assert_eq!(p.targets(false).count(), 1);
        assert_eq!(p.targets(true).nth(1).unwrap().pid, 200002);
        assert_eq!(p.targets(true).count(), 2);
        assert!(!p.type_filter('x'));
        p.searching = true;
        for c in "eXamPle".chars() {
            assert!(p.type_filter(c));
        }
        assert_eq!(p.targets(true).count(), 2);
        p.query = "200002".into();
        assert_eq!(p.targets(false).count(), 0);
        assert_eq!(p.targets(true).count(), 1);
        assert!(p.type_filter('\u{8}'));
        assert_eq!(p.targets(true).count(), 2);
    }
    #[test]
    fn pid_reuse_missing_baseline_and_resets_cannot_create_spikes() {
        let start = Instant::now();
        let old = vec![item(1, 100, 100), item(2, 200, 100), item(3, 400, 800)];
        let mut now = vec![
            item(1, 1_000_100, 900),
            item(2, 3_000_000, 9000),
            item(3, 1, 1),
            item(4, 999, 9000),
        ];
        now[1].born = 2;
        let top = rank(
            start,
            start + std::time::Duration::from_secs(1),
            &old,
            &now,
            2,
            1000,
        )
        .unwrap();
        for interval in [10, 60] {
            let t = rank(
                start,
                start + std::time::Duration::from_secs(interval),
                &old,
                &now,
                2,
                interval as u32 * 1000,
            )
            .unwrap();
            assert_eq!(t.groups[0][0].1, 5. / interval as f64);
        }
        assert_eq!(top.groups[0], vec![("sample1.exe".into(), 5.)]);
        assert_eq!(top.groups[1][0].0, "sample4.exe");
        assert_eq!(top.groups[2], vec![("sample1.exe".into(), 800.)]);
        assert!(rank(
            start,
            start + std::time::Duration::from_secs(9),
            &old,
            &now,
            2,
            1000
        )
        .is_none());
    }
    #[test]
    fn real_windows_snapshot_is_bounded_and_not_exported() {
        let mut tracker = Tracker::default();
        let mut m = crate::monitor::Monitor::new();
        let mut frame = m.sample();
        tracker.sample(&mut frame);
        assert!(frame.top.is_none());
        std::thread::sleep(std::time::Duration::from_millis(950));
        let mut f = m.sample();
        tracker.sample(&mut f);
        let top = f.top.as_ref().unwrap();
        assert!((1..=5).contains(&top.groups[1].len()));
        for (n, _) in top.groups.iter().flatten() {
            assert!(!n.contains(['\\', '/']));
        }
        let mut csv = vec![];
        crate::monitor::csv(&crate::monitor::History::from([f]), &mut csv).unwrap();
        assert!(!String::from_utf8(csv)
            .unwrap()
            .to_lowercase()
            .contains(".exe"));
    }
}
impl Panel {
    #[cfg(test)]
    pub fn new(sort: usize) -> Self {
        let mut p = Self::empty(sort);
        p.refresh();
        p
    }
    pub fn open(hwnd: HWND, sort: usize) -> Self {
        let mut p = Self::empty(sort);
        p.request(hwnd);
        p
    }
    fn empty(sort: usize) -> Self {
        Self {
            job: None,
            rows: Vec::new(),
            last: None,
            sort,
            scroll: Default::default(),
            selection: None,
            closed: false,
            apps: false,
            error: false,
            query: String::new(),
            searching: false,
        }
    }
    pub fn targets(&self, all: bool) -> impl Iterator<Item = &Row> {
        let me = std::process::id();
        let q = self.query.trim().to_lowercase();
        let by_pid = !q.is_empty() && q.bytes().all(|b| b.is_ascii_digit());
        self.rows.iter().filter(move |r| {
            r.local_session
                && r.pid != me
                && r.born != 0
                && (all || r.window)
                && (q.is_empty()
                    || r.name.to_lowercase().contains(&q)
                    || (by_pid && r.pid.to_string().contains(&q)))
        })
    }
    pub fn type_filter(&mut self, ch: char) -> bool {
        if !self.searching {
            return false;
        }
        if ch == '\u{8}' {
            return self.query.pop().is_some();
        }
        if ch.is_control() || self.query.chars().count() >= 48 {
            return false;
        }
        self.query.push(ch);
        true
    }
    pub fn refreshing(&self) -> bool {
        self.job.is_some()
    }
    pub fn selected(&self) -> Option<&Row> {
        let key = self.selection?;
        self.rows
            .iter()
            .find(|r| (r.pid, r.born) == key && !self.closed)
    }
    #[cfg(test)]
    pub fn find_pid(&self, pid: u32) -> Option<&Row> {
        self.rows.iter().find(|r| r.pid == pid)
    }
    pub fn reset_baseline(&mut self, paused: bool) {
        // Drop the receiver before the next request. A late notification can only
        // poll the new job, never install a pre-pause snapshot as its baseline.
        self.job = None;
        self.last = None;
        if !paused {
            for r in &mut self.rows {
                r.values = [f64::NAN, r.values[1], f64::NAN, f64::NAN];
            }
        }
    }
    pub fn request(&mut self, hwnd: HWND) {
        if self.job.is_none() {
            self.job = crate::workers::Job::start(hwnd, crate::workers::PROCESSES, || {
                let rows = snapshot();
                (Instant::now(), rows)
            });
            self.error = self.job.is_none();
        }
    }
    pub fn needs_initial(&self) -> bool {
        self.rows.is_empty() && !self.error
    }
    pub fn receive(&mut self, paused: bool) {
        if let Some((now, rows)) = crate::workers::Job::take(&mut self.job) {
            if !paused && !self.closed && !self.scroll.dragging() {
                self.apply(now, rows);
            }
        }
    }
    #[cfg(test)]
    pub fn refresh(&mut self) {
        self.apply(Instant::now(), snapshot());
    }
    fn apply(&mut self, now: Instant, rows: Option<Vec<Row>>) {
        let Some(mut rows) = rows else {
            self.error = true;
            self.rows.clear();
            self.last = None;
            return;
        };
        self.error = false;
        let dt = self
            .last
            .and_then(|last| now.checked_duration_since(last))
            .map(|duration| duration.as_secs_f64())
            .filter(|dt| *dt > 0.);
        let cores = unsafe { GetActiveProcessorCount(0xffff) }.max(1) as f64;
        let old: HashMap<_, _> = self.rows.iter().map(|r| ((r.pid, r.born), r)).collect();
        for r in &mut rows {
            r.values = [f64::NAN, r.values[1], f64::NAN, f64::NAN];
            if let (Some(dt), Some(v)) = (dt, old.get(&(r.pid, r.born))) {
                if let Some(cpu) = r.cpu.checked_sub(v.cpu) {
                    r.values[0] = (cpu as f64 / (dt * 100000. * cores)).min(100.);
                }
                if let Some(read) = r.read.checked_sub(v.read) {
                    r.values[2] = read as f64 / dt;
                }
                if let Some(write) = r.write.checked_sub(v.write) {
                    r.values[3] = write as f64 / dt;
                }
            }
        }
        self.rows = rows;
        self.last = Some(now);
        self.order();
    }
    pub fn order(&mut self) {
        let i = self.sort;
        self.rows.sort_unstable_by(|a, b| {
            b.values[i]
                .max(-1.)
                .total_cmp(&a.values[i].max(-1.))
                .then(a.pid.cmp(&b.pid))
        });
        self.layout();
    }
    pub fn count(&self) -> usize {
        self.rows.iter().filter(|r| !self.apps || r.window).count()
    }
    pub fn layout(&mut self) {
        self.scroll.layout(
            TOP,
            HEIGHT,
            if self.closed {
                0.
            } else {
                self.count() as f32 * ROW
            },
        );
    }
    pub fn pick(&self, j: usize) -> Option<Row> {
        self.rows
            .iter()
            .filter(|r| !self.apps || r.window)
            .nth(j)
            .cloned()
    }
    pub fn index(&self, y: i32) -> usize {
        ((y as f32 - TOP + self.scroll.pos) / ROW).floor().max(0.) as usize
    }
    pub fn hit(&self, x: i32, y: i32) -> usize {
        if self.scroll.hit(x, y) {
            return crate::view::BAR;
        }
        match (x, y) {
            (267..=566, 91..=130) => 40 + ((x - 267) / 100) as usize,
            (579..=707, 91..=130) => crate::view::FRAME_VIEW,
            (717..=839, 91..=130) => 43,
            (841..=965, 91..=130) => 44,
            (475..=882, 140..=177) if !self.closed => 45 + ((x - 475) / 102) as usize,
            (716..=826, 534..=566) if self.selected().is_some() => 49,
            (833..=959, 534..=566) if self.selected().is_some() => 50,
            (266..=960, 178..=529) => {
                let j = self.index(y);
                if x >= 888 {
                    20000 + j
                } else {
                    10000 + j
                }
            }
            _ => NONE,
        }
    }
    pub fn draw(
        &self,
        c: &Canvas,
        closed: &[Closed],
        hover: usize,
        cleaner: &crate::memory_tools::Cleaner,
        measuring: bool,
    ) {
        c.rect(267., 91., 300., 39., 12., 0xe7eeea);
        for (j, title) in ["全部进程", "窗口程序", "关闭记录"].iter().enumerate() {
            let x = 267. + j as f32 * 100.;
            let active = if self.closed {
                j == 2
            } else {
                j == self.apps as usize
            };
            if active {
                c.rect(x + 3., 94., 94., 33., 9., WHITE);
            }
            c.text(
                x,
                110.,
                100.,
                14.,
                active,
                if active || hover == j + 40 {
                    BLUE
                } else {
                    MUTE
                },
                title,
                1,
            );
        }
        c.rect(
            579.,
            91.,
            128.,
            39.,
            11.,
            if hover == crate::view::FRAME_VIEW {
                0xcfe9e1
            } else {
                0xe6f2ee
            },
        );
        c.center(
            579.,
            110.,
            128.,
            14.,
            BLUE,
            if measuring {
                "帧时间 · 测量中"
            } else {
                "游戏帧时间"
            },
        );
        for (id, x, t) in [(43, 718., "资源监视器"), (44, 839., "任务管理器")] {
            if hover == id {
                c.rect(x, 91., 120., 39., 10., 0xe3f0ea);
            }
            c.center(x, 110., 120., 13., BLUE, t);
        }
        c.label(
            281.,
            158.,
            192.,
            13.,
            MUTE,
            if self.closed {
                "关闭请求"
            } else {
                "进程名称  /  PID"
            },
        );
        let columns = ["CPU", "内存", "读取", "写入"];
        if !self.closed {
            for (i, k) in columns.iter().enumerate() {
                c.right(
                    475. + i as f32 * 102.,
                    158.,
                    92.,
                    13.,
                    if self.sort == i || hover == 45 + i {
                        BLUE
                    } else {
                        MUTE
                    },
                    &format!("{k}{}", if self.sort == i { " ↓" } else { "" }),
                );
            }
        }
        c.center(885., 158., 70., 13., MUTE, "操作");
        c.rect(266., 177., 694., 1., 0., LINE);
        c.clip(265., TOP, 697., HEIGHT);
        let start = (self.scroll.pos / ROW).floor() as usize;
        for j in start..start + 9 {
            let y = TOP + j as f32 * ROW - self.scroll.pos;
            let Some(row) = (if self.closed {
                closed.get(j).map(|r| r.row.clone())
            } else {
                self.pick(j)
            }) else {
                continue;
            };
            if self.selection == Some((row.pid, row.born)) {
                c.rect(266., y + 1., 693., 42., 8., 0xd8eee5);
                c.rect(267., y + 10., 3., 24., 1.5, BLUE);
            } else if hover == 10000 + j || hover == 20000 + j {
                c.rect(266., y + 1., 693., 42., 8., 0xe7f1ed);
            }
            c.text(281., y + 21., 139., 14., true, INK, &row.name, 0);
            c.right(421., y + 22., 53., 12., MUTE, &row.pid.to_string());
            if self.closed {
                c.label(
                    491.,
                    y + 22.,
                    380.,
                    12.,
                    MUTE,
                    &closed[j].path.to_string_lossy(),
                );
            } else {
                for i in 0..4 {
                    let v = row.values[i];
                    let t = if !v.is_finite() {
                        "—".into()
                    } else if i == 1 {
                        if v >= GIB {
                            format!("{:.2} GiB", v / GIB)
                        } else {
                            format!("{:.0} MiB", v / MIB)
                        }
                    } else {
                        compact(i, v)
                    };
                    c.right(
                        475. + i as f32 * 102.,
                        y + 22.,
                        92.,
                        13.5,
                        if self.sort == i { BLUE } else { INK },
                        &t,
                    );
                }
            }
            if row.window {
                if hover == 20000 + j {
                    c.rect(
                        892.,
                        y + 7.,
                        56.,
                        30.,
                        8.,
                        if self.closed { 0xcde8dc } else { 0xfbe5df },
                    );
                }
                c.center(
                    885.,
                    y + 21.,
                    70.,
                    13.,
                    if self.closed { BLUE } else { 0xa83f36 },
                    if self.closed { "重开" } else { "关闭" },
                );
            } else {
                c.center(885., y + 21., 70., 13., 0x9eada7, "—");
            }
            c.rect(279., y + 43., 662., 0.7, 0., LINE);
        }
        c.unclip();
        self.scroll.draw(c, hover == crate::view::BAR);
        if self.error {
            c.center(
                265.,
                329.,
                690.,
                15.,
                MUTE,
                "进程快照不可用。可打开右上角的任务管理器查看。",
            );
        } else if self.closed && closed.is_empty() {
            c.center(
                265.,
                329.,
                690.,
                16.,
                MUTE,
                "尚未请求关闭程序。关闭记录只保留在本次会话。",
            );
        } else if !self.closed && self.count() == 0 {
            c.center(
                265.,
                329.,
                690.,
                15.,
                MUTE,
                if self.job.is_some() && self.rows.is_empty() {
                    "正在读取程序列表…"
                } else {
                    "当前筛选下没有程序"
                },
            );
        }
        if let Some(r) = self.selected() {
            let protected = cleaner.excluded.contains(&r.name.to_lowercase());
            c.label(
                272.,
                550.,
                433.,
                13.,
                INK,
                &format!(
                    "PID {}   ·   {}   ·   {:.1} MiB",
                    r.pid,
                    r.name,
                    r.values[1] / MIB
                ),
            );
            for (x, w, id, text) in [
                (
                    716.,
                    110.,
                    49,
                    if protected {
                        "取消同名保护"
                    } else {
                        "保护同名程序"
                    },
                ),
                (
                    833.,
                    126.,
                    50,
                    if cleaner.busy() {
                        "正在处理…"
                    } else {
                        "回收此进程"
                    },
                ),
            ] {
                let enabled = id == 49 || (!protected && !cleaner.busy());
                c.rect(
                    x,
                    534.,
                    w,
                    31.,
                    8.,
                    if !enabled {
                        0xe9eeeb
                    } else if hover == id {
                        0x105746
                    } else if id == 50 {
                        BLUE
                    } else {
                        0xe3f0ea
                    },
                );
                c.center(
                    x,
                    549.,
                    w,
                    13.,
                    if !enabled {
                        MUTE
                    } else if id == 50 || hover == id {
                        WHITE
                    } else {
                        BLUE
                    },
                    text,
                );
            }
            return;
        }
        let msg = if self.closed {
            "只记录最近 6 次请求。重开时不恢复命令行参数。".to_owned()
        } else {
            format!(
                "{} 个进程    ·    每 2 秒更新    ·    选中一行可保护同名程序或单独回收工作集",
                self.count()
            )
        };
        c.label(272., 552., 688., 12., MUTE, &msg);
    }
}

fn path(row: &Row) -> Option<PathBuf> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, row.pid);
        if handle.is_null() {
            return None;
        }
        let (mut b, mut e, mut k, mut u) = (zeroed(), zeroed(), zeroed(), zeroed());
        let mut buf = vec![0u16; 32768];
        let mut n = buf.len() as u32;
        let ok = GetProcessTimes(handle, &mut b, &mut e, &mut k, &mut u) != 0
            && ((b.dwHighDateTime as u64) << 32 | b.dwLowDateTime as u64) == row.born
            && QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut n) != 0;
        CloseHandle(handle);
        if !ok {
            return None;
        }
        Some(PathBuf::from(OsString::from_wide(&buf[..n as usize])))
    }
}
pub fn request_close(row: &Row) -> Option<Closed> {
    unsafe {
        if !row.window || row.pid == GetCurrentProcessId() {
            return None;
        }
        let path = path(row)?;
        let &h = windows().get(&row.pid)?;
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid != row.pid || PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
            return None;
        }
        Some(Closed {
            path,
            row: row.clone(),
        })
    }
}
pub fn reopen(c: &Closed) -> std::io::Result<std::process::Child> {
    if still_running(c) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "进程仍在运行",
        ));
    }
    std::process::Command::new(&c.path).spawn()
}
pub fn still_running(c: &Closed) -> bool {
    path(&c.row).is_some()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore]
    fn controlled_window() {
        let exe = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("build")
            .join("window-fixture.exe");
        let mut child = std::process::Command::new(&exe).spawn().unwrap();
        fn close_test(child: &mut std::process::Child) -> Closed {
            for _ in 0..80 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if let Some(row) = snapshot()
                    .unwrap()
                    .iter()
                    .find(|r| r.pid == child.id() && r.window)
                {
                    assert_eq!(row.name, "window-fixture.exe");
                    let c = request_close(row).unwrap();
                    assert!(child.wait().unwrap().success());
                    assert!(!still_running(&c));
                    return c;
                }
            }
            panic!("Fixture did not show a window");
        }
        let c = close_test(&mut child);
        let mut restarted = reopen(&c).unwrap();
        close_test(&mut restarted);
    }
    #[test]
    fn process_view() {
        let mut panel = Panel::new(1);
        std::thread::sleep(std::time::Duration::from_millis(120));
        panel.refresh();
        let me = panel
            .rows
            .iter()
            .find(|r| r.pid == std::process::id())
            .unwrap();
        assert!(!me.window && me.values[0].is_finite() && me.values[1] > 0.);
        assert_eq!(path(me).unwrap(), std::env::current_exe().unwrap());
        assert!(panel
            .rows
            .windows(2)
            .all(|r| r[0].values[1] >= r[1].values[1]));
    }
}

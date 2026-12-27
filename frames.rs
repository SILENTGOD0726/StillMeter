//! Windows DXGI submission intervals for one explicitly selected process.
//! No injection, overlays, driver, log file, window title or executable path.
use crate::view::{PICK_CLEAR, PICK_SEARCH};
use crate::{
    canvas::*,
    processes::Row,
    view::{
        FRAME_CHANGE, FRAME_PEAK, FRAME_TOGGLE, NONE, PICK_ALL, PICK_FIRST, PICK_NEXT, PICK_PREV,
        PICK_REFRESH, PICK_SIZE, PICK_WINDOWS,
    },
};
use std::{
    collections::VecDeque,
    mem::{size_of, zeroed},
    ptr::{null, read_unaligned},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::*,
        System::{Diagnostics::Etw::*, Threading::*},
    },
};
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
#[derive(Default)]
struct Series {
    chain: u64,
    // A launcher or video panel may present before the main game window.
    counts: Vec<(u64, u32)>,
    window_start: i64,
    selected_at: i64,
    last: i64,
    received: Option<Instant>,
    points: VecDeque<(i64, f32)>,
}
impl Series {
    fn add(&mut self, chain: u64, t: i64, now: Instant) {
        if chain == 0 || t <= 0 {
            return;
        }
        if self.window_start == 0 {
            self.window_start = t;
        }
        if t.saturating_sub(self.window_start) >= 10_000_000 {
            let current = self
                .counts
                .iter()
                .find(|a| a.0 == self.chain)
                .map_or(0, |a| a.1);
            if let Some(&(best, n)) = self.counts.iter().max_by_key(|a| a.1) {
                if best != self.chain && n >= 8 && n > current.saturating_mul(2) {
                    self.chain = best;
                    self.selected_at = t;
                    self.last = 0;
                    self.points.clear();
                }
            }
            self.counts.clear();
            self.window_start = t;
        }
        if let Some(item) = self.counts.iter_mut().find(|a| a.0 == chain) {
            item.1 = item.1.saturating_add(1);
        } else if self.counts.len() < 8 {
            self.counts.push((chain, 1));
        }
        if self.chain != chain {
            if self.chain != 0 && t.saturating_sub(self.last.max(self.selected_at)) < 15_000_000 {
                return;
            }
            self.points.clear();
            self.chain = chain;
            self.selected_at = t;
            self.last = 0;
        }
        if t <= self.last {
            return;
        }
        let dt = t - self.last;
        if dt > 20_000_000 {
            self.points.clear();
        } else if self.last != 0 && dt >= 1000 {
            if self.points.len() >= 4096 {
                self.points.pop_front();
            }
            self.points.push_back((t, dt as f32 / 10000.));
        }
        self.last = t;
        self.received = Some(now);
        while self
            .points
            .front()
            .is_some_and(|(at, _)| t - at > 50_000_000)
        {
            self.points.pop_front();
        }
    }
    fn values(&self) -> Vec<f32> {
        if !self
            .received
            .is_some_and(|v| v.elapsed() <= Duration::from_secs(3))
        {
            return vec![];
        }
        self.points.iter().map(|p| p.1).collect()
    }
}
struct Context {
    pid: u32,
    series: Mutex<Series>,
}
unsafe extern "system" fn event(p: *mut EVENT_RECORD) {
    let Some(r) = p.as_ref() else {
        return;
    };
    let h = &r.EventHeader;
    let g = h.ProviderId;
    if g.data1 != DXGI.data1
        || g.data2 != DXGI.data2
        || g.data3 != DXGI.data3
        || g.data4 != DXGI.data4
        || !matches!(h.EventDescriptor.Id, 42 | 55)
        || r.UserContext.is_null()
        || r.UserData.is_null()
    {
        return;
    }
    let state = &*(r.UserContext as *const Context);
    if h.ProcessId != state.pid {
        return;
    }
    let short = h.Flags as u32 & EVENT_HEADER_FLAG_32_BIT_HEADER != 0;
    let n = if short { 4 } else { 8 };
    if (r.UserDataLength as usize) < n + 4 {
        return;
    }
    let bytes = r.UserData.cast::<u8>();
    if read_unaligned(bytes.add(n).cast::<u32>()) & 1 != 0 {
        return;
    } // DXGI_PRESENT_TEST
    let chain = if short {
        read_unaligned(bytes.cast::<u32>()) as u64
    } else {
        read_unaligned(bytes.cast::<u64>())
    };
    if let Ok(mut s) = state.series.lock() {
        s.add(chain, h.TimeStamp, Instant::now());
    }
}
#[repr(C)]
struct Props {
    head: EVENT_TRACE_PROPERTIES,
    name: [u16; 160],
}
impl Props {
    fn new() -> Self {
        let mut p: Self = unsafe { zeroed() };
        p.head.Wnode.BufferSize = size_of::<Self>() as u32;
        p.head.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.head.Wnode.ClientContext = 1;
        p.head.BufferSize = 32;
        p.head.MinimumBuffers = 3;
        p.head.MaximumBuffers = 12;
        p.head.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
        p.head.FlushTimer = 1;
        p.head.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        p
    }
}
struct Session(CONTROLTRACE_HANDLE);
impl Session {
    fn stop(mut self) -> bool {
        self.finish()
    }
    fn finish(&mut self) -> bool {
        if self.0.Value == 0 {
            return true;
        }
        let code = unsafe {
            ControlTraceW(
                self.0,
                null(),
                &mut Props::new().head,
                EVENT_TRACE_CONTROL_STOP,
            )
        };
        if matches!(
            code,
            ERROR_SUCCESS | ERROR_WMI_INSTANCE_NOT_FOUND | ERROR_MORE_DATA
        ) {
            self.0.Value = 0;
            true
        } else {
            false
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.finish();
    }
}
struct Target(HANDLE);
impl Drop for Target {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                CloseHandle(self.0);
            }
        }
    }
}
const EXITED: &str = "目标程序已退出，已停止测量。";
const RESTARTED: &str = "程序已退出或重新启动，请重新选择。";
const WRONG_SESSION: &str = "请选择当前 Windows 会话中的程序。";
const INACCESSIBLE: &str = "无法访问该程序，请选择当前账户运行的窗口程序。";
fn run(
    pid: u32,
    born: u64,
    ctx: Arc<Context>,
    stop: mpsc::Receiver<()>,
    state: mpsc::Sender<&'static str>,
) -> Result<(), &'static str> {
    unsafe {
        use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
        let (mut ours, mut theirs) = (0, 0);
        if ProcessIdToSessionId(std::process::id(), &mut ours) == 0
            || ProcessIdToSessionId(pid, &mut theirs) == 0
            || ours != theirs
        {
            return Err(WRONG_SESSION);
        }
        let target = Target(OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        ));
        if target.0.is_null() {
            return Err(INACCESSIBLE);
        }
        let (mut b, mut e, mut k, mut u) = (zeroed(), zeroed(), zeroed(), zeroed());
        if GetProcessTimes(target.0, &mut b, &mut e, &mut k, &mut u) == 0
            || (u64::from(b.dwHighDateTime) << 32 | u64::from(b.dwLowDateTime)) != born
        {
            return Err(RESTARTED);
        }
        let mut name = crate::wide(&format!("StillMeter-DXGI-{}", std::process::id()));
        let mut h = zeroed();
        let code = StartTraceW(&mut h, name.as_ptr(), &mut Props::new().head);
        if code != 0 {
            return Err(problem(code));
        }
        let session = Session(h);
        let mut filter = EVENT_FILTER_DESCRIPTOR {
            Ptr: (&pid as *const u32) as u64,
            Size: 4,
            Type: EVENT_FILTER_TYPE_PID,
        };
        let mut params: ENABLE_TRACE_PARAMETERS = zeroed();
        params.Version = ENABLE_TRACE_PARAMETERS_VERSION_2;
        params.EnableFilterDesc = &mut filter;
        params.FilterDescCount = 1;
        let code = EnableTraceEx2(
            h,
            &DXGI,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            5,
            0,
            0,
            1000,
            &params,
        );
        if code != 0 {
            return Err(problem(code));
        }
        let mut logfile: EVENT_TRACE_LOGFILEW = zeroed();
        logfile.LoggerName = name.as_mut_ptr();
        logfile.Anonymous1.ProcessTraceMode =
            PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        logfile.Anonymous2.EventRecordCallback = Some(event);
        logfile.Context = Arc::as_ptr(&ctx) as *mut _;
        let handle = OpenTraceW(&mut logfile);
        if handle.Value == u64::MAX {
            return Err(problem(GetLastError()));
        }
        let live = ctx.clone();
        let consumer = std::thread::Builder::new()
            .name("dxgi-events".into())
            .spawn(move || {
                let _keep = ctx;
                ProcessTrace(&handle, 1, null(), null())
            });
        let Ok(consumer) = consumer else {
            CloseTrace(handle);
            return Err("无法启动帧时间读取线程。");
        };
        let _ = state.send("正在测量");
        let started = Instant::now();
        let result = loop {
            if !matches!(
                stop.recv_timeout(Duration::from_millis(250)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                break Ok(());
            }
            if WaitForSingleObject(target.0, 0) != WAIT_TIMEOUT {
                break Err(EXITED);
            }
            if let Ok(series) = live.series.try_lock() {
                if series.received.unwrap_or(started).elapsed() > Duration::from_secs(15) {
                    break Err(
                        "15 秒内未收到画面，已停止。请确认选中的是游戏窗口，且游戏正在运行。",
                    );
                }
            }
            if consumer.is_finished() {
                break Err("Windows 帧事件已中断，请重新测量。");
            }
        };
        let stopped = session.stop();
        let closed = CloseTrace(handle);
        if !matches!(closed, ERROR_SUCCESS | ERROR_CTX_CLOSE_PENDING) && !consumer.is_finished() {
            return Err("Windows 事件读取未正常结束。请退出后重新打开。");
        }
        let _ = consumer.join();
        if !stopped {
            return Err("Windows 未确认测量结束。请退出后重新打开。");
        }
        result
    }
}
pub(crate) fn problem(code: u32) -> &'static str {
    match code {
        ERROR_ACCESS_DENIED => "当前账户没有测量帧时间的权限",
        ERROR_ALREADY_EXISTS => "当前会话已在使用，未改变其他测量任务。",
        _ => "Windows 帧事件不可用，其他监控可继续使用。",
    }
}
struct Job {
    stop: mpsc::Sender<()>,
    handle: std::thread::JoinHandle<()>,
    state: mpsc::Receiver<&'static str>,
    ctx: Arc<Context>,
}
// One immutable snapshot may be painted many times during a transition.
// Build its statistics only when visible and invalidate on the next sample.
struct FramePlot {
    mean: f32,
    high: f32,
    longest: f32,
    path: Vec<(f32, f32)>,
}
impl FramePlot {
    fn new(values: &[f32]) -> Self {
        debug_assert!(!values.is_empty());
        let mut sorted = values.to_vec();
        sorted.sort_unstable_by(f32::total_cmp);
        let mean = sorted.iter().sum::<f32>() / sorted.len() as f32;
        let high = sorted[(sorted.len() * 99).div_ceil(100) - 1];
        let longest = *sorted.last().unwrap();
        let max = longest.max(16.67);
        let path: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(i, dt)| {
                (
                    191. + 616. * i as f32 / (values.len() - 1).max(1) as f32,
                    389. - dt / max * 110.,
                )
            })
            .collect();
        Self {
            mean,
            high,
            longest,
            path,
        }
    }
}
#[derive(Default)]
pub struct Meter {
    plot: std::cell::OnceCell<FramePlot>,
    job: Option<Job>,
    pub status: &'static str,
    pub name: String,
    pub identity: (u32, u64),
    pub values: Vec<f32>,
    stopping: bool,
}
impl Meter {
    pub fn requires_selection(&self) -> bool {
        !self.active()
            && matches!(
                self.status,
                EXITED | RESTARTED | WRONG_SESSION | INACCESSIBLE
            )
    }
    pub fn active(&self) -> bool {
        self.job.is_some()
    }
    pub fn sync_target(&mut self, row: Option<&Row>) {
        if !self.active() && row.is_some_and(|r| (r.pid, r.born) != self.identity) {
            *self = Self::default();
        }
    }
    pub fn start(&mut self, row: &Row) {
        if self.active() {
            return;
        }
        self.values.clear();
        self.plot.take();
        self.name = format!("PID {}   ·   {}", row.pid, row.name);
        let (pid, born) = (row.pid, row.born);
        self.identity = (pid, born);
        let ctx = Arc::new(Context {
            pid,
            series: Default::default(),
        });
        let data = ctx.clone();
        let (stop, request) = mpsc::channel();
        let (tx, state) = mpsc::channel();
        self.stopping = false;
        self.status = "正在连接 Windows 帧事件…";
        if let Ok(handle) = std::thread::Builder::new()
            .name("dxgi-session".into())
            .spawn(move || {
                let result = run(pid, born, data, request, tx.clone());
                let _ = tx.send(result.err().unwrap_or("测量已停止"));
            })
        {
            self.job = Some(Job {
                stop,
                handle,
                state,
                ctx,
            });
        } else {
            self.status = "无法启动帧时间线程。";
        }
    }
    pub fn stop(&mut self) {
        if self.stopping {
            return;
        }
        if let Some(j) = &self.job {
            let _ = j.stop.send(());
            self.stopping = true;
            self.status = "正在停止…";
        }
    }
    pub fn poll(&mut self) {
        let Some(job) = self.job.as_ref() else {
            return;
        };
        let done = job.handle.is_finished();
        for status in job.state.try_iter() {
            self.status = status;
        }
        if !done && !self.stopping {
            if let Ok(s) = job.ctx.series.try_lock() {
                self.values = s.values();
                self.plot.take();
            }
        }
        if done {
            if let Some(j) = self.job.take() {
                let crashed = j.handle.join().is_err();
                if let Ok(s) = j.ctx.series.lock() {
                    self.plot.take();
                    self.values = s.points.iter().map(|p| p.1).collect();
                }
                for status in j.state.try_iter() {
                    self.status = status;
                }
                if crashed {
                    self.status = "测量线程未能正常结束。";
                }
            }
            self.stopping = false;
        }
    }
    pub fn shutdown(&mut self) {
        self.stop();
        if let Some(j) = self.job.take() {
            let _ = j.handle.join();
        }
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        self.shutdown();
    }
}
pub fn picker_hit(x: i32, y: i32) -> usize {
    match (x, y) {
        (698..=812, 95..=135) => 71,
        (190..=303, 145..=181) => PICK_WINDOWS,
        (304..=417, 145..=181) => PICK_ALL,
        (698..=810, 145..=181) => PICK_REFRESH,
        (430..=647, 145..=181) => PICK_SEARCH,
        (648..=685, 145..=181) => PICK_CLEAR,
        (698..=810, 195..=454) => PICK_FIRST + (y - 195) as usize / 52,
        (190..=381, 486..=532) => FRAME_PEAK,
        (611..=705, 486..=532) => PICK_PREV,
        (717..=810, 486..=532) => PICK_NEXT,
        (156..=844, 68..=572) => NONE,
        _ => 71,
    }
}
pub fn draw_picker(c: &Canvas, a: &crate::App, page: usize, all: bool) {
    let Some(p) = a.panel.as_ref() else { return };
    let total = p.targets(all).count();
    let pages = total.div_ceil(PICK_SIZE).max(1);
    let button = |id, x, y, w, h, label: &str, on: bool| {
        c.rect(
            x,
            y,
            w,
            h,
            10.,
            if !on {
                0xf4f6f6
            } else if a.hover == id {
                0xd6eae5
            } else {
                0xeaf4f1
            },
        );
        c.center(x, y + h / 2., w, 14., if on { BLUE } else { MUTE }, label);
    };
    c.rect(156., 68., 688., 504., 20., WHITE);
    c.text(190., 114., 285., 24., true, INK, "选择测量程序", 0);
    button(71, 698., 95., 114., 40., "返回", true);
    c.rect(190., 145., 228., 36., 10., 0xeef3f4);
    for (j, label) in ["窗口程序", "全部进程"].iter().enumerate() {
        let x = 190. + 114. * j as f32;
        let on = all == (j == 1);
        if on {
            c.rect(x + 2., 147., 110., 32., 8., WHITE);
        }
        c.text(
            x,
            163.,
            114.,
            14.,
            on,
            if on || a.hover == PICK_WINDOWS + j {
                BLUE
            } else {
                MUTE
            },
            label,
            1,
        );
    }
    c.rect(
        430.,
        145.,
        255.,
        36.,
        10.,
        if p.searching { BLUE } else { 0xdce5e7 },
    );
    c.rect(431., 146., 253., 34., 9., WHITE);
    c.ring(449., 161., 6., 1.5, MUTE);
    c.plot(&[(453., 165.), (458., 170.)], 1.5, MUTE, None);
    if p.query.is_empty() {
        c.label(
            469.,
            163.,
            208.,
            13.,
            if p.searching { BLUE } else { MUTE },
            if p.searching {
                "输入程序名或 PID"
            } else {
                "搜索程序名或 PID"
            },
        );
    } else {
        let n = p.query.chars().count();
        let text = if n > 18 {
            format!("…{}", p.query.chars().skip(n - 17).collect::<String>())
        } else {
            p.query.clone()
        };
        c.label(468., 163., 178., 13., INK, &text);
        c.center(
            648.,
            163.,
            36.,
            18.,
            if a.hover == PICK_CLEAR { BLUE } else { MUTE },
            "×",
        );
    }
    button(
        PICK_REFRESH,
        698.,
        145.,
        112.,
        36.,
        if p.refreshing() {
            "刷新中…"
        } else {
            "刷新列表"
        },
        !p.refreshing(),
    );
    if p.refreshing() || total == 0 {
        c.center(
            190.,
            303.,
            620.,
            17.,
            INK,
            if p.refreshing() {
                "正在查找程序…"
            } else if p.error {
                "暂时无法读取程序列表"
            } else if !p.query.is_empty() {
                "没有匹配的程序"
            } else {
                "未找到可测量的程序"
            },
        );
        if !p.refreshing() {
            c.center(
                190.,
                344.,
                620.,
                14.,
                MUTE,
                if !p.query.is_empty() && !p.error {
                    if all {
                        "换个关键词，或点搜索框右侧的 × 清除筛选"
                    } else {
                        "试试「全部进程」，或清除筛选"
                    }
                } else if all || p.error {
                    "启动游戏后，点「刷新列表」重试"
                } else {
                    "试试「全部进程」，或启动游戏后刷新列表"
                },
            );
        }
    } else {
        for (j, row) in p
            .targets(all)
            .skip(page * PICK_SIZE)
            .take(PICK_SIZE)
            .enumerate()
        {
            let y = 195. + j as f32 * 52.;
            let hot = a.hover == PICK_FIRST + j;
            if hot {
                c.rect(188., y, 624., 51., 10., 0xf0f7f5);
            }
            c.text(205., y + 26., 342., 15., true, INK, &row.name, 0);
            c.right(550., y + 26., 118., 13., MUTE, &format!("PID {}", row.pid));
            c.rect(
                698.,
                y + 8.,
                112.,
                36.,
                9.,
                if hot { BLUE } else { 0xeaf4f1 },
            );
            c.center(
                698.,
                y + 26.,
                112.,
                14.,
                if hot { WHITE } else { BLUE },
                "开始测量",
            );
            if j + 1 < PICK_SIZE {
                c.rect(200., y + 51., 600., 1., 0., 0xe9eeee);
            }
        }
    }
    button(FRAME_PEAK, 190., 486., 191., 46., "查看 CPU 峰值", true);
    c.center(
        388.,
        509.,
        215.,
        13.,
        MUTE,
        &format!("共 {total} 个   ·   第 {} / {pages} 页", page + 1),
    );
    button(PICK_PREV, 611., 486., 94., 46., "上一页", page > 0);
    button(PICK_NEXT, 717., 486., 93., 46., "下一页", page + 1 < pages);
}
pub fn hit(x: i32, y: i32) -> usize {
    match (x, y) {
        (698..=812, 95..=135) => 71,
        (560..=684, 95..=135) => FRAME_CHANGE,
        (630..=810, 486..=532) => FRAME_TOGGLE,
        (190..=381, 486..=532) => FRAME_PEAK,
        (156..=844, 68..=572) => NONE,
        _ => 71,
    }
}
pub fn draw(c: &Canvas, a: &crate::App) {
    let m = &a.frames;
    let selected = a.panel.as_ref().and_then(|p| p.selected());
    let label = selected.map(|r| format!("PID {}   ·   {}", r.pid, r.name));
    let target = if m.active() || !m.status.is_empty() {
        m.name.as_str()
    } else {
        label.as_deref().unwrap_or("尚未选择程序")
    };
    c.rect(156., 68., 688., 504., 20., WHITE);
    c.text(190., 114., 390., 24., true, INK, "游戏帧时间", 0);
    c.rect(
        698.,
        95.,
        114.,
        40.,
        10.,
        if a.hover == 71 { 0xd6eae5 } else { 0xeaf4f1 },
    );
    c.center(698., 115., 114., 14., BLUE, "返回");
    if !m.active() && selected.is_some() && !m.requires_selection() {
        c.rect(
            560.,
            95.,
            124.,
            40.,
            10.,
            if a.hover == FRAME_CHANGE {
                0xd6eae5
            } else {
                0xeaf4f1
            },
        );
        c.center(560., 115., 124., 14., BLUE, "选择程序");
    }
    c.text(191., 159., 342., 15., true, INK, target, 0);
    c.right(
        538.,
        159.,
        271.,
        13.,
        MUTE,
        if !m.active() && !m.values.is_empty() {
            "Windows DXGI  ·  最后一组"
        } else {
            "Windows DXGI  ·  最近 5 秒"
        },
    );
    let values = &m.values;
    if values.is_empty() {
        c.rect(190., 190., 620., 211., 14., 0xf3f7f7);
        let hint = if !m.status.is_empty() {
            if m.status == "正在测量" {
                "等待游戏提交画面，连续 15 秒无画面将自动停止"
            } else {
                m.status
            }
        } else if selected.is_some() && a.paused {
            "整机采样已暂停，仍可单独测量游戏帧时间"
        } else if selected.is_some() {
            "开始后，切回游戏正常操作即可"
        } else {
            "点「选择程序」，即可开始测量"
        };
        c.center(196., 271., 608., 17., INK, hint);
        c.center(
            199.,
            322.,
            602.,
            13.,
            MUTE,
            if !m.active() && !m.status.is_empty() {
                "点「查看 CPU 峰值」，再点「当时的程序」，仍能找出占用较高的应用。"
            } else {
                "只统计选中程序通过 DXGI 提交的画面。部分游戏可能无法测量。"
            },
        );
    } else {
        let plot = m.plot.get_or_init(|| FramePlot::new(values));
        let (mean, high) = (plot.mean, plot.high);
        for (i, (key, value)) in [
            ("提交帧率", format!("{:.1} FPS", 1000. / mean)),
            ("平均帧时间", format!("{mean:.2} ms")),
            ("P99 帧时间", format!("{high:.2} ms")),
        ]
        .iter()
        .enumerate()
        {
            let x = 191. + i as f32 * 210.;
            c.label(x, 207., 200., 13., MUTE, key);
            c.text(x, 240., 204., 22., true, INK, value, 0);
        }

        for j in 0..3 {
            c.line(
                191.,
                279. + j as f32 * 55.,
                807.,
                279. + j as f32 * 55.,
                1.,
                LINE,
            );
        }
        c.plot(&plot.path, 1.75, BLUE, Some((279., 389.)));
        c.label(
            191.,
            410.,
            615.,
            13.,
            MUTE,
            &format!(
                "按帧排列   ·   {} 个间隔   ·   最长 {max_actual:.2} ms",
                values.len(),
                max_actual = plot.longest
            ),
        );
    }
    c.label(
        191.,
        454.,
        621.,
        13.,
        MUTE,
        if !m.active() && !values.is_empty() {
            m.status
        } else if values.is_empty() && !m.active() && !m.status.is_empty() {
            "此功能单独使用 Windows 帧事件，不影响常规监控。"
        } else if values.is_empty() {
            "无需安装插件。测量不会向游戏注入代码，也不会占用游戏快捷键。"
        } else {
            "尖峰越高，两帧间等待越久。99% 的间隔不超过 P99，提交帧率可能与实际显示不同。"
        },
    );
    c.rect(
        190.,
        486.,
        191.,
        46.,
        10.,
        if a.hover == FRAME_PEAK {
            0xd2e7e2
        } else {
            0xeaf4f1
        },
    );
    c.center(190., 509., 191., 14., BLUE, "查看 CPU 峰值");
    c.center(
        385.,
        509.,
        241.,
        12.5,
        MUTE,
        if m.stopping {
            "正在停止…"
        } else if m.active() {
            "返回后继续测量，退出游戏后停止"
        } else if !m.values.is_empty() {
            "已保留最后一组读数"
        } else {
            "结果仅保存在本机内存中"
        },
    );
    let enabled = !m.stopping;
    c.rect(
        630.,
        486.,
        180.,
        46.,
        10.,
        if !enabled {
            0xe8eeef
        } else if a.hover == FRAME_TOGGLE {
            0x105746
        } else {
            BLUE
        },
    );
    c.center(
        630.,
        509.,
        180.,
        15.,
        if enabled { WHITE } else { MUTE },
        if m.stopping {
            "正在停止…"
        } else if m.active() {
            "停止测量"
        } else if selected.is_none() || m.requires_selection() {
            "选择程序"
        } else if !m.status.is_empty() {
            "重新测量"
        } else {
            "开始测量"
        },
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exited_targets_must_be_reselected_but_timeout_can_retry() {
        let mut meter = Meter::default();
        for state in [EXITED, RESTARTED, WRONG_SESSION, INACCESSIBLE] {
            meter.status = state;
            assert!(meter.requires_selection());
        }
        meter.status = "测量已停止";
        assert!(!meter.requires_selection());
    }
    #[test]
    fn frame_plot_uses_original_order_and_nearest_rank() {
        let mut v = vec![16.; 100];
        v[0] = 48.;
        v[1] = 32.;
        let plot = FramePlot::new(&v);
        assert_eq!((plot.high, plot.longest), (32., 48.));
        assert!((plot.mean - 16.48).abs() < 0.001);
        assert!(plot.path[0].1 < plot.path[1].1 && plot.path[1].1 < plot.path[2].1);
        assert_eq!(FramePlot::new(&[13.]).high, 13.);
    }
    #[test]
    fn busier_game_chain_replaces_preview_without_mixing_intervals() {
        let now = Instant::now();
        let mut s = Series::default();
        s.add(1, 1, now);
        for i in 1..=80 {
            if i % 20 == 0 {
                s.add(1, i * 160000 - 1, now);
            }
            s.add(2, i * 160000, now);
        }
        assert_eq!(s.chain, 2);
        let v = s.values();
        assert!(v.len() > 5 && v.iter().all(|&dt| dt == 16.));
    }
    #[test]
    fn old_window_crossing_second_cannot_steal_new_chain() {
        let mut s = Series::default();
        let now = Instant::now();
        s.add(1, 1, now);
        for i in 1..=62 {
            s.add(2, i * 160000, now);
        }
        s.add(1, 10_000_001, now);
        assert_eq!(s.chain, 2);
        s.add(2, 10_080_000, now);
        s.add(2, 10_240_000, now);
        assert_eq!(s.values(), vec![16.]);
        s.add(1, 28_000_000, now);
        assert_eq!(s.chain, 1);
        assert!(s.values().is_empty());
    }
    #[test]
    fn stop_keeps_data_delivered_after_last_poll() {
        let mut meter = Meter::default();
        let (stop, request) = mpsc::channel();
        let (tx, state) = mpsc::channel();
        let ctx = Arc::new(Context {
            pid: 123,
            series: Default::default(),
        });
        let late = ctx.clone();
        let handle = std::thread::spawn(move || {
            request.recv_timeout(Duration::from_secs(2)).unwrap();
            let mut s = late.series.lock().unwrap();
            let now = Instant::now() - Duration::from_secs(4);
            s.add(1, 10000000, now);
            s.add(1, 10160000, now);
            tx.send("测量已停止").unwrap();
        });
        meter.job = Some(Job {
            stop,
            handle,
            state,
            ctx,
        });
        meter.stop();
        meter.stop();
        for _ in 0..100 {
            meter.poll();
            if !meter.active() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!meter.active());
        assert_eq!(meter.values, vec![16.]);
        assert_eq!(meter.status, "测量已停止");
    }
    #[test]
    fn invalid_frames_do_not_inflate_rates() {
        let mut s = Series::default();
        let t = Instant::now();
        for (id, n) in [
            (1, 100000000),
            (2, 100000001),
            (1, 100160000),
            (1, 100160000),
            (1, 100320000),
        ] {
            s.add(id, n, t);
        }
        assert_eq!(s.values(), vec![16., 16.]);
        s.add(1, 200000000, t);
        assert!(s.values().is_empty());
        s.add(1, 200150000, t - Duration::from_secs(4));
        assert!(s.values().is_empty());
        assert!(problem(5).contains("权限"));
    }
}

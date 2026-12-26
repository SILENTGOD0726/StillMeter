//! On-demand process view. No per-process handles are retained between samples.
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
}
#[derive(Clone)]
pub struct Closed {
    pub row: Row,
    pub path: PathBuf,
}
pub struct Panel {
    job: Option<crate::workers::Job<(Instant, Option<Vec<Row>>)>>,
    rows: Vec<Row>,
    last: Instant,
    pub sort: usize,
    pub scroll: crate::scroll::Scroll,
    pub selection: Option<(u32, u64)>,
    pub closed: bool,
    pub apps: bool,
    pub error: bool,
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
        let visible = windows();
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
                && start >= base
                && start % 2 == 0
                && start.saturating_add(r.ImageName.Length as usize) <= end
            {
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(
                    r.ImageName.Buffer,
                    r.ImageName.Length as usize / 2,
                ));
                let time = |i: usize| u64::from_le_bytes(r.Reserved1[i..i + 8].try_into().unwrap());
                result.push(Row {
                    name,
                    pid,
                    born: time(24),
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
            last: Instant::now(),
            sort,
            scroll: Default::default(),
            selection: None,
            closed: false,
            apps: false,
            error: false,
        }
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
    pub fn request(&mut self, hwnd: HWND) {
        if self.job.is_none() {
            self.job = crate::workers::Job::start(hwnd, crate::workers::PROCESSES, || {
                let rows = snapshot();
                (Instant::now(), rows)
            });
            self.error = self.job.is_none();
        }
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
            return;
        };
        self.error = false;
        let dt = now.duration_since(self.last).as_secs_f64().max(0.001);
        let cores = unsafe { GetActiveProcessorCount(0xffff) }.max(1) as f64;
        let old: HashMap<_, _> = self.rows.iter().map(|r| ((r.pid, r.born), r)).collect();
        for r in &mut rows {
            if let Some(v) = old.get(&(r.pid, r.born)) {
                r.values[0] =
                    (r.cpu.saturating_sub(v.cpu) as f64 / (dt * 100000. * cores)).min(100.);
                r.values[2] = r.read.saturating_sub(v.read) as f64 / dt;
                r.values[3] = r.write.saturating_sub(v.write) as f64 / dt;
            }
        }
        self.rows = rows;
        self.last = now;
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
                    let t = if i == 1 {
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
            c.center(265., 329., 690., 15., MUTE, "当前筛选下没有程序");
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

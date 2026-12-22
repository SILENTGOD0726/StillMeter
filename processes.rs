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

const ROWS: usize = 6;
#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub pid: u32,
    born: u64,
    cpu: u64,
    read: u64,
    write: u64,
    values: [f64; 4],
    pub window: bool,
}
#[derive(Clone)]
pub struct Closed {
    row: Row,
    pub path: PathBuf,
}
pub struct Panel {
    rows: Vec<Row>,
    last: Instant,
    pub sort: usize,
    pub page: usize,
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
    pub fn new(sort: usize) -> Self {
        let mut p = Self {
            rows: Vec::new(),
            last: Instant::now(),
            sort,
            page: 0,
            closed: false,
            apps: false,
            error: false,
        };
        p.refresh();
        p
    }
    pub fn refresh(&mut self) {
        let Some(mut rows) = snapshot() else {
            self.error = true;
            self.rows.clear();
            return;
        };
        self.error = false;
        let now = Instant::now();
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
        self.page = self.page.min(self.pages() - 1);
    }
    pub fn pages(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| !self.apps || r.window)
            .count()
            .div_ceil(ROWS)
            .max(1)
    }
    pub fn pick(&self, j: usize) -> Option<Row> {
        self.rows
            .iter()
            .filter(|r| !self.apps || r.window)
            .nth(j + ROWS * self.page)
            .cloned()
    }
    pub fn hit(&self, x: i32, y: i32) -> usize {
        match (x, y) {
            (24..=133, 73..=107) => 40,
            (139..=246, 73..=107) => 41,
            (251..=358, 73..=107) => 42,
            (600..=719, 73..=107) => 43,
            (726..=830, 73..=107) => 44,
            (264..=723, 114..=149) if !self.closed => 45 + (x - 264) as usize / 115,
            (732..=827, 150..=401) => 50 + (y - 150) as usize / 42,
            (689..=742, 406..=445) => 56,
            (772..=827, 406..=445) => 57,
            _ => NONE,
        }
    }
    pub fn draw(&self, c: &Canvas, closed: &[Closed], hover: usize) {
        c.rect(0., 57., 850., 391., 0., WHITE);
        c.rect(24., 73., 334., 34., 9., 0xeff2f6);
        for (j, title) in ["全部进程", "窗口程序", "关闭记录"].iter().enumerate() {
            let x = 26. + j as f32 * 111.;
            let active = if self.closed {
                j == 2
            } else {
                j == self.apps as usize
            };
            if active {
                c.rect(x, 75., 108., 30., 7., WHITE);
            }
            c.center(
                x,
                90.,
                108.,
                13.,
                if active || hover == j + 40 {
                    BLUE
                } else {
                    MUTE
                },
                title,
            );
        }
        c.center(600., 90., 119., 13., BLUE, "资源监视器");
        c.center(726., 90., 104., 13., BLUE, "任务管理器");
        c.label(
            31.,
            131.,
            230.,
            12.,
            MUTE,
            if self.closed {
                "本次请求关闭的程序"
            } else {
                "进程名称  /  PID"
            },
        );
        if !self.closed {
            for (i, k) in ["CPU", "内存", "读取", "写入"].iter().enumerate() {
                c.right(
                    264. + i as f32 * 115.,
                    131.,
                    104.,
                    13.,
                    if self.sort == i { BLUE } else { MUTE },
                    &format!("{k}{}", if self.sort == i { " ↓" } else { "" }),
                );
            }
        }
        c.center(739., 131., 80., 12., MUTE, "操作");
        for j in 0..ROWS {
            let y = 150. + j as f32 * 42.;
            c.rect(26., y, 798., 1., 0., LINE);
            let Some(row) = (if self.closed {
                closed.get(j).map(|r| r.row.clone())
            } else {
                self.pick(j)
            }) else {
                continue;
            };
            c.text(31., y + 21., 160., 14., true, INK, &row.name, 0);
            c.right(192., y + 21., 57., 12., MUTE, &row.pid.to_string());
            if self.closed {
                c.label(
                    271.,
                    y + 21.,
                    430.,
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
                            format!("{:.1} MiB", v / MIB)
                        }
                    } else {
                        compact(i, v)
                    };
                    c.right(
                        264. + i as f32 * 115.,
                        y + 21.,
                        104.,
                        13.,
                        if self.sort == i { BLUE } else { INK },
                        &t,
                    );
                }
            }
            if row.window {
                if hover == 50 + j {
                    c.rect(744., y + 6., 70., 30., 8., 0xf0f4fa);
                }
                c.center(
                    739.,
                    y + 21.,
                    80.,
                    13.,
                    if self.closed { BLUE } else { 0xbc3848 },
                    if self.closed { "重开" } else { "关闭" },
                );
            } else {
                c.center(739., y + 21., 80., 12., MUTE, "—");
            }
        }
        if self.error {
            c.center(
                25.,
                248.,
                800.,
                15.,
                MUTE,
                "无法读取进程，请使用右上角的系统工具。",
            );
        } else if self.closed && closed.is_empty() {
            c.center(25., 248., 800., 15., MUTE, "本次还没有请求关闭过窗口程序");
        }
        let note = if self.closed {
            "仅保留最近 6 次请求。重开不会恢复原来的命令行参数。"
        } else {
            "每 2 秒更新 · 内存为工作集，读写包含文件、网络和设备 I/O"
        };
        c.label(31., 424., 636., 12., MUTE, note);
        if !self.closed {
            c.center(681., 424., 42., 17., BLUE, "‹");
            c.center(
                715.,
                424.,
                72.,
                12.,
                MUTE,
                &format!("{} / {}", self.page + 1, self.pages()),
            );
            c.center(777., 424., 42., 17., BLUE, "›");
        }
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

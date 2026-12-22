#![windows_subsystem = "windows"]
mod canvas;
#[cfg(test)]
mod checks;
mod processes;
mod sampling;
use sampling::{Settings, APPLY, CANCEL};
mod monitor;
mod view;
use monitor::*;
use std::{
    cell::RefCell,
    fs::File,
    io::BufWriter,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    time::Instant,
};
use view::*;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::DwmSetWindowAttribute,
            Gdi::*,
            GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::Dialogs::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

struct App {
    monitor: Monitor,
    data: History,
    scale: f32,
    mini: bool,
    paused: bool,
    selected: usize,
    range: usize,
    hover: usize,
    mouse: f32,
    interval: u32,
    panel: Option<processes::Panel>,
    closed: Vec<processes::Closed>,
    settings: Option<Settings>,
    custom: bool,
    last_custom: u32,
    refresh: Instant,
    gap: bool,
    slide: f32,
    from: f32,
    start: Instant,
    animate: bool,
}
impl App {
    fn new() -> Self {
        unsafe {
            let mut monitor = Monitor::new();
            let mut data = History::new();
            let mut first = monitor.sample();
            first.cpu = f64::NAN;
            first.read = f64::NAN;
            first.write = f64::NAN;
            first.down = f64::NAN;
            first.up = f64::NAN;
            push(&mut data, first);
            let mut animate = 1i32;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animate as *mut i32).cast(),
                0,
            );
            Self {
                monitor,
                data,
                scale: GetDpiForSystem() as f32 / 96.,
                mini: false,
                paused: false,
                selected: 0,
                range: 0,
                hover: NONE,
                mouse: 0.,
                interval: sampling::DEFAULT,
                panel: None,
                closed: Vec::new(),
                settings: None,
                custom: false,
                last_custom: 250,
                refresh: Instant::now(),
                gap: false,
                slide: 0.,
                from: 0.,
                start: Instant::now(),
                animate: animate != 0,
            }
        }
    }
    fn size(&self) -> (i32, i32) {
        let (w, h) = if self.mini { MINI } else { (W, H) };
        (
            (w as f32 * self.scale).round() as i32,
            (h as f32 * self.scale).round() as i32,
        )
    }
    fn target(&self, l: LPARAM) -> usize {
        let x = (l as i16 as f32 / self.scale) as i32;
        let y = ((l >> 16) as i16 as f32 / self.scale) as i32;
        if let Some(ref d) = self.settings {
            return d.hit(x, y);
        }
        if !self.mini && (57..=447).contains(&y) {
            if let Some(ref p) = self.panel {
                return p.hit(x, y);
            }
        }
        if self.selected == 4
            && !self.mini
            && self.monitor.enabled()
            && (410..=501).contains(&x)
            && (130..=183).contains(&y)
        {
            return GPU;
        }
        match hit(self.mini, x, y) {
            GPU if self.selected != 4 || self.monitor.enabled() => NONE,
            a => a,
        }
    }
}
thread_local! {static STATE:RefCell<App>=RefCell::new(App::new());}
fn app<T>(f: impl FnOnce(&mut App) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn notify(hwnd: HWND, s: &str, err: bool) {
    MessageBoxW(
        hwnd,
        wide(s).as_ptr(),
        w!("StillMeter"),
        if err {
            MB_ICONWARNING
        } else {
            MB_ICONINFORMATION
        },
    );
}
unsafe fn export(hwnd: HWND) {
    let mut path = [0u16; 1024];
    let t = app(|a| a.data.back().unwrap().time);
    let name = wide(&format!(
        "StillMeter-{:04}{:02}{:02}-{:02}{:02}{:02}.csv",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    ));
    path[..name.len()].copy_from_slice(&name);
    let mut of: OPENFILENAMEW = zeroed();
    of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    of.hwndOwner = hwnd;
    of.lpstrFile = path.as_mut_ptr();
    of.nMaxFile = path.len() as u32;
    of.lpstrFilter = w!("CSV (*.csv)\0*.csv\0\0");
    of.lpstrDefExt = w!("csv");
    of.Flags = OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
    if GetSaveFileNameW(&mut of) == 0 {
        if CommDlgExtendedError() != 0 {
            notify(hwnd, "无法打开保存窗口。", true);
        }
        return;
    }
    use std::os::windows::ffi::OsStringExt;
    let file = std::ffi::OsString::from_wide(
        &path[..path.iter().position(|x| *x == 0).unwrap_or(path.len())],
    );
    let result = File::create(file)
        .and_then(|f| app(|a| csv(&a.data, BufWriter::new(f)).map(|_| a.data.len())));
    match result {
        Ok(n) => notify(hwnd, &format!("已导出 {n} 条记录。"), false),
        Err(e) => notify(hwnd, &format!("无法保存日志。\n{e}"), true),
    }
}
unsafe fn resize(hwnd: HWND, x: i32, y: i32) {
    let ((w, h), mini) = app(|a| (a.size(), a.mini));
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
    let r = info.rcWork;
    SetWindowPos(
        hwnd,
        if mini { HWND_TOPMOST } else { HWND_NOTOPMOST },
        x.min(r.right - w).max(r.left),
        y.min(r.bottom - h).max(r.top),
        w,
        h,
        SWP_NOACTIVATE,
    );
}
unsafe fn program_action(hwnd: HWND, id: usize) {
    if id == 30 {
        let open = app(|a| {
            if a.panel.is_some() {
                a.panel = None;
                false
            } else {
                a.panel = Some(processes::Panel::new(a.selected.min(2)));
                true
            }
        });
        if open {
            SetTimer(hwnd, 3, 2000, None);
        } else {
            KillTimer(hwnd, 3);
        }
    } else if id == 43 || id == 44 {
        let mut dir = [0u16; 512];
        let len = windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            dir.as_mut_ptr(),
            512,
        ) as usize;
        if len == 0 || len >= dir.len() {
            return;
        }
        let path =
            std::path::PathBuf::from(String::from_utf16_lossy(&dir[..len])).join(if id == 43 {
                "resmon.exe"
            } else {
                "Taskmgr.exe"
            });
        if let Err(e) = std::process::Command::new(path).spawn() {
            notify(hwnd, &format!("无法打开系统工具。{e}"), true);
        }
    } else if (50..=55).contains(&id) {
        let (row, closed) = app(|a| {
            let Some(ref p) = a.panel else {
                return (None, None);
            };
            if p.closed {
                (None, a.closed.get(id - 50).cloned())
            } else {
                (p.pick(id - 50), None)
            }
        });
        if let Some(row) = row.filter(|r| r.window) {
            let q=wide(&format!("请求关闭 {}（PID {}）的一个主窗口？\n\n请先保存工作。程序可能提示保存或继续在后台运行。",row.name,row.pid));
            if MessageBoxW(
                hwnd,
                q.as_ptr(),
                w!("StillMeter"),
                MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONQUESTION,
            ) == IDOK
            {
                if let Some(c) = processes::request_close(&row) {
                    app(|a| {
                        a.closed.insert(0, c);
                        a.closed.truncate(6);
                    });
                } else {
                    notify(hwnd, "窗口已改变、已退出或没有权限。", true);
                }
            }
        }
        if let Some(c) = closed {
            if processes::still_running(&c) {
                notify(hwnd, "原进程仍在运行，请检查保存提示或系统托盘。", false);
                return;
            }
            let q = wide(&format!(
                "重新打开以下程序？\n{}\n不恢复上次的参数。",
                c.path.display()
            ));
            if MessageBoxW(
                hwnd,
                q.as_ptr(),
                w!("StillMeter"),
                MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONQUESTION,
            ) == IDOK
            {
                if let Err(e) = processes::reopen(&c) {
                    notify(hwnd, &format!("启动失败。{e}"), true);
                } else {
                    app(|a| {
                        if id - 50 < a.closed.len() {
                            a.closed.remove(id - 50);
                        }
                    });
                }
            }
        }
    } else {
        app(|a| {
            if let Some(p) = a.panel.as_mut() {
                match id {
                    40..=42 => {
                        p.closed = id == 42;
                        p.apps = id == 41;
                        p.page = 0;
                    }
                    45..=48 => {
                        p.sort = id - 45;
                        p.page = 0;
                        p.order();
                    }
                    56 => p.page = p.page.saturating_sub(1),
                    57 => p.page = (p.page + 1).min(p.pages() - 1),
                    _ => {}
                }
            }
        });
    }
}
unsafe fn action(hwnd: HWND, id: usize) {
    match id {
        30 | 40..=57 => program_action(hwnd, id),
        0..=4 => {
            app(|a| {
                if a.selected != id && a.animate {
                    a.from = (a.selected as f32 - id as f32) * 72. + a.slide;
                    a.slide = a.from;
                    a.start = Instant::now();
                    SetTimer(hwnd, 2, 16, None);
                }
                a.selected = id;
            });
        }
        5..=7 => app(|a| a.range = id - 5),
        SIZE => {
            let mut r = zeroed();
            GetWindowRect(hwnd, &mut r);
            app(|a| {
                a.mini = !a.mini;
                a.hover = NONE;
                a.panel = None;
            });
            KillTimer(hwnd, 3);
            resize(hwnd, r.left, r.top);
        }
        MIN => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        CLOSE => {
            DestroyWindow(hwnd);
            return;
        }
        PAUSE => app(|a| {
            a.paused = !a.paused;
            if a.paused {
                KillTimer(hwnd, 1);
            } else {
                a.monitor.reset();
                a.gap = true;
                SetTimer(hwnd, 1, a.interval, None);
            }
        }),
        RATE => app(|a| {
            a.settings = Some(Settings::new(a.custom, a.last_custom));
        }),
        CANCEL => app(|a| a.settings = None),
        APPLY => app(|a| {
            if a.apply_rate() && !a.paused {
                SetTimer(hwnd, 1, a.interval, None);
            }
        }),
        20..=24 | 27 | 28 => app(|a| {
            if let Some(ref mut d) = a.settings {
                d.click(id)
            }
        }),
        SAVE => export(hwnd),
        GPU => {
            let ok = app(|a| a.monitor.toggle_gpu());
            if !ok {
                notify(
                    hwnd,
                    "未检测到可用的 NVIDIA 显卡或 NVML 驱动。其他指标可继续使用。",
                    true,
                );
            }
        }
        _ => return,
    }
    InvalidateRect(hwnd, null(), 0);
}
unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rect = zeroed();
            GetClientRect(hwnd, &mut rect);
            let (w, h) = (rect.right, rect.bottom);
            if w > 0 && h > 0 {
                let mem = CreateCompatibleDC(dc);
                let bitmap = CreateCompatibleBitmap(dc, w, h);
                let old = SelectObject(mem, bitmap);
                app(|a| {
                    let canvas = canvas::Canvas::new(mem, a.scale);
                    a.draw(&canvas);
                });
                BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old);
                DeleteObject(bitmap);
                DeleteDC(mem);
            }
            EndPaint(hwnd, &ps);
        }
        WM_TIMER => {
            if wp == 4 {
                DestroyWindow(hwnd);
                return 0;
            }
            if wp == 3 {
                if IsIconic(hwnd) != 0 {
                    return 0;
                }
                app(|a| {
                    if let Some(p) = a.panel.as_mut() {
                        if !a.paused && !p.closed {
                            p.refresh();
                        }
                    }
                });
            } else if wp == 1 {
                let draw = app(|a| {
                    if a.paused {
                        return false;
                    }
                    let mut sample = a.monitor.sample();
                    sample.gap = a.gap
                        || sample
                            .tick
                            .duration_since(a.data.back().unwrap().tick)
                            .as_millis()
                            > a.interval as u128 * 3 + 1000;
                    a.gap = false;
                    push(&mut a.data, sample);
                    if a.interval < 500 && a.refresh.elapsed().as_millis() < 475 {
                        return false;
                    }
                    a.refresh = Instant::now();
                    true
                });
                if !draw {
                    return 0;
                }
            } else if wp == 2 {
                app(|a| {
                    let t = (a.start.elapsed().as_secs_f32() / 0.19).min(1.);
                    a.slide = a.from * (1. - t).powi(3);
                    if t >= 1. {
                        KillTimer(hwnd, 2);
                    }
                });
            }
            if IsIconic(hwnd) == 0 {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_DPICHANGED => {
            let r = *(lp as *const RECT);
            app(|a| a.scale = (wp & 65535) as f32 / 96.);
            resize(hwnd, r.left, r.top);
        }
        WM_LBUTTONDOWN => {
            let (id, drag) = app(|a| {
                (
                    a.target(lp),
                    a.mini || ((lp >> 16) as i16 as f32) < 56. * a.scale,
                )
            });
            if id == NONE && drag {
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            } else if id != PLOT {
                action(hwnd, id);
            }
        }
        WM_MOUSEMOVE => {
            let changed = app(|a| {
                let id = a.target(lp);
                let redraw = id != a.hover || id == PLOT;
                a.mouse = lp as i16 as f32 / a.scale;
                a.hover = id;
                redraw
            });
            if changed {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                InvalidateRect(hwnd, null(), 0);
            }
        }
        0x02a3 => {
            app(|a| a.hover = NONE);
            InvalidateRect(hwnd, null(), 0);
        }
        WM_SETCURSOR if lp & 0xffff == HTCLIENT as isize => {
            let cursor = match app(|a| a.hover) {
                PLOT => IDC_CROSS,
                NONE => IDC_ARROW,
                _ => IDC_HAND,
            };
            SetCursor(LoadCursorW(null_mut(), cursor));
            return 1;
        }
        WM_KEYDOWN if lp & (1 << 30) == 0 => {
            if let Some(id) = app(|a| a.settings.as_mut().map(|d| d.key(wp as u16))) {
                action(hwnd, id);
                return 0;
            }
            let id = match wp as u16 {
                0x50 if app(|a| a.mini) => NONE,
                0x50 => 30,
                VK_ESCAPE if app(|a| a.panel.is_some()) => 30,
                VK_SPACE => PAUSE,
                VK_ESCAPE if app(|a| a.mini) => SIZE,
                0x4d => SIZE,
                0x53 if GetKeyState(VK_CONTROL as i32) < 0 => SAVE,
                0x31..=0x35 => wp - 0x31,
                VK_UP => app(|a| (a.selected + 4) % 5),
                VK_DOWN => app(|a| (a.selected + 1) % 5),
                _ => NONE,
            };
            action(hwnd, id);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
use windows_sys::Win32::UI::Input::Ime::ImmDisableIME;
fn main() {
    unsafe {
        ImmDisableIME(0);
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 1,
        };
        if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
            return;
        }
        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = instance;
        wc.lpszClassName = w!("StillMeter1");
        wc.lpfnWndProc = Some(window);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(instance, 1 as _);
        RegisterClassW(&wc);
        let mut duration = None;
        for arg in std::env::args_os().skip(1) {
            let Some(arg) = arg.to_str() else { continue };
            if let Some(ms) = arg
                .strip_prefix("--interval-ms=")
                .and_then(|x| x.parse::<u32>().ok())
                .filter(|v| (100..=60000).contains(v))
            {
                app(|a| {
                    a.custom = true;
                    a.interval = ms;
                    a.last_custom = ms;
                });
            }
            if let Some(seconds) = arg
                .strip_prefix("--duration=")
                .and_then(|x| x.parse::<u32>().ok())
                .filter(|v| (1..=86400).contains(v))
            {
                duration = Some(seconds);
            }
        }
        let (w, h) = app(|a| a.size());
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            wc.lpszClassName,
            w!("StillMeter"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            x.max(0),
            y.max(0),
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let round = 2i32;
        DwmSetWindowAttribute(hwnd, 33, (&round as *const i32).cast(), 4);
        SetTimer(hwnd, 1, app(|a| a.interval), None);
        if let Some(seconds) = duration {
            SetTimer(hwnd, 4, seconds * 1000, None);
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        let mut m = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        GdiplusShutdown(token);
    }
}

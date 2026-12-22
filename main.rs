#![windows_subsystem = "windows"]
mod canvas;
mod capture;
mod dialogs;
mod hardware;
mod identity;
mod preferences;
mod scroll;
use dialogs::Dialog;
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
    hardware: Vec<(String, String)>,
    hwscroll: scroll::Scroll,
    device: bool,
    welcome: Option<identity::Portrait>,
    dialog: Option<Dialog>,
    position: (i32, i32),
    zoom: f32,
    dpi: f32,
    sizing: Option<(i32, i32, f32)>,
    ephemeral: bool,
    warned: bool,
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
            let mut a = Self {
                hardware: vec![],
                hwscroll: Default::default(),
                device: false,
                welcome: None,
                dialog: None,
                position: (i32::MIN, 0),
                zoom: 1.,
                dpi: GetDpiForSystem() as f32 / 96.,
                sizing: None,
                ephemeral: false,
                warned: false,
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
            };
            a.refresh_hw();
            a
        }
    }
    fn size(&self) -> (i32, i32) {
        let (w, h) = if self.mini { MINI } else { (W, H) };
        (
            (w as f32 * self.scale).round() as i32,
            (h as f32 * self.scale).round() as i32,
        )
    }
    fn list(&mut self) -> Option<&mut scroll::Scroll> {
        if self.settings.is_some() || self.welcome.is_some() || self.dialog.is_some() || self.mini {
            return None;
        }
        if self.device {
            return Some(&mut self.hwscroll);
        }
        self.panel.as_mut().map(|p| &mut p.scroll)
    }
    fn target(&self, l: LPARAM) -> usize {
        let x = (l as i16 as f32 / self.scale) as i32;
        let y = ((l >> 16) as i16 as f32 / self.scale) as i32;
        if let Some(d) = &self.dialog {
            return d.hit(x, y);
        }
        if self.welcome.is_some() {
            return if (517..=822).contains(&x) && (438..=486).contains(&y) {
                70
            } else if hit(false, x, y) == CLOSE {
                CLOSE
            } else {
                NONE
            };
        }
        if let Some(d) = &self.settings {
            return d.hit(x, y);
        }
        if !self.mini && (71..569).contains(&y) && x >= 234 {
            if let Some(p) = &self.panel {
                return p.hit(x, y);
            }
            if self.device {
                return if self.hwscroll.hit(x, y) {
                    BAR
                } else if (845..=958).contains(&x) && (94..=131).contains(&y) {
                    34
                } else {
                    NONE
                };
            }
            if self.selected == 4 {
                if !self.monitor.enabled() {
                    return if (320..=484).contains(&x) && (411..=455).contains(&y) {
                        GPU
                    } else {
                        NONE
                    };
                }
                if (478..=597).contains(&x) && (207..=256).contains(&y) {
                    return GPU;
                }
            }
        }
        hit(self.mini, x, y)
    }
    fn persist(&mut self) {
        if !self.ephemeral && !self.warned && preferences::Prefs::store(self).is_err() {
            self.warned = true;
            self.dialog = Some(Dialog::Notice(
                "设置写入失败。请检查本地应用数据目录权限。".into(),
            ));
        }
    }
    fn refresh_hw(&mut self) {
        self.hardware = hardware::identify();
        self.hwscroll
            .layout(146., 400., self.hardware.len() as f32 * 50.);
    }
    fn restore(&mut self) {
        if self.ephemeral {
            return;
        }
        let p = preferences::Prefs::read();
        self.range = p.range;
        self.selected = p.selected;
        self.last_custom = p.ms;
        self.custom = p.custom;
        if p.custom {
            self.interval = p.ms
        }
        self.zoom = p.zoom;
        self.mini = p.mini && p.seen;
        if let Some(loc) = p.location {
            self.position = loc;
        }
        if !p.seen {
            self.welcome = Some(identity::Portrait::new());
        }
        if p.gpu && !self.monitor.toggle_gpu() {
            self.mini = false;
            self.dialog = Some(Dialog::Notice(
                "无法恢复显卡监控，请检查 NVIDIA 驱动。".into(),
            ));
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
unsafe fn notify(hwnd: HWND, s: &str, _err: bool) {
    if app(|a| a.mini) {
        action(hwnd, SIZE);
    }
    app(|a| {
        a.dialog = Some(Dialog::Notice(s.into()));
    });
    InvalidateRect(hwnd, null(), 0);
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
    match id {
        30..=32 => {
            app(|a| {
                a.device = id == 32;
                if id == 30 {
                    a.panel = Some(processes::Panel::new(a.selected.min(2)))
                } else {
                    a.panel = None
                }
            });
            if id == 30 {
                SetTimer(hwnd, 3, 2000, None);
            } else {
                KillTimer(hwnd, 3);
            }
        }
        33 => app(|a| a.dialog = Some(Dialog::About)),
        34 => app(|a| a.refresh_hw()),
        43 | 44 => {
            let mut dir = [0u16; 512];
            let len = windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                dir.as_mut_ptr(),
                512,
            ) as usize;
            if len == 0 || len >= dir.len() {
                notify(hwnd, "Windows 系统目录不可用。", true);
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
        }
        40..=42 | 45..=48 => app(|a| {
            if let Some(p) = a.panel.as_mut() {
                if id <= 42 {
                    p.closed = id == 42;
                    p.apps = id == 41;
                } else {
                    p.sort = id - 45;
                    p.order();
                }
                p.selection = None;
                p.layout();
                p.scroll.jump(0.);
            }
        }),
        10000.. => app(|a| {
            let Some(p) = a.panel.as_mut() else { return };
            let index = id % 10000;
            let row = if p.closed {
                a.closed.get(index).map(|x| x.row.clone())
            } else {
                p.pick(index)
            };
            if let Some(row) = row {
                p.selection = Some((row.pid, row.born));
                if id >= 20000 && row.window {
                    a.dialog = Some(if p.closed {
                        Dialog::Reopen(a.closed[index].clone(), index)
                    } else {
                        Dialog::Close(row)
                    });
                }
            }
        }),
        70 => app(|a| a.welcome = None),
        71 => app(|a| a.dialog = None),
        72 => {
            let d = app(|a| a.dialog.take());
            match d {
                Some(Dialog::Close(row)) => {
                    if let Some(c) = processes::request_close(&row) {
                        app(|a| {
                            a.closed.insert(0, c);
                            a.closed.truncate(6);
                        });
                    } else {
                        notify(hwnd, "窗口已改变、已退出或没有权限。", true);
                    }
                }
                Some(Dialog::Reopen(c, i)) => {
                    if let Err(e) = processes::reopen(&c) {
                        notify(hwnd, &format!("启动失败。{e}"), true);
                    } else {
                        app(|a| {
                            if i < a.closed.len() {
                                a.closed.remove(i);
                            }
                        });
                    }
                }
                _ => {}
            }
        }
        73 => {
            let code = windows_sys::Win32::UI::Shell::ShellExecuteW(
                hwnd,
                w!("open"),
                w!("https://github.com/SILENTGOD0726/StillMeter/releases/latest"),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            if code as usize <= 32 {
                notify(hwnd, "无法启动浏览器，请手动打开 GitHub 发布页。", true);
            }
        }
        74 => app(|a| {
            a.dialog = None;
            a.welcome = Some(identity::Portrait::new());
        }),
        _ => {}
    }
}

unsafe fn action(hwnd: HWND, id: usize) {
    match id {
        30..=34 | 40..=48 | 70..=74 | 10000.. => program_action(hwnd, id),
        0..=4 => {
            program_action(hwnd, 31);
            app(|a| {
                if a.selected != id && a.animate {
                    a.from = (a.selected as f32 - id as f32) * 81. + a.slide;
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
                a.device = false;
                a.scale = if a.mini { a.dpi } else { a.dpi * a.zoom };
            });
            KillTimer(hwnd, 3);
            resize(hwnd, r.left, r.top);
        }
        MIN => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        CLOSE | 75 => {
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
    if matches!(id, 0..=7 | 9 | 14 | 25 | 70) {
        app(|a| a.persist())
    }
    InvalidateRect(hwnd, null(), 0);
}
unsafe fn scroll_by(hwnd: HWND, d: f32) {
    app(|a| {
        let animate = a.animate;
        if let Some(list) = a.list() {
            list.by(d, animate);
            if animate {
                SetTimer(hwnd, 5, 16, None);
            }
        }
    });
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
            if wp == 5 {
                if !app(|a| a.list().is_some_and(|s| s.advance())) {
                    KillTimer(hwnd, 5);
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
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
                        if !a.paused && !p.closed && a.dialog.is_none() && !p.scroll.dragging() {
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
            app(|a| {
                a.dpi = (wp & 65535) as f32 / 96.;
                a.scale = a.dpi * if a.mini { 1. } else { a.zoom };
            });
            resize(hwnd, r.left, r.top);
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(lp as *mut MINMAXINFO);
            let (w, h) = app(|a| {
                if a.mini {
                    a.size()
                } else {
                    ((850. * a.dpi) as i32, (544. * a.dpi) as i32)
                }
            });
            mm.ptMinTrackSize = POINT { x: w, y: h };
        }
        WM_MOVE => {
            if IsIconic(hwnd) == 0 {
                let mut r = zeroed();
                GetWindowRect(hwnd, &mut r);
                if r.left > -30000 {
                    app(|a| a.position = (r.left, r.top));
                }
            }
        }
        WM_EXITSIZEMOVE => app(|a| a.persist()),
        WM_MOUSEWHEEL => {
            let delta = (wp >> 16) as i16 as f32;
            let mut lines = 3u32;
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                (&mut lines as *mut u32).cast(),
                0,
            );
            let step = if lines == u32::MAX {
                352.
            } else {
                44. * lines.min(20) as f32
            };
            scroll_by(hwnd, -delta / 120. * step);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let active = app(|a| {
                let resizing = a.sizing.take().is_some();
                if resizing {
                    a.persist();
                }
                if let Some(s) = a.list() {
                    let drag = s.dragging();
                    s.end();
                    drag || resizing
                } else {
                    resizing
                }
            });
            if active && msg == WM_LBUTTONUP {
                ReleaseCapture();
            }
            if active {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_LBUTTONDOWN => {
            let (id, drag) = app(|a| {
                (
                    a.target(lp),
                    a.mini || ((lp >> 16) as i16 as f32) < 56. * a.scale,
                )
            });
            if id == BAR {
                app(|a| {
                    let y = (lp >> 16) as i16 as f32 / a.scale;
                    if let Some(s) = a.list() {
                        s.begin(y);
                    }
                });
                SetCapture(hwnd);
                InvalidateRect(hwnd, null(), 0);
            } else if id == GRIP {
                let mut point = zeroed();
                GetCursorPos(&mut point);
                app(|a| a.sizing = Some((point.x, point.y, a.zoom)));
                SetCapture(hwnd);
            } else if id == NONE && drag {
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            } else if id != PLOT {
                action(hwnd, id);
            }
        }
        WM_MOUSEMOVE => {
            if let Some((x, y, z)) = app(|a| a.sizing) {
                let mut point = zeroed();
                GetCursorPos(&mut point);
                let mut r = zeroed();
                GetWindowRect(hwnd, &mut r);
                let mut mi: MONITORINFO = zeroed();
                mi.cbSize = size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                app(|a| {
                    let dx = (point.x - x) as f32 / W as f32;
                    let dy = (point.y - y) as f32 / H as f32;
                    let cap = ((mi.rcWork.right - mi.rcWork.left) as f32 / W as f32)
                        .min((mi.rcWork.bottom - mi.rcWork.top) as f32 / H as f32)
                        / a.dpi;
                    a.zoom = (z + if dx.abs() > dy.abs() { dx } else { dy } / a.dpi)
                        .clamp(0.85, cap.clamp(0.85, 1.8));
                    a.scale = a.dpi * a.zoom;
                });
                resize(hwnd, r.left, r.top);
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if app(|a| {
                let y = (lp >> 16) as i16 as f32 / a.scale;
                if let Some(s) = a.list() {
                    if s.dragging() {
                        s.drag_to(y);
                        return true;
                    }
                }
                false
            }) {
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }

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
                GRIP => IDC_SIZENWSE,
                PLOT => IDC_CROSS,
                NONE => IDC_ARROW,
                _ => IDC_HAND,
            };
            SetCursor(LoadCursorW(null_mut(), cursor));
            return 1;
        }
        WM_KEYDOWN => {
            let key = wp as u16;
            if key == VK_F12 {
                if let Err(e) = app(|a| capture::save(a)) {
                    notify(hwnd, &format!("截图保存失败。{e}"), true);
                }
                return 0;
            }
            if app(|a| a.dialog.is_some()) {
                if key == VK_ESCAPE {
                    action(hwnd, 71)
                } else if key == VK_RETURN && app(|a| matches!(a.dialog, Some(Dialog::Notice(_)))) {
                    action(hwnd, 72)
                }
                return 0;
            }
            if app(|a| a.welcome.is_some()) {
                if key == VK_RETURN || key == VK_ESCAPE {
                    action(hwnd, 70)
                }
                return 0;
            }
            if app(|a| a.list().is_some()) {
                let dy = match key {
                    VK_UP => -44.,
                    VK_DOWN => 44.,
                    VK_PRIOR => -352.,
                    VK_NEXT => 352.,
                    VK_HOME => -1e7,
                    VK_END => 1e7,
                    _ => 0.,
                };
                if dy != 0. {
                    scroll_by(hwnd, dy);
                    return 0;
                }
            }
            if lp & (1 << 30) != 0 && key != VK_BACK {
                return 0;
            }

            if let Some(id) = app(|a| a.settings.as_mut().map(|d| d.key(wp as u16))) {
                action(hwnd, id);
                return 0;
            }
            let id = match wp as u16 {
                0x50 if app(|a| a.mini) => NONE,
                0x50 => {
                    if app(|a| a.panel.is_some()) {
                        31
                    } else {
                        30
                    }
                }
                0x48 if !app(|a| a.mini) => {
                    if app(|a| a.device) {
                        31
                    } else {
                        32
                    }
                }
                VK_ESCAPE if app(|a| a.panel.is_some() || a.device) => 31,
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
        WM_DESTROY => {
            app(|a| {
                a.persist();
                a.welcome = None;
            });
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
use windows_sys::Win32::UI::Input::Ime::ImmDisableIME;
fn main() {
    unsafe {
        ImmDisableIME(0);
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(w!(
            "SILENTGOD0726.StillMeter"
        ));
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
        app(|a| {
            a.ephemeral = std::env::args_os()
                .any(|s| s.to_string_lossy().starts_with("--duration=") || s == "--temporary");
            a.restore();
        });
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
        let mut work: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        let (w, h) = app(|a| {
            let fit = ((work.right - work.left) as f32 / W as f32)
                .min((work.bottom - work.top) as f32 / H as f32);
            if !a.mini {
                a.zoom = a.zoom.min((fit / a.dpi).max(0.6));
            }
            a.scale = a.dpi * if a.mini { 1. } else { a.zoom };
            a.size()
        });
        let (x, y) = app(|a| {
            if a.position.0 == i32::MIN {
                (
                    (work.right + work.left - w) / 2,
                    (work.bottom + work.top - h) / 2,
                )
            } else {
                a.position
            }
        });
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            wc.lpszClassName,
            w!("StillMeter · 性能监视器"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            app(|a| a.welcome = None);
            GdiplusShutdown(token);
            return;
        }
        resize(hwnd, x, y);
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

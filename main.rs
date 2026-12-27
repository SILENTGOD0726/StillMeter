#![windows_subsystem = "windows"]
mod adapters;
mod canvas;
mod capture;
mod cpu_channels;
mod dialogs;
mod frames;
mod hardware;
mod http;
mod identity;
mod instance;
mod memory_tools;
mod preferences;
mod ram_specs;
mod scroll;
mod sensors;
mod updates;
mod window_fx;
mod windows_cpu;
mod workers;
// Only baseline protocol regression tests retain the old implementation.
#[cfg(test)]
#[allow(dead_code)]
mod system_cleanup;
mod tools_view;
mod tray;
use dialogs::Dialog;
#[cfg(test)]
mod checks;
mod processes;
mod review;
mod sampling;
use sampling::{Settings, APPLY, CANCEL};
mod monitor;
mod motion;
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
use tools_view::*;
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
    frames: frames::Meter,
    updates: updates::Checker,
    cleaner: memory_tools::Cleaner,
    tray: tray::Tray,
    ram: ram_specs::RamSpecs,
    sensor_source: Option<sensors::Source>,
    tools_page: usize,
    cpu_detail: bool,
    hardware_detail: bool,
    cpu_scroll: scroll::Scroll,
    dock_config: tools_view::Dock,
    docked: bool,
    screens: usize,
    inventory_job: Option<workers::Job<workers::Inventory>>,
    hardware: Vec<(String, String)>,
    hwscroll: scroll::Scroll,
    device: bool,
    welcome: Option<identity::Portrait>,
    dialog: Option<Dialog>,
    position: (i32, i32),
    zoom: f32,
    extent: (f32, f32),
    dpi: f32,
    refit_on_restore: bool,
    minimized: bool,
    sizing: Option<window_fx::Drag>,
    window_fx: Option<window_fx::Tween>,
    ephemeral: bool,
    warned: bool,
    monitor: Monitor,
    data: History,
    pin: Option<review::Pin>,
    scrubbing: bool,
    scale: f32,
    mini: bool,
    paused: bool,
    selected: usize,
    range: usize,
    hover: usize,
    mouse: f32,
    interval: u32,
    panel: Option<processes::Panel>,
    return_to_chart: bool,
    closed: Vec<processes::Closed>,
    settings: Option<Settings>,
    custom: bool,
    last_custom: u32,
    refresh: Instant,
    gap: bool,
    motion: motion::Motion,
    portrait: Option<identity::Portrait>,
    animate: bool,
    animation: Option<bool>,
    status_hint: Option<&'static str>,
    system_animation: bool,
    feedback: motion::Feedback,
}
impl App {
    fn current_sample(&self) -> Sample {
        let mut s = self.monitor.display(self.data.back().unwrap(), self.paused);
        if !self.paused
            && (self.sensor_source.is_none()
                || s.tick.elapsed().as_secs() >= 5
                || self
                    .sensor_source
                    .as_ref()
                    .is_some_and(|source| !source.fresh()))
        {
            s.advanced = Default::default();
        }
        s
    }
    fn new() -> Self {
        unsafe {
            let (monitor, first) = Monitor::placeholder();
            let mut data = History::new();
            push(&mut data, first);
            let mut animate = 1i32;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animate as *mut i32).cast(),
                0,
            );
            let mut a = Self {
                updates: Default::default(),
                cleaner: memory_tools::Cleaner::new(),
                tray: Default::default(),
                ram: ram_specs::RamSpecs::default(),
                sensor_source: None,
                tools_page: 0,
                cpu_detail: false,
                hardware_detail: false,
                cpu_scroll: Default::default(),
                dock_config: tools_view::Dock::default(),
                docked: false,
                screens: 1,
                inventory_job: None,
                hardware: vec![],
                hwscroll: Default::default(),
                device: false,
                welcome: None,
                dialog: None,
                position: (i32::MIN, 0),
                zoom: 1.,
                extent: (W as f32, H as f32),
                dpi: GetDpiForSystem() as f32 / 96.,
                refit_on_restore: false,
                minimized: false,
                sizing: None,
                window_fx: None,
                ephemeral: false,
                warned: false,
                frames: Default::default(),
                monitor,
                data,
                pin: None,
                scrubbing: false,
                scale: GetDpiForSystem() as f32 / 96.,
                mini: false,
                paused: false,
                selected: 0,
                range: 0,
                hover: NONE,
                mouse: 0.,
                interval: sampling::DEFAULT,
                panel: None,
                return_to_chart: false,
                closed: Vec::new(),
                settings: None,
                custom: false,
                last_custom: 250,
                refresh: Instant::now(),
                gap: false,
                motion: Default::default(),
                portrait: None,
                animate: animate != 0,
                system_animation: animate != 0,
                animation: None,
                status_hint: None,
                feedback: Default::default(),
            };
            if cfg!(test) {
                a.apply_inventory((ram_specs::RamSpecs::read(), hardware::identify()));
            }
            a
        }
    }
    fn size(&self) -> (i32, i32) {
        let (w, h) = if self.docked {
            (DOCK_WIDTH, self.dock_config.height())
        } else if self.mini {
            MINI
        } else {
            return (
                (self.extent.0 * self.scale).round() as i32,
                (self.extent.1 * self.scale).round() as i32,
            );
        };
        (
            (w as f32 * self.scale).round() as i32,
            (h as f32 * self.scale).round() as i32,
        )
    }
    // The drawer uses native logical dimensions. The expanded view gives the
    // chart all available space while keeping type at a uniform aspect ratio.
    fn axes(&self) -> (f32, f32) {
        if self.mini || self.docked || self.drawer() {
            return (self.scale, self.scale);
        }
        (
            self.scale * self.extent.0 / W as f32,
            self.scale * self.extent.1 / H as f32,
        )
    }
    fn reset_process_rates(&mut self, hwnd: HWND) {
        if let Some(panel) = self.panel.as_mut() {
            panel.reset_baseline(self.paused);
            if !panel.closed && (!self.paused || panel.needs_initial()) {
                panel.request(hwnd);
            }
        }
    }
    fn sync_screens(&mut self, count: usize) {
        self.screens = count.max(1);
        if self.dock_config.display > self.screens {
            self.dock_config.display = 0;
        }
    }
    fn main_bounds(&mut self, r: RECT, dpi: f32, x: i32, y: i32) -> RECT {
        if dpi.is_finite() && dpi > 0. {
            self.dpi = dpi;
        }
        self.fit_work(r.right - r.left, r.bottom - r.top);
        let (w, h) = self.size();
        let left = x.min(r.right - w).max(r.left);
        let top = y.min(r.bottom - h).max(r.top);
        RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }
    fn fit_work(&mut self, width: i32, height: i32) {
        if self.docked || width < 1 || height < 1 {
            return;
        }
        let (w, h) = if self.mini { MINI } else { (W, H) };
        self.scale = (self.dpi * if self.mini { 1. } else { self.zoom })
            .min(width as f32 / w as f32)
            .min(height as f32 / h as f32);
        if !self.mini {
            self.extent.0 = self.extent.0.min((width as f32 / self.scale).max(W as f32));
            self.extent.1 = self
                .extent
                .1
                .min((height as f32 / self.scale).max(H as f32));
        }
    }
    fn drawer(&self) -> bool {
        !self.mini
            && !self.docked
            && (self.extent.0 < W as f32 - 0.5 || self.extent.1 < H as f32 - 0.5)
    }
    fn list(&mut self) -> Option<&mut scroll::Scroll> {
        if self.drawer() {
            return None;
        }
        if self.settings.is_some()
            || self.welcome.is_some()
            || self.dialog.is_some()
            || self.mini
            || self.docked
        {
            return None;
        }
        if self.tools_page == SENSOR_TAB && self.cpu_detail {
            return Some(&mut self.cpu_scroll);
        }
        if self.tools_page == MEMORY_TAB && self.cleaner.history_open {
            return Some(&mut self.cleaner.scroll);
        }
        if self.device {
            return Some(&mut self.hwscroll);
        }
        self.panel.as_mut().map(|p| &mut p.scroll)
    }
    fn overlay_blocks(&self, x: i32, y: i32) -> bool {
        let (sx, sy) = self.axes();
        self.motion
            .blocks_input((x as f32 / sx) as i32, (y as f32 / sy) as i32)
    }
    fn target(&self, l: LPARAM) -> usize {
        let x = (l as i16 as f32 / self.axes().0) as i32;
        let y = ((l >> 16) as i16 as f32 / self.axes().1) as i32;
        if self.docked {
            return tools_view::dock_hit(x, y, self.dock_config.height());
        }
        if self.drawer() {
            return self.drawer_hit(x as f32, y as f32);
        }
        if let Some(d) = &self.dialog {
            let id = d.hit(x, y);
            if id == FRAME_CHANGE
                && (self.frames.active()
                    || self.frames.requires_selection()
                    || self.panel.as_ref().and_then(|p| p.selected()).is_none())
            {
                return NONE;
            }
            return id;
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
            if self.tools_page == MEMORY_TAB {
                return tools_view::memory_hit(x, y, &self.cleaner);
            }
            if self.tools_page == SENSOR_TAB {
                if self.cpu_detail {
                    return if self.cpu_scroll.hit(x, y) {
                        BAR
                    } else if (601..=800).contains(&x) && (101..=137).contains(&y) {
                        if self.current_sample().channels.is_ok() {
                            CPU_VIEW
                        } else {
                            READ_SOURCES
                        }
                    } else if (813..=956).contains(&x) && (94..=136).contains(&y) {
                        CPU_DETAIL
                    } else {
                        NONE
                    };
                }
                return if !self.monitor.enabled()
                    && (746..=889).contains(&x)
                    && (250..=279).contains(&y)
                {
                    GPU
                } else {
                    tools_view::sensor_hit(x, y)
                };
            }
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
            if self.pin.is_none() && (572..=721).contains(&x) && (100..=139).contains(&y) {
                return FRAME_VIEW;
            }
            if self.pin.is_some() && (602..=755).contains(&x) && (530..=565).contains(&y) {
                return AT_TIME;
            }
            if self.pin.is_some() && (596..=725).contains(&x) && (97..=141).contains(&y) {
                return LIVE;
            }
            if self.pin.is_none()
                && self.selected == 0
                && (628..=789).contains(&x)
                && (181..=259).contains(&y)
            {
                return CPU_DETAIL;
            }
            if self.selected == 4 {
                if !self.monitor.enabled() && self.review_sample().is_none() {
                    return if (320..=484).contains(&x) && (411..=455).contains(&y) {
                        GPU
                    } else {
                        NONE
                    };
                }
                if self.review_sample().is_none() && (180..=566).contains(&y) {
                    if matches!(hit(false, x, y), PLOT | PEAK) && !self.has_gpu_history() {
                        return NONE;
                    }
                    if (478..=597).contains(&x) && (207..=256).contains(&y) {
                        return GPU;
                    }
                }
            }
        }
        if !self.mini
            && (self.status_hint.is_some() || self.frames.active())
            && (350..=449).contains(&x)
            && (581..=626).contains(&y)
        {
            return if self.status_hint.is_some() {
                OPEN_SHOTS
            } else {
                FRAME_VIEW
            };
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
    fn refresh_hw(&mut self, hwnd: HWND) {
        if self.inventory_job.is_none() {
            self.inventory_job = workers::Job::start(hwnd, workers::HARDWARE, || {
                (ram_specs::RamSpecs::read(), hardware::identify())
            });
        }
    }
    fn apply_inventory(&mut self, (ram, hardware): workers::Inventory) {
        self.ram = ram;
        self.hardware = hardware;
        let slots = if self.ram.slots > 0 {
            format!(" · 已装 {} / {} 槽", self.ram.installed, self.ram.slots)
        } else {
            String::new()
        };
        self.hardware
            .push(("内存传输率".into(), format!("{}{slots}", self.ram.rate())));
        self.hardware
            .push(("内存配置电压".into(), self.ram.voltage()));
        self.hwscroll
            .layout(146., 400., self.hardware.len() as f32 * 50.);
    }
    fn restore(&mut self) {
        let p = if self.ephemeral {
            preferences::Prefs::parse("")
        } else {
            preferences::Prefs::read()
        };
        self.apply_prefs(p);
        self.portrait = identity::Portrait::local();
    }
    fn overlay_bounds(&self) -> Option<[i32; 4]> {
        if let Some(ref d) = self.dialog {
            Some(
                if matches!(
                    d,
                    Dialog::Breakdown(_)
                        | Dialog::Frames
                        | Dialog::FramePicker { .. }
                        | Dialog::Extensions
                        | Dialog::Sources
                ) {
                    [154, 66, 692, 508]
                } else if matches!(d, Dialog::About) {
                    [256, 66, 488, 508]
                } else {
                    [279, 208, 442, 232]
                },
            )
        } else if self.settings.is_some() {
            Some([309, 174, 382, 292])
        } else if self.welcome.is_some() {
            Some([131, 97, 738, 446])
        } else {
            None
        }
    }
    fn sync_animation(&mut self) {
        self.animate = self.animation.unwrap_or(self.system_animation);
        if !self.animate {
            self.motion = Default::default();
            self.feedback = Default::default();
            if let Some(list) = self.list() {
                list.finish();
            }
        }
    }
    fn cycle_animation(&mut self) {
        self.animation = match self.animation {
            None => Some(!self.system_animation),
            Some(v) if v != self.system_animation => Some(self.system_animation),
            _ => None,
        };
        self.sync_animation();
        self.persist();
    }
    fn apply_prefs(&mut self, p: preferences::Prefs) {
        self.extent = p.extent;
        self.updates.automatic = p.auto_update && !self.ephemeral;
        self.animation = p.animation;
        self.sync_animation();
        self.cleaner.options = p.cleaner;
        self.cleaner.excluded = p.excluded;
        self.dock_config = p.dock;
        if p.advanced {
            self.sensor_source = sensors::Source::new().ok();
        }
        self.monitor.set_channels(p.channels);
        self.range = p.range;
        self.selected = p.selected;
        self.last_custom = p.ms;
        self.custom = p.custom;
        if p.custom {
            self.interval = p.ms
        }
        self.zoom = p.zoom;
        self.mini = p.mini;
        if let Some(loc) = p.location {
            self.position = loc;
        }
        // A missing driver must never block startup.
        if p.gpu != self.monitor.enabled() {
            self.monitor.toggle_gpu();
        }
        // Start the visible history with the restored sources, even at long intervals.
        self.monitor.reset();
        if self.monitor.background.is_none() {
            *self.data.back_mut().unwrap() = self.monitor.sample_at(self.interval);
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
    if app(|a| a.docked) {
        action(hwnd, DOCK);
    }
    if app(|a| a.mini) {
        action(hwnd, SIZE);
    }
    if app(|a| a.drawer()) {
        action(hwnd, EXPAND);
    }
    app(|a| {
        a.dialog = Some(Dialog::Notice(s.into()));
    });
    InvalidateRect(hwnd, null(), 0);
}
unsafe fn export(hwnd: HWND, history: bool) {
    let mut path = [0u16; 1024];
    let t = app(|a| a.data.back().unwrap().time);
    let prefix = if history {
        "StillMeter-Cleanup"
    } else {
        "StillMeter"
    };
    let name = wide(&format!(
        "{prefix}-{:04}{:02}{:02}-{:02}{:02}{:02}.csv",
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
    let result = File::create(file).and_then(|f| {
        app(|a| {
            if history {
                a.cleaner.write_history(BufWriter::new(f))
            } else {
                csv(&a.data, BufWriter::new(f)).map(|_| a.data.len())
            }
        })
    });
    match result {
        Ok(n) => notify(hwnd, &format!("已导出 {n} 条记录。"), false),
        Err(e) => notify(hwnd, &format!("无法保存日志。\n{e}"), true),
    }
}
unsafe fn refit(hwnd: HWND) {
    if app(|a| a.window_fx.is_some()) {
        // A tween owns the window rectangle until its final frame.
        SetTimer(hwnd, 18, 80, None);
        return;
    }
    if IsIconic(hwnd) != 0 {
        app(|a| a.refit_on_restore = true);
        return;
    }
    if app(|a| a.docked) {
        place_dock(hwnd);
        return;
    }
    let mut r = zeroed();
    if GetWindowRect(hwnd, &mut r) == 0 {
        return;
    }
    let dpi = GetDpiForWindow(hwnd);
    if dpi > 0 {
        app(|a| {
            a.dpi = dpi as f32 / 96.;
            a.sizing = None;
        });
    }
    resize(hwnd, r.left, r.top);
    InvalidateRect(hwnd, null(), 0);
}
unsafe fn resize(hwnd: HWND, x: i32, y: i32) {
    resize_main(hwnd, x, y, false);
}
unsafe fn resize_main(hwnd: HWND, x: i32, y: i32, undock: bool) {
    if app(|a| a.docked) {
        place_dock(hwnd);
        return;
    }
    // A dock may be on another display. Resolve the saved main origin
    // before clamping, including monitors left of the primary screen.
    let mon = if undock {
        MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)
    } else {
        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
    };
    resize_on(hwnd, x, y, undock, mon);
}
unsafe fn resize_on(hwnd: HWND, x: i32, y: i32, undock: bool, mon: HMONITOR) {
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut info) == 0 {
        return;
    }
    let (mut dx, mut dy) = (0, 0);
    let dpi = if undock && GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) >= 0 && dx > 0
    {
        dx as f32 / 96.
    } else {
        app(|a| a.dpi)
    };
    let (rect, mini) = app(|a| (a.main_bounds(info.rcWork, dpi, x, y), a.mini));
    let (left, top, w, h) = (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    );
    if undock
        && window_fx::transition_to(
            hwnd,
            window_fx::Kind::Undock,
            RECT {
                left,
                top,
                right: left + w,
                bottom: top + h,
            },
        )
    {
        return;
    }
    SetWindowPos(
        hwnd,
        if mini { HWND_TOPMOST } else { HWND_NOTOPMOST },
        left,
        top,
        w,
        h,
        SWP_NOACTIVATE,
    );
}
unsafe fn update_tool_timer(hwnd: HWND) {
    if app(|a| {
        a.tools_page == MEMORY_TAB
            || a.cleaner.pending()
            || a.tray.active
            || a.cleaner.running_auto()
            || a.cleaner.busy()
            || a.monitor.channels_enabled()
            || a.sensor_source.is_some()
    }) {
        SetTimer(hwnd, 6, 1000, None);
    } else {
        KillTimer(hwnd, 6);
    }
}

unsafe fn monitors() -> Vec<HMONITOR> {
    unsafe extern "system" fn record(
        monitor: HMONITOR,
        _: HDC,
        bounds: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        (&mut *(data as *mut Vec<(HMONITOR, i32, i32)>)).push((
            monitor,
            (*bounds).left,
            (*bounds).top,
        ));
        1
    }
    let mut seen: Vec<(HMONITOR, i32, i32)> = Vec::new();
    EnumDisplayMonitors(
        null_mut(),
        null(),
        Some(record),
        (&mut seen as *mut Vec<_>) as isize,
    );
    seen.sort_by_key(|&(_, x, y)| (x, y));
    seen.into_iter().map(|(handle, _, _)| handle).collect()
}

unsafe fn place_dock(hwnd: HWND) {
    position_dock(hwnd, false);
}
unsafe fn position_dock(hwnd: HWND, transition: bool) {
    let all = monitors();
    let (cfg, default_dpi) = app(|a| {
        a.sync_screens(all.len());
        (a.dock_config, a.dpi)
    });
    let mon = all
        .get(cfg.display.wrapping_sub(1))
        .copied()
        .unwrap_or_else(|| MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
    let mut info: MONITORINFO = zeroed();
    info.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut info) == 0 {
        return;
    }
    let mut dpi_x = 96;
    let mut dpi_y = 96;
    let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) >= 0 {
        dpi_x as f32 / 96.
    } else {
        default_dpi
    };
    let r = info.rcWork;
    let fit = ((r.right - r.left - 20) as f32 / DOCK_WIDTH as f32)
        .min((r.bottom - r.top - 20) as f32 / cfg.height() as f32);
    let (w, h) = app(|a| {
        a.dpi = dpi;
        a.scale = dpi.min(fit).max(0.3);
        a.size()
    });
    let left = if cfg.right {
        r.right - w - 10
    } else {
        r.left + 10
    };
    let top = r.top + 10;
    if transition
        && window_fx::transition_to(
            hwnd,
            window_fx::Kind::Dock,
            RECT {
                left,
                top,
                right: left + w,
                bottom: top + h,
            },
        )
    {
        return;
    }
    SetWindowPos(
        hwnd,
        if cfg.top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        },
        left,
        r.top + 10,
        w,
        h,
        SWP_NOACTIVATE,
    );
}

unsafe fn tool_action(hwnd: HWND, id: usize) {
    match id {
        SENSOR_TAB | MEMORY_TAB => {
            program_action(hwnd, 31);
            let count = monitors().len().max(1);
            app(|a| {
                a.tools_page = id;
                a.sync_screens(count);
                if id == MEMORY_TAB {
                    a.cleaner.history_open = false;
                    a.cleaner.refresh();
                    a.cleaner.observe_pages(true);
                }
            });
        }
        CLEAN => app(|a| {
            if !a.cleaner.busy() && a.cleaner.options.targets == memory_tools::WORKING {
                a.dialog = Some(Dialog::MemoryClean(memory_tools::WORKING));
            }
        }),
        WORK => app(|a| {
            a.cleaner.options.targets = if a.cleaner.options.targets == 0 {
                memory_tools::WORKING
            } else {
                0
            }
        }),
        CLEAN_RESET => app(|a| a.cleaner.options.targets = memory_tools::WORKING),
        CLEAN_HISTORY => app(|a| a.cleaner.history_open = !a.cleaner.history_open),
        HISTORY_SAVE => {
            if app(|a| !a.cleaner.history.is_empty()) {
                export(hwnd, true);
            }
        }
        CPU_VIEW => app(|a| {
            a.hardware_detail = !a.hardware_detail;
            a.layout_channels();
            a.cpu_scroll.jump(0.);
        }),
        CHANNEL_SOURCE => app(|a| {
            a.monitor.set_channels(!a.monitor.channels_enabled());
            a.hardware_detail = a.monitor.channels_enabled();
            a.layout_channels();
            a.cpu_scroll.jump(0.);
        }),
        CPU_DETAIL => {
            let open = app(|a| a.tools_page == SENSOR_TAB && a.cpu_detail);
            if !open && app(|a| a.tools_page != SENSOR_TAB) {
                tool_action(hwnd, SENSOR_TAB);
            }
            app(|a| {
                a.cpu_detail = !open;
                a.hardware_detail = false;
                a.layout_channels();
                a.cpu_scroll.jump(0.);
            });
        }
        CLEAN_APPS => {
            program_action(hwnd, 30);
            program_action(hwnd, 46);
        }
        TRAY_HIDE => tray::hide(hwnd),
        DOCK_MEMORY => {
            tool_action(hwnd, DOCK);
            tool_action(hwnd, MEMORY_TAB);
        }
        THRESHOLD | TIMER | PERCENT_DOWN | PERCENT_UP | MINUTES_DOWN | MINUTES_UP => app(|a| {
            let o = &mut a.cleaner.options;
            match id {
                THRESHOLD => o.threshold_on = !o.threshold_on,
                TIMER => o.timer_on = !o.timer_on,
                PERCENT_DOWN => o.percent = o.percent.saturating_sub(5).max(50),
                PERCENT_UP => o.percent = (o.percent + 5).min(95),
                MINUTES_DOWN => o.minutes = o.minutes.saturating_sub(5).max(5),
                MINUTES_UP => o.minutes = (o.minutes + 5).min(180),
                _ => unreachable!(),
            }
            a.cleaner.armed_again();
        }),
        SENSOR_SOURCE => {
            if app(|a| a.sensor_source.is_some()) {
                app(|a| a.sensor_source = None);
            } else {
                match sensors::Source::new() {
                    Ok(mut source) => {
                        source.poll();
                        app(|a| a.sensor_source = Some(source));
                    }
                    Err(e) => notify(hwnd, &format!("无法启动传感器线程。{e}"), true),
                }
            }
        }
        DOCK => {
            let ((x, y), docked) = app(|a| {
                a.docked = !a.docked;
                a.mini = false;
                a.hover = NONE;
                a.panel = None;
                a.device = false;
                a.tools_page = SENSOR_TAB;
                a.cpu_detail = false;
                a.cleaner.observe_pages(false);
                if !a.docked {
                    a.scale = a.dpi * a.zoom;
                }
                (a.position, a.docked)
            });
            KillTimer(hwnd, 3);
            if docked {
                position_dock(hwnd, true);
            } else {
                resize_main(hwnd, x, y, true);
            }
        }
        DOCK_SIDE => app(|a| a.dock_config.right = !a.dock_config.right),
        DOCK_SCREEN => {
            let count = monitors().len().max(1);
            app(|a| {
                a.screens = count;
                a.dock_config.display = (a.dock_config.display + 1) % (count + 1);
            });
        }
        DOCK_TOP => app(|a| a.dock_config.top = !a.dock_config.top),
        GROUP..=129 => app(|a| {
            let new = a.dock_config.groups ^ (1 << (id - GROUP));
            if new > 0 {
                a.dock_config.groups = new;
            }
        }),
        _ => (),
    }
    if (WORK..=CLEAN_RESET).contains(&id) || id == CHANNEL_SOURCE {
        app(|a| a.persist());
    }
    update_tool_timer(hwnd);
}

// Poll only while a request is in flight. No network work runs on the UI thread.
unsafe fn check_updates(hwnd: HWND) {
    if app(|a| a.updates.downloading() || a.updates.ready.is_some()) {
        return;
    }
    app(|a| a.updates.start());
    SetTimer(hwnd, 12, 180, None);
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn program_action(hwnd: HWND, id: usize) {
    match id {
        30..=32 => {
            app(|a| {
                a.tools_page = 0;
                a.cpu_detail = false;
                a.cleaner.observe_pages(false);
                a.device = id == 32;
                if id == 30 {
                    a.panel = Some(processes::Panel::open(hwnd, a.selected.min(2)))
                } else {
                    a.panel = None
                }
            });
            if id == 30 {
                SetTimer(hwnd, 3, 2000, None);
            } else {
                KillTimer(hwnd, 3);
            }
            update_tool_timer(hwnd);
        }
        33 => app(|a| a.dialog = Some(Dialog::About)),
        34 => app(|a| a.refresh_hw(hwnd)),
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
        49 | 50 => app(|a| {
            let Some(row) = a.panel.as_ref().and_then(|p| p.selected()).cloned() else {
                return;
            };
            let name = row.name.to_lowercase();
            let found = a.cleaner.excluded.iter().position(|n| *n == name);
            if id == 49 {
                if let Some(i) = found {
                    a.cleaner.excluded.remove(i);
                } else if a.cleaner.excluded.len() < 256 && !name.contains(['\n', '\r']) {
                    a.cleaner.excluded.push(name);
                } else {
                    a.dialog = Some(Dialog::Notice("保护名单已满或程序名无效。".into()));
                    return;
                }
                a.persist();
            } else if !a.cleaner.busy() && found.is_none() {
                a.dialog = Some(Dialog::Trim(row));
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
        71 => {
            let back = app(|a| {
                a.dialog = None;
                std::mem::take(&mut a.return_to_chart)
            });
            if back {
                program_action(hwnd, 31);
            }
        }
        72 => {
            let d = app(|a| a.dialog.take());
            match d {
                Some(Dialog::Trim(row)) => {
                    tool_action(hwnd, MEMORY_TAB);
                    app(|a| a.cleaner.single(row.pid, row.born));
                    update_tool_timer(hwnd);
                }
                Some(Dialog::MemoryClean(bits)) => {
                    if !app(|a| a.cleaner.options.targets == bits) {
                        return;
                    }
                    app(|a| a.cleaner.start(memory_tools::Trigger::Manual));
                    update_tool_timer(hwnd);
                }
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
            if app(|a| a.updates.checking() || a.updates.downloading()) {
                return;
            }
            let ready = app(|a| a.updates.ready.as_ref().map(|r| r.path.clone()));
            if let Some(path) = ready {
                use std::os::windows::ffi::OsStrExt;
                if MessageBoxW(hwnd,w!("安装包已通过 GitHub SHA-256 校验。此校验不代表数字签名。\n\n继续将退出 StillMeter，未导出的采样记录会丢失。确定打开安装向导吗？"),w!("安装 StillMeter 更新"),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)!=IDYES{return;}
                let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
                let result = windows_sys::Win32::UI::Shell::ShellExecuteW(
                    hwnd,
                    w!("open"),
                    file.as_ptr(),
                    w!("/Update"),
                    null(),
                    SW_SHOWNORMAL,
                );
                if result as isize > 32 {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                } else {
                    notify(hwnd, "未启动安装程序，当前窗口和记录已保留。", true);
                }
            } else if app(|a| a.updates.available.is_some()) {
                app(|a| a.updates.download());
                SetTimer(hwnd, 13, 150, None);
            } else {
                check_updates(hwnd);
            }
        }
        78 => {
            let code = windows_sys::Win32::UI::Shell::ShellExecuteW(
                hwnd,
                w!("open"),
                wide(updates::HOME).as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            if code as usize <= 32 {
                notify(hwnd, "无法启动浏览器，请手动打开 GitHub 项目主页。", true);
            }
        }
        79 => {
            let enabled = app(|a| {
                a.updates.automatic = !a.updates.automatic;
                a.persist();
                a.updates.automatic
            });
            if enabled {
                check_updates(hwnd);
            } else {
                KillTimer(hwnd, 11);
            }
        }
        74 => app(|a| {
            a.dialog = None;
            a.welcome = Some(identity::Portrait::new());
        }),
        _ => {}
    }
}

unsafe fn toggle_frames(hwnd: HWND, a: &mut App) {
    if a.frames.active() {
        a.frames.stop();
    } else if let Some(row) = a.panel.as_ref().and_then(|p| p.selected()) {
        if SetTimer(hwnd, 21, 500, None) == 0 {
            a.frames = Default::default();
            a.frames.name = row.name.clone();
            a.frames.identity = (row.pid, row.born);
            a.frames.status = "无法启动测量计时器，仍可回看整机负载。";
        } else {
            a.frames.start(row);
            if !a.frames.active() {
                KillTimer(hwnd, 21);
            }
        }
    }
}
unsafe fn action(hwnd: HWND, id: usize) {
    if matches!(
        id,
        SIZE | DOCK | 30
            ..=32 | SENSOR_TAB | MEMORY_TAB | CPU_DETAIL | GPU | TRAY_HIDE | EXPAND | LIVE
    ) {
        app(|a| a.pin = None);
    }
    if app(|a| a.drawer())
        && (id == EXPAND || matches!(id,0..=4|30..=34|SENSOR_TAB|MEMORY_TAB|CPU_DETAIL|RATE))
    {
        let mut r = zeroed();
        GetWindowRect(hwnd, &mut r);
        app(|a| {
            a.extent = (a.extent.0.max(W as f32), a.extent.1.max(H as f32));
            a.hover = NONE;
        });
        if id <= 4 {
            program_action(hwnd, 31);
            app(|a| a.selected = id);
        }
        if id == EXPAND || id <= 4 {
            if app(|a| a.animate) && IsWindowVisible(hwnd) != 0 {
                window_fx::start(hwnd, window_fx::Kind::Reveal);
            } else {
                resize(hwnd, r.left, r.top);
            }
            SetTimer(hwnd, 7, 450, None);
            InvalidateRect(hwnd, null(), 0);
            return;
        }
        resize(hwnd, r.left, r.top);
    }
    let old_overlay = app(|a| a.overlay_bounds());
    let route = app(|a| {
        (a.animate
            && !a.mini
            && !a.docked
            && a.dialog.is_none()
            && a.settings.is_none()
            && a.welcome.is_none())
        .then(|| a.route())
    });
    match id {
        FRAME_VIEW | FRAME_CHANGE | FRAME_TOGGLE => {
            let picker = app(|a| {
                let selected = a.panel.as_ref().and_then(|p| p.selected());
                if id == FRAME_VIEW {
                    a.frames.sync_target(selected);
                }
                !a.frames.active()
                    && (id == FRAME_CHANGE
                        || (id == FRAME_TOGGLE && a.frames.requires_selection())
                        || (selected.is_none()
                            && (id == FRAME_TOGGLE || a.frames.status.is_empty())))
            });
            if picker {
                if app(|a| a.panel.is_none()) {
                    let back = app(|a| a.route().tab == 0);
                    program_action(hwnd, 30);
                    app(|a| a.return_to_chart = back);
                }
                app(|a| {
                    if let Some(p) = a.panel.as_mut() {
                        if p.closed {
                            p.closed = false;
                            p.selection = None;
                            p.layout();
                        }
                        if id != FRAME_VIEW || a.frames.requires_selection() || a.paused || p.error
                        {
                            p.request(hwnd);
                        }
                        p.query.clear();
                        p.searching = false;
                        a.dialog = Some(Dialog::FramePicker {
                            page: 0,
                            all: false,
                        });
                    }
                });
            } else if id == FRAME_VIEW {
                app(|a| a.dialog = Some(Dialog::Frames));
            } else if id == FRAME_TOGGLE {
                app(|a| toggle_frames(hwnd, a));
            }
        }
        PICK_WINDOWS..=PICK_REFRESH
        | PICK_FIRST..=PICK_LAST
        | PICK_PREV
        | PICK_NEXT
        | PICK_SEARCH
        | PICK_CLEAR => app(|a| {
            let Some(Dialog::FramePicker { page, all }) = &mut a.dialog else {
                return;
            };
            let Some(p) = a.panel.as_mut() else { return };
            p.searching = matches!(id, PICK_SEARCH | PICK_CLEAR);
            match id {
                PICK_SEARCH => {}
                PICK_CLEAR => {
                    p.query.clear();
                    *page = 0;
                }
                PICK_WINDOWS | PICK_ALL => {
                    *all = id == PICK_ALL;
                    *page = 0;
                }
                PICK_REFRESH => {
                    *page = 0;
                    p.request(hwnd);
                }
                PICK_PREV => *page = page.saturating_sub(1),
                PICK_NEXT => {
                    if !p.refreshing() && (*page + 1) * PICK_SIZE < p.targets(*all).count() {
                        *page += 1;
                    }
                }
                _ if !p.refreshing() => {
                    let key = p
                        .targets(*all)
                        .nth(*page * PICK_SIZE + id - PICK_FIRST)
                        .map(|r| (r.pid, r.born));
                    if let Some(k) = key {
                        p.selection = Some(k);
                        if *all && p.apps {
                            p.apps = false;
                            p.layout();
                        }
                        a.dialog = Some(Dialog::Frames);
                        toggle_frames(hwnd, a);
                    }
                }
                _ => {}
            }
        }),
        FRAME_PEAK => {
            program_action(hwnd, 31);
            app(|a| {
                a.return_to_chart = false;
                a.dialog = None;
                a.pin = None;
                a.selected = 0;
                a.peak();
            });
        }
        AT_TIME => app(|a| {
            if a.review_sample().is_some() {
                a.dialog = Some(Dialog::Breakdown(if a.selected <= 2 {
                    a.selected
                } else {
                    0
                }));
            }
        }),
        160..=162 => app(|a| {
            if let Some(Dialog::Breakdown(ref mut i)) = a.dialog {
                *i = id - 160;
            }
        }),
        EXTENSIONS => app(|a| a.dialog = Some(Dialog::Extensions)),
        READ_SOURCES => app(|a| a.dialog = Some(Dialog::Sources)),
        OPEN_SHOTS => {
            use std::os::windows::ffi::OsStrExt;
            if let Ok(dir) = capture::directory() {
                let path: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
                if windows_sys::Win32::UI::Shell::ShellExecuteW(
                    hwnd,
                    w!("open"),
                    path.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as isize
                    <= 32
                {
                    notify(
                        hwnd,
                        "无法打开截图目录。截图保存在 %LOCALAPPDATA%\\StillMeter\\Screenshots。",
                        true,
                    );
                }
            }
        }
        SCREENSHOT => {
            if let Err(e) = app(|a| {
                // Keep transient navigation prompts out of repeated screenshots.
                a.status_hint = None;
                capture::save(a)
            }) {
                notify(hwnd, &format!("截图保存失败。{e}"), true);
            } else if !app(|a| a.mini || a.docked || a.drawer()) {
                app(|a| a.status_hint = Some("打开截图目录 ›"));
                SetTimer(hwnd, 20, 6500, None);
            }
            InvalidateRect(hwnd, null(), 0);
            return;
        }
        ANIMATION_ON..=ANIMATION_SYSTEM => app(|a| {
            a.animation = match id {
                ANIMATION_ON => Some(true),
                ANIMATION_OFF => Some(false),
                _ => None,
            };
            a.sync_animation();
            a.persist();
        }),
        76 => app(|a| a.cycle_animation()),
        SENSOR_TAB | MEMORY_TAB | CLEAN..=CPU_VIEW => tool_action(hwnd, id),
        30..=34 | 40..=50 | 70..=74 | 78..=79 | 10000.. => program_action(hwnd, id),
        0..=4 => {
            program_action(hwnd, 31);
            app(|a| {
                a.selected = id;
            });
        }
        5..=7 => app(|a| {
            a.range = id - 5;
            a.validate_pin();
        }),
        PEAK => app(|a| a.peak()),
        LIVE => {}
        SIZE => {
            let mut r = zeroed();
            GetWindowRect(hwnd, &mut r);
            app(|a| {
                a.docked = false;
                a.mini = !a.mini;
                a.hover = NONE;
                a.panel = None;
                a.device = false;
                a.scale = if a.mini { a.dpi } else { a.dpi * a.zoom };
            });
            KillTimer(hwnd, 3);
            if app(|a| a.animate) && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                let kind = if app(|a| a.mini) {
                    window_fx::Kind::Compact
                } else {
                    window_fx::Kind::Expand
                };
                window_fx::start(hwnd, kind);
            } else {
                resize(hwnd, r.left, r.top);
            }
        }
        MIN => window_fx::start(hwnd, window_fx::Kind::Minimize),
        CLOSE | 75 => {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            return;
        }
        PAUSE => app(|a| {
            a.paused = !a.paused;
            a.reset_process_rates(hwnd);
            KillTimer(hwnd, 23);
            if a.paused {
                a.frames.stop();
                KillTimer(hwnd, 1);
            } else {
                a.monitor.reset();
                a.gap = true;
                a.monitor.request(hwnd, a.interval);
                SetTimer(hwnd, 1, a.interval, None);
            }
        }),
        RATE => app(|a| {
            a.settings = Some(Settings::new(a.custom, a.last_custom));
        }),
        CANCEL => app(|a| a.settings = None),
        APPLY => app(|a| {
            if a.apply_rate() && !a.paused {
                KillTimer(hwnd, 23);
                a.monitor.reset();
                a.gap = true;
                a.monitor.request(hwnd, a.interval);
                SetTimer(hwnd, 1, a.interval, None);
            }
        }),
        20..=24 | 27 | 28 => app(|a| {
            if let Some(ref mut d) = a.settings {
                d.click(id)
            }
        }),
        SAVE => export(hwnd, false),
        GPU => app(|a| {
            a.monitor.toggle_gpu();
            if !a.paused {
                a.monitor.request(hwnd, a.interval);
            }
        }),
        _ => return,
    }
    app(|a| {
        let new_overlay = a.overlay_bounds();
        if a.window_fx.is_some() || a.mini || a.docked || !a.animate {
            a.motion = Default::default();
            a.feedback = Default::default();
        } else if old_overlay.is_some() != new_overlay.is_some() {
            a.motion.overlay(
                new_overlay.is_some(),
                new_overlay.or(old_overlay).unwrap(),
                Instant::now(),
            );
            a.feedback = Default::default();
        } else if new_overlay.is_some() {
            a.motion = Default::default();
        } else if let Some(previous) = route {
            let next = a.route();
            if next != previous {
                a.motion.begin(previous, next, Instant::now());
            }
        }
    });
    if matches!(id, 0..=7) {
        // Coalesce rapid changes. WM_DESTROY always flushes the final selection.
        SetTimer(hwnd, 7, 400, None);
    } else if matches!(id, 9 | 14 | 25 | 70) {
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
                motion::pace(hwnd);
            }
        }
    });
    InvalidateRect(hwnd, null(), 0);
}
unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(
        msg,
        WM_LBUTTONDOWN | WM_MOUSEWHEEL | WM_CLOSE | WM_DPICHANGED
    ) || (msg == WM_KEYDOWN && wp == VK_ESCAPE as usize && lp & (1 << 30) == 0)
    {
        if let Some(f) = app(|a| a.window_fx) {
            if f.kind == window_fx::Kind::Close {
                return 0;
            }
            // A pointer message uses the old, moving client coordinates. Replaying it
            // on a differently sized window can accidentally hit another button.
            if matches!(msg, WM_LBUTTONDOWN | WM_MOUSEWHEEL) && f.kind != window_fx::Kind::Open {
                return 0;
            }
            if matches!(msg, WM_LBUTTONDOWN | WM_MOUSEWHEEL) && f.kind == window_fx::Kind::Open {
                let mut pt = POINT {
                    x: lp as i16 as i32,
                    y: (lp >> 16) as i16 as i32,
                };
                if msg == WM_LBUTTONDOWN {
                    ClientToScreen(hwnd, &mut pt);
                }
                window_fx::advance(hwnd, true);
                if msg == WM_LBUTTONDOWN {
                    ScreenToClient(hwnd, &mut pt);
                    let pos = ((pt.y as u16 as isize) << 16) | pt.x as u16 as isize;
                    return SendMessageW(hwnd, msg, wp, pos);
                }
            } else {
                window_fx::advance(hwnd, true);
            }
        }
    }
    match msg {
        id if id >= 0xc000 && id == tray::taskbar_created() => {
            tray::refresh(hwnd);
            return 0;
        }
        workers::HARDWARE => {
            app(|a| {
                if let Some(data) = workers::Job::take(&mut a.inventory_job) {
                    a.apply_inventory(data);
                }
            });
            InvalidateRect(hwnd, null(), 0);
        }
        workers::PROCESSES => {
            app(|a| {
                if let Some(panel) = a.panel.as_mut() {
                    panel.receive(
                        !matches!(a.dialog, Some(Dialog::FramePicker { .. }))
                            && (a.paused || a.dialog.is_some())
                            && !panel.needs_initial(),
                    );
                }
            });
            InvalidateRect(hwnd, null(), 0);
        }
        workers::SAMPLE => {
            SendMessageW(hwnd, WM_TIMER, 19, 0);
        }
        instance::ACTIVATE => {
            tray::restore(hwnd);
            if app(|a| a.window_fx.is_none()) {
                refit(hwnd);
            }
            return 0;
        }
        WM_CLOSE => {
            window_fx::start(hwnd, window_fx::Kind::Close);
            return 0;
        }
        tray::CALLBACK => {
            tray::callback(hwnd, lp as u32);
            return 0;
        }
        m if m == WM_APP + 95 => {
            if app(|a| std::mem::take(&mut a.refit_on_restore)) {
                KillTimer(hwnd, 18);
                refit(hwnd);
            }
            if IsWindowVisible(hwnd) != 0
                && IsIconic(hwnd) == 0
                && app(|a| a.window_fx.is_none() && !a.tray.active)
            {
                window_fx::start(hwnd, window_fx::Kind::Open);
            }
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_SETTINGCHANGE => {
            if wp == SPI_SETWORKAREA as usize {
                SetTimer(hwnd, 18, 150, None);
            }
            let mut enabled = 1i32;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            );
            app(|a| {
                a.system_animation = enabled != 0;
                a.sync_animation();
            });
            InvalidateRect(hwnd, null(), 0);
        }
        motion::FRAME => {
            motion::ready();
            if app(|a| a.window_fx.is_some()) {
                window_fx::advance(hwnd, false);
                return 0;
            }
            if IsIconic(hwnd) == 0 && IsWindowVisible(hwnd) != 0 && !app(|a| a.tray.active) {
                if app(|a| a.list().is_some_and(|s| s.advance())) {
                    motion::pace(hwnd);
                }
                let rect = app(|a| motion::frame_region(a));
                InvalidateRect(hwnd, rect.as_ref().map_or(null(), |r| r as *const RECT), 0);
            }
            return 0;
        }
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rect = zeroed();
            GetClientRect(hwnd, &mut rect);
            let (w, h) = (rect.right, rect.bottom);
            if w > 0 && h > 0 {
                let active = app(|a| {
                    let now = Instant::now();
                    a.motion.present(now) | a.feedback.tick(now)
                });
                if active && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                    motion::pace(hwnd);
                }
                app(|a| motion::paint(dc, w, h, a));
                if motion::chart_active() && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                    // A one-second sample only advances the plot by about ten logical pixels.
                    SetTimer(hwnd, 8, 15, None);
                }
            }
            EndPaint(hwnd, &ps);
        }
        WM_POWERBROADCAST
            if wp == PBT_APMRESUMEAUTOMATIC as usize || wp == PBT_APMRESUMESUSPEND as usize =>
        {
            app(|a| {
                KillTimer(hwnd, 23);
                a.reset_process_rates(hwnd);
                a.monitor.devices_changed();
                a.monitor.reset();
                a.gap = true;
                if let Some(source) = a.sensor_source.as_mut() {
                    source.invalidate();
                }
            });
            if !app(|a| a.paused) {
                SendMessageW(hwnd, WM_TIMER, 1, 0);
            }
            return 1;
        }
        WM_TIMER => {
            if wp == 21 {
                let (running, display) = app(|a| {
                    a.frames.poll();
                    if matches!(a.dialog, Some(Dialog::Frames)) {
                        a.frames
                            .sync_target(a.panel.as_ref().and_then(|p| p.selected()));
                    }
                    (
                        a.frames.active(),
                        matches!(a.dialog, Some(Dialog::Frames)) || !a.frames.active(),
                    )
                });
                if !running {
                    KillTimer(hwnd, 21);
                }
                if display && IsIconic(hwnd) == 0 && IsWindowVisible(hwnd) != 0 {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            if wp == 20 {
                KillTimer(hwnd, 20);
                app(|a| a.status_hint = None);
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if wp == 13 {
                if app(|a| a.updates.poll_download()) {
                    KillTimer(hwnd, 13);
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if wp==22{
                KillTimer(hwnd,22);
                let count=monitors().len();
                app(|a|{
                    a.sync_screens(count);
                    if a.monitor.enabled(){
                        a.monitor.devices_changed();
                        if !a.paused {a.monitor.request(hwnd,a.interval);}
                    }
                    if a.device {a.refresh_hw(hwnd);}
                });
                InvalidateRect(hwnd,null(),0);
                return 0;
            }
            if wp == 18 {
                KillTimer(hwnd, 18);
                if app(|a| a.sizing.take().is_some()) {
                    ReleaseCapture();
                }
                refit(hwnd);
                return 0;
            }
            if wp == 11 {
                KillTimer(hwnd, 11);
                if app(|a| a.updates.automatic) {
                    check_updates(hwnd);
                }
                return 0;
            }
            if wp == 12 {
                if app(|a| a.updates.finished()) {
                    KillTimer(hwnd, 12);
                    if app(|a| a.updates.automatic) {
                        let hours = if app(|a| a.updates.failed) { 1 } else { 24 };
                        SetTimer(hwnd, 11, hours * 3_600_000, None);
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            if wp == 10 {
                window_fx::advance(hwnd, false);
                return 0;
            }
            if wp == 8 {
                KillTimer(hwnd, 8);
                if IsIconic(hwnd) == 0 && IsWindowVisible(hwnd) != 0 {
                    if let Some(rect) = app(|a| motion::frame_region(a)) {
                        InvalidateRect(hwnd, &rect, 0);
                    }
                }
                return 0;
            }
            if wp == 7 {
                KillTimer(hwnd, 7);
                app(|a| a.persist());
                return 0;
            }
            if wp == 6 {
                app(|a| {
                    let visible = a.tools_page == MEMORY_TAB
                        && !a.mini
                        && !a.docked
                        && !a.tray.active
                        && IsIconic(hwnd) == 0;
                    if !a.paused {
                        a.cleaner.observe_pages(visible && !a.cleaner.history_open);
                    }
                    if ((visible || a.tray.active) && !a.paused)
                        || a.cleaner.pending()
                        || a.cleaner.busy()
                        || (!a.paused && !a.ephemeral && a.cleaner.running_auto())
                    {
                        a.cleaner.refresh();
                    }
                    if !a.paused {
                        if let Some(w) = a.sensor_source.as_mut() {
                            w.poll();
                        }
                        if !a.ephemeral
                            && a.welcome.is_none()
                            && a.dialog.is_none()
                            && a.settings.is_none()
                        {
                            a.cleaner.automatic(Instant::now());
                        }
                    }
                });
                tray::refresh(hwnd);
                if IsIconic(hwnd) == 0 && IsWindowVisible(hwnd) != 0 {
                    InvalidateRect(hwnd, null(), 0);
                }
                update_tool_timer(hwnd);
                return 0;
            }
            if wp == 5 {
                if !app(|a| a.list().is_some_and(|s| s.advance())) {
                    KillTimer(hwnd, 5);
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if wp == 4 {
                KillTimer(hwnd, 4);
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
                return 0;
            }
            if wp == 3 {
                if IsIconic(hwnd) != 0 || app(|a| a.tray.active) {
                    return 0;
                }
                app(|a| {
                    if let Some(p) = a.panel.as_mut() {
                        if (!a.paused || p.needs_initial())
                            && !p.closed
                            && a.dialog.is_none()
                            && !p.scroll.dragging()
                        {
                            p.receive(false);
                            p.request(hwnd);
                        }
                    }
                });
            } else if wp == 1 || wp == 19 || wp == 23 {
                if wp == 23 {
                    KillTimer(hwnd, 23);
                    if app(|a| a.paused || a.interval <= 1500 || !a.data.back().unwrap().warming_up()) {
                        return 0;
                    }
                }
                let draw = app(|a| {
                    let mut sample = if a.monitor.background.is_some() {
                        // The timer also drains completed work when a posted notification
                        // was lost. A busy worker never queues another request.
                        let Some(frame) = a.monitor.receive() else {
                            if !a.paused {
                                a.monitor.request(hwnd, a.interval);
                            }
                            return false;
                        };
                        if a.paused {
                            return false;
                        }
                        frame
                    } else {
                        if a.paused || wp == 19 {
                            return false;
                        }
                        a.monitor.sample_at(a.interval)
                    };
                    if let [one] = a.ram.configured_mt.as_slice() {
                        sample.ram_configured_mt = f64::from(*one);
                    }
                    if let Some(source) = &a.sensor_source {
                        sample.advanced = source.snapshot();
                    }
                    sample.gap |= a.gap
                        || sample
                            .tick
                            .duration_since(a.data.back().unwrap().tick)
                            .as_millis()
                            > a.interval as u128 * 3 + 1000;
                    a.gap = false;
                    // One follow-up after a fresh baseline. Keep the selected periodic
                    // timer unchanged, including 30/60 s profiles.
                    if sample.warming_up() && a.interval > 1500 {
                        SetTimer(hwnd, 23, 1000, None);
                    }
                    push(&mut a.data, sample);
                    a.validate_pin();
                    if a.cpu_detail {
                        a.layout_channels();
                    }
                    if a.interval < 500 && a.refresh.elapsed().as_millis() < 475 {
                        return false;
                    }
                    if !a.tray.active && !a.minimized {
                        motion::next_sample(a);
                    }
                    a.refresh = Instant::now();
                    true
                });
                if draw {
                    tray::refresh(hwnd);
                }
                if !draw {
                    return 0;
                }
            } else if wp == 2 {
                KillTimer(hwnd, 2);
                SendMessageW(hwnd, motion::FRAME, 0, 0);
                return 0;
            }
            if IsIconic(hwnd) == 0 && !app(|a| a.tray.active) {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_DPICHANGED => {
            if lp == 0 || (wp & 65535) == 0 {
                return 0;
            }
            if app(|a| a.sizing.take().is_some()) {
                ReleaseCapture();
            }
            let r = *(lp as *const RECT);
            if app(|a| a.docked) {
                place_dock(hwnd);
                return 0;
            }
            app(|a| {
                a.dpi = (wp & 65535) as f32 / 96.;
                a.scale = a.dpi * if a.mini { 1. } else { a.zoom };
            });
            resize_on(
                hwnd,
                r.left,
                r.top,
                false,
                MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST),
            );
        }
        WM_SIZE if wp == SIZE_MINIMIZED as usize => {
            app(|a| a.minimized = true);
        }
        WM_SIZE
            if wp == SIZE_RESTORED as usize
                && app(|a| a.sizing.is_none() && a.window_fx.is_none()) =>
        {
            if app(|a| std::mem::take(&mut a.minimized)) {
                // Animate after Windows finishes restoring the native placement.
                PostMessageW(hwnd, WM_APP + 95, 0, 0);
            } else if app(|a| std::mem::take(&mut a.refit_on_restore)) {
                SetTimer(hwnd, 18, 100, None);
            }
        }
        WM_DISPLAYCHANGE => {
            SetTimer(hwnd, 18, 150, None);
            SetTimer(hwnd, 22, 350, None);
        }
        // External GPUs can be attached without changing desktop resolution.
        WM_DEVICECHANGE if wp==0x0007 /* DBT_DEVNODES_CHANGED */=>{
            SetTimer(hwnd,22,350,None);
            return 1;
        }
        WM_EXITSIZEMOVE if app(|a| !a.docked) => {
            refit(hwnd);
            app(|a| a.persist());
        }
        WM_GETMINMAXINFO => {
            if app(|a| a.window_fx.is_some()) {
                return 0;
            }
            let mm = &mut *(lp as *mut MINMAXINFO);
            let (w, h) = app(|a| {
                if a.mini || a.docked {
                    a.size()
                } else {
                    (
                        (DRAWER_W as f32 * a.scale).round() as i32,
                        (DRAWER_H as f32 * a.scale).round() as i32,
                    )
                }
            });
            mm.ptMinTrackSize = POINT { x: w, y: h };
        }
        WM_MOVE => {
            if IsIconic(hwnd) == 0 {
                let mut r = zeroed();
                GetWindowRect(hwnd, &mut r);
                if r.left > -30000 {
                    app(|a| {
                        if !a.docked && a.window_fx.is_none() {
                            a.position = (r.left, r.top);
                        }
                    });
                }
            }
        }
        WM_EXITSIZEMOVE => app(|a| a.persist()),
        WM_MOUSEWHEEL => {
            let mut pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            if ScreenToClient(hwnd, &mut pt) != 0 && app(|a| a.overlay_blocks(pt.x, pt.y)) {
                return 0;
            }
            let delta = (wp >> 16) as i16 as f32;
            if app(|a| matches!(a.dialog, Some(Dialog::FramePicker { .. }))) {
                if delta != 0. {
                    action(hwnd, if delta > 0. { PICK_PREV } else { PICK_NEXT });
                }
                return 0;
            }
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
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => {
            let active = app(|a| {
                let scrub = std::mem::take(&mut a.scrubbing);
                let resizing = a.sizing.take().is_some();
                if resizing {
                    a.persist();
                }
                if let Some(s) = a.list() {
                    let drag = s.dragging();
                    s.end();
                    drag || resizing || scrub
                } else {
                    resizing || scrub
                }
            });
            if active && msg != WM_CAPTURECHANGED && GetCapture() == hwnd {
                ReleaseCapture();
            }
            if active {
                InvalidateRect(hwnd, null(), 0);
            }
            if msg == WM_CANCELMODE {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
        }
        WM_LBUTTONDOWN => {
            if app(|a| a.overlay_blocks(lp as i16 as i32, (lp >> 16) as i16 as i32)) {
                return 0;
            }
            let edge =
                app(|a| window_fx::resize_edge(a, lp as i16 as i32, (lp >> 16) as i16 as i32));
            if let Some(edge) = edge {
                window_fx::Drag::begin(hwnd, edge, lp);
                return 0;
            }
            let (id, drag) = app(|a| {
                (
                    a.target(lp),
                    !a.docked
                        && a.overlay_bounds().is_none()
                        && (a.mini || ((lp >> 16) as i16 as f32) < 56. * a.axes().1),
                )
            });
            if id == BAR {
                app(|a| {
                    let y = (lp >> 16) as i16 as f32 / a.axes().1;
                    if let Some(s) = a.list() {
                        s.begin(y);
                    }
                });
                SetCapture(hwnd);
                InvalidateRect(hwnd, null(), 0);
            } else if id == NONE && drag {
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            } else if id == PLOT {
                app(|a| {
                    a.mouse = lp as i16 as f32 / a.axes().0;
                    a.scrubbing = true;
                    a.inspect(a.mouse);
                });
                SetCapture(hwnd);
                InvalidateRect(hwnd, null(), 0);
            } else if id != NONE {
                app(|a| {
                    if a.animate {
                        a.feedback.press(id, Instant::now());
                    }
                });
                action(hwnd, id);
            }
        }
        WM_MOUSEMOVE => {
            // Resize and scrollbar capture can also receive passive pointer moves.
            // Use the button state from this message, not a later global cursor poll.
            const MK_LBUTTON: WPARAM = 0x0001;
            let dragging = wp & MK_LBUTTON != 0 && GetCapture() == hwnd;
            if dragging && app(|a| a.scrubbing) {
                if app(|a| {
                    a.mouse = lp as i16 as f32 / a.axes().0;
                    let old = a.pin.map(|p| p.at);
                    a.inspect(a.mouse.clamp(review::LEFT, review::LEFT + review::WIDTH))
                        && a.pin.map(|p| p.at) != old
                }) {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            if let Some(drag) = app(|a| a.sizing) {
                if dragging {
                    drag.update(hwnd, lp);
                }
                return 0;
            }
            if app(|a| a.window_fx.is_some()) {
                return 0;
            }
            if app(|a| {
                let y = (lp >> 16) as i16 as f32 / a.axes().1;
                if let Some(s) = a.list() {
                    if s.dragging() {
                        if dragging {
                            s.drag_to(y);
                        }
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
                a.mouse = lp as i16 as f32 / a.axes().0;
                if id != a.hover && a.animate {
                    a.feedback.enter(id, Instant::now());
                }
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
            app(|a| {
                a.hover = NONE;
                if a.animate {
                    a.feedback.enter(NONE, Instant::now());
                }
            });
            InvalidateRect(hwnd, null(), 0);
        }
        WM_SETCURSOR if lp & 0xffff == HTCLIENT as isize => {
            if let Some(edge) = window_fx::pointer_edge(hwnd) {
                SetCursor(LoadCursorW(null_mut(), edge.cursor()));
                return 1;
            }
            let cursor = match app(|a| a.hover) {
                GRIP => IDC_SIZENWSE,
                PLOT => IDC_CROSS,
                PICK_SEARCH => IDC_IBEAM,
                NONE => IDC_ARROW,
                _ => IDC_HAND,
            };
            SetCursor(LoadCursorW(null_mut(), cursor));
            return 1;
        }
        WM_CHAR => {
            let changed = app(|a| {
                if let (Some(Dialog::FramePicker { page, .. }), Some(p), Some(ch)) =
                    (&mut a.dialog, &mut a.panel, char::from_u32(wp as u32))
                {
                    if p.type_filter(ch) {
                        *page = 0;
                        return true;
                    }
                }
                false
            });
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        WM_KEYDOWN => {
            let key = wp as u16;
            if lp & (1 << 30) != 0 && matches!(key, VK_ESCAPE | VK_RETURN) {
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
                if matches!(key, VK_RETURN | VK_ESCAPE) {
                    action(hwnd, 70)
                }
                return 0;
            }
            if let Some(id) = app(|a| a.settings.as_mut().map(|d| d.key(key))) {
                if id != NONE {
                    action(hwnd, id);
                }
                return 0;
            }
            if key == VK_ESCAPE {
                let id = app(|a| {
                    if a.docked {
                        DOCK
                    } else if a.mini {
                        SIZE
                    } else if a.drawer() {
                        EXPAND
                    } else if a.pin.is_some() {
                        LIVE
                    } else if a.cpu_detail {
                        CPU_DETAIL
                    } else if a.panel.is_some() || a.device || a.tools_page != 0 {
                        31
                    } else {
                        NONE
                    }
                });
                if id != NONE {
                    action(hwnd, id);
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
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_DESTROY => {
            tray::remove(hwnd);
            app(|a| {
                a.frames.shutdown();
                a.persist();
                a.welcome = None;
                a.portrait = None;
            });
            motion::dispose();
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
use windows_sys::Win32::UI::Input::Ime::ImmDisableIME;
fn main() {
    if std::env::args_os()
        .skip(1)
        .any(|a| a.to_string_lossy().starts_with("--system-memory-cleanup"))
    {
        std::process::exit(87);
    }
    unsafe {
        let ephemeral = std::env::args_os()
            .skip(1)
            .any(|s| s == "--temporary" || s.to_string_lossy().starts_with("--duration="));
        let guard = if ephemeral {
            None
        } else {
            match instance::Guard::acquire() {
                Ok(g) => Some(g),
                Err(()) => return,
            }
        };
        ImmDisableIME(0);
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(w!(
            "SILENTGOD0726.StillMeter.3"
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
        wc.lpszClassName = w!("StillMeterV3");
        wc.lpfnWndProc = Some(window);
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(instance, 1 as _);
        RegisterClassW(&wc);
        app(|a| {
            a.ephemeral = ephemeral;
            a.monitor.background = workers::Sampler::new();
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
        app(|a| a.data.back_mut().unwrap().period_ms = a.interval);
        let mut work: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        // Fit a saved window on its original display, not on the primary monitor.
        let (saved_x, saved_y) = app(|a| a.position);
        if saved_x != i32::MIN {
            let mon = MonitorFromPoint(
                POINT {
                    x: saved_x,
                    y: saved_y,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut info) != 0 {
                work = info.rcWork;
            }
            let (mut dx, mut dy) = (96, 96);
            if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) >= 0 && dx > 0 {
                app(|a| a.dpi = dx as f32 / 96.);
            }
        }
        let (w, h) = app(|a| {
            a.fit_work(work.right - work.left, work.bottom - work.top);
            a.size()
        });
        let (x, y) = app(|a| {
            if a.position.0 == i32::MIN {
                (
                    (work.right + work.left - w) / 2,
                    (work.bottom + work.top - h) / 2,
                )
            } else {
                (
                    saved_x.min(work.right - w).max(work.left),
                    saved_y.min(work.bottom - h).max(work.top),
                )
            }
        });
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            wc.lpszClassName,
            wide(concat!(
                "StillMeter ",
                env!("CARGO_PKG_VERSION"),
                " · 性能监视器"
            ))
            .as_ptr(),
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
            app(|a| {
                a.welcome = None;
                a.portrait = None;
            });
            GdiplusShutdown(token);
            return;
        }
        let _ = tray::taskbar_created();
        if let Some(g) = &guard {
            g.register(hwnd);
        }
        app(|a| a.dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.);
        resize(hwnd, x, y);
        let round = 2i32;
        DwmSetWindowAttribute(hwnd, 33, (&round as *const i32).cast(), 4);
        app(|a| {
            a.refresh_hw(hwnd);
            if a.monitor.background.is_some() {
                a.gap = true;
                a.monitor.request(hwnd, a.interval);
            } else if a.interval > 1500 {
                SetTimer(hwnd, 23, 1000, None);
            }
        });
        SetTimer(hwnd, 1, app(|a| a.interval), None);
        update_tool_timer(hwnd);
        if let Some(seconds) = duration {
            SetTimer(hwnd, 4, seconds * 1000, None);
        }
        window_fx::start(hwnd, window_fx::Kind::Open);
        if app(|a| a.updates.automatic) {
            SetTimer(hwnd, 11, 6000, None);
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

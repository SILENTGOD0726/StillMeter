#![windows_subsystem = "windows"]
mod canvas;
mod capture;
mod cpu_channels;
mod dialogs;
mod hardware;
mod http;
mod identity;
mod memory_tools;
mod preferences;
mod ram_specs;
mod scroll;
mod sensors;
mod updates;
mod window_fx;
mod windows_cpu;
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
    hardware: Vec<(String, String)>,
    hwscroll: scroll::Scroll,
    device: bool,
    welcome: Option<identity::Portrait>,
    dialog: Option<Dialog>,
    position: (i32, i32),
    zoom: f32,
    extent: (f32, f32),
    dpi: f32,
    sizing: Option<window_fx::Drag>,
    window_fx: Option<window_fx::Tween>,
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
    motion: motion::Motion,
    portrait: Option<identity::Portrait>,
    animate: bool,
    animation: Option<bool>,
    animation_hint: bool,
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
            let mut monitor = Monitor::new();
            let mut data = History::new();
            push(&mut data, monitor.sample());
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
                hardware: vec![],
                hwscroll: Default::default(),
                device: false,
                welcome: None,
                dialog: None,
                position: (i32::MIN, 0),
                zoom: 1.,
                extent: (W as f32, H as f32),
                dpi: GetDpiForSystem() as f32 / 96.,
                sizing: None,
                window_fx: None,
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
                motion: Default::default(),
                portrait: None,
                animate: animate != 0,
                system_animation: animate != 0,
                animation: None,
                animation_hint: false,
                feedback: Default::default(),
            };
            a.refresh_hw();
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
    fn target(&self, l: LPARAM) -> usize {
        let x = (l as i16 as f32 / self.scale) as i32;
        let y = ((l >> 16) as i16 as f32 / self.scale) as i32;
        if self.docked {
            return tools_view::dock_hit(x, y, self.dock_config.height());
        }
        if self.drawer() {
            return self.drawer_hit(x as f32, y as f32);
        }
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
            if self.tools_page == MEMORY_TAB {
                return tools_view::memory_hit(x, y, &self.cleaner);
            }
            if self.tools_page == SENSOR_TAB {
                if self.cpu_detail {
                    return if self.cpu_scroll.hit(x, y) {
                        BAR
                    } else if (601..=800).contains(&x)
                        && (101..=137).contains(&y)
                        && self.current_sample().channels.is_ok()
                    {
                        CPU_VIEW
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
            if self.selected == 0 && (628..=789).contains(&x) && (181..=259).contains(&y) {
                return CPU_DETAIL;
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
        self.ram = ram_specs::RamSpecs::read();
        self.hardware = hardware::identify();
        let slots = if self.ram.slots > 0 {
            format!(" · 已装 {} / {} 槽", self.ram.installed, self.ram.slots)
        } else {
            String::new()
        };
        self.hardware
            .push(("内存传输率".into(), format!("{}{slots}", self.ram.rate())));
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
            Some(if matches!(d, Dialog::About) {
                [256, 66, 488, 508]
            } else {
                [279, 208, 442, 232]
            })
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
        *self.data.back_mut().unwrap() = self.monitor.sample_at(self.interval);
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
unsafe fn resize(hwnd: HWND, x: i32, y: i32) {
    let ((w, h), mini, docked) = app(|a| (a.size(), a.mini, a.docked));
    if docked {
        place_dock(hwnd);
        return;
    }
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
    let all = monitors();
    let (cfg, default_dpi) = app(|a| (a.dock_config, a.dpi));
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
        a.scale = dpi.min(fit).max(0.3);
        a.screens = all.len().max(1);
        a.size()
    });
    let left = if cfg.right {
        r.right - w - 10
    } else {
        r.left + 10
    };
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
                a.screens = count;
                if a.dock_config.display > count {
                    a.dock_config.display = 0;
                }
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
                place_dock(hwnd);
            } else {
                resize(hwnd, x, y);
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
            update_tool_timer(hwnd);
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
        71 => app(|a| a.dialog = None),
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
        73 | 78 => {
            let url = if id == 78 {
                Some(updates::HOME.to_owned())
            } else {
                app(|a| a.updates.available.as_ref().map(|r| r.url.clone()))
            };
            let Some(url) = url else {
                check_updates(hwnd);
                return;
            };
            let code = windows_sys::Win32::UI::Shell::ShellExecuteW(
                hwnd,
                w!("open"),
                wide(&url).as_ptr(),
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

unsafe fn action(hwnd: HWND, id: usize) {
    if app(|a| a.drawer())
        && (id == EXPAND || matches!(id,0..=4|30..=34|SENSOR_TAB|MEMORY_TAB|CPU_DETAIL|RATE))
    {
        let mut r = zeroed();
        GetWindowRect(hwnd, &mut r);
        app(|a| {
            a.extent = (W as f32, H as f32);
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
        76 => app(|a| a.cycle_animation()),
        SENSOR_TAB | MEMORY_TAB | CLEAN..=CPU_VIEW => tool_action(hwnd, id),
        30..=34 | 40..=50 | 70..=74 | 78..=79 | 10000.. => program_action(hwnd, id),
        0..=4 => {
            program_action(hwnd, 31);
            app(|a| {
                a.selected = id;
            });
        }
        5..=7 => app(|a| a.range = id - 5),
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
        MIN => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        CLOSE | 75 => {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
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
        SAVE => export(hwnd, false),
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
    app(|a| {
        let new_overlay = a.overlay_bounds();
        if a.mini || a.docked || !a.animate {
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
        // Coalesce fast key repeats. WM_DESTROY always flushes the final selection.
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
        WM_LBUTTONDOWN | WM_KEYDOWN | WM_MOUSEWHEEL | WM_CLOSE | WM_DPICHANGED
    ) {
        if let Some(f) = app(|a| a.window_fx) {
            if f.kind == window_fx::Kind::Close {
                return 0;
            }
            window_fx::advance(hwnd, true);
        }
    }
    match msg {
        WM_CLOSE => {
            window_fx::start(hwnd, window_fx::Kind::Close);
            return 0;
        }
        tray::CALLBACK => {
            tray::callback(hwnd, lp as u32);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_SETTINGCHANGE => {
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
                    a.motion.tick(now) | a.feedback.tick(now)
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
            if wp == 9 {
                KillTimer(hwnd, 9);
                app(|a| a.animation_hint = false);
                InvalidateRect(hwnd, null(), 0);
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
                DestroyWindow(hwnd);
                return 0;
            }
            if wp == 3 {
                if IsIconic(hwnd) != 0 || app(|a| a.tray.active) {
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
                    let mut sample = a.monitor.sample_at(a.interval);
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
                    push(&mut a.data, sample);
                    if a.cpu_detail {
                        a.layout_channels();
                    }
                    if a.interval < 500 && a.refresh.elapsed().as_millis() < 475 {
                        return false;
                    }
                    motion::next_sample(a);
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
            let r = *(lp as *const RECT);
            if app(|a| a.docked) {
                place_dock(hwnd);
                return 0;
            }
            app(|a| {
                a.dpi = (wp & 65535) as f32 / 96.;
                a.scale = a.dpi * if a.mini { 1. } else { a.zoom };
            });
            resize(hwnd, r.left, r.top);
        }
        WM_DISPLAYCHANGE if app(|a| a.docked) => place_dock(hwnd),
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
            let edge = app(|a| {
                if a.mini || a.docked || a.overlay_bounds().is_some() {
                    return None;
                }
                let (w, h) = a.size();
                window_fx::Edge::hit(lp as i16 as i32, (lp >> 16) as i16 as i32, w, h, a.dpi)
            });
            if let Some(edge) = edge {
                window_fx::Drag::begin(hwnd, edge, lp);
                return 0;
            }
            let (id, drag) = app(|a| {
                (
                    a.target(lp),
                    !a.docked && (a.mini || ((lp >> 16) as i16 as f32) < 56. * a.scale),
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
            } else if id == NONE && drag {
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            } else if id != PLOT && id != NONE {
                app(|a| {
                    if a.animate && !a.mini && !a.docked {
                        a.feedback.press(id, Instant::now());
                    }
                });
                action(hwnd, id);
            }
        }
        WM_MOUSEMOVE => {
            if let Some(drag) = app(|a| a.sizing) {
                drag.update(hwnd, lp);
                return 0;
            }
            if app(|a| a.window_fx.is_some()) {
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
                if id != a.hover && a.animate && !a.mini && !a.docked {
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
                NONE => IDC_ARROW,
                _ => IDC_HAND,
            };
            SetCursor(LoadCursorW(null_mut(), cursor));
            return 1;
        }
        WM_KEYDOWN => {
            let key = wp as u16;
            if key == VK_ESCAPE && app(|a| a.drawer()) {
                action(hwnd, EXPAND);
                return 0;
            }
            if key == VK_F8 && lp & (1 << 30) == 0 {
                app(|a| {
                    a.cycle_animation();
                    a.animation_hint = true;
                });
                SetTimer(hwnd, 9, 1600, None);
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            if key == VK_F1 {
                if lp & (1 << 30) == 0 {
                    let msg = app(|a| a.current_sample().explain(a.paused));
                    MessageBoxW(
                        hwnd,
                        wide(&msg).as_ptr(),
                        w!("StillMeter · 数据来源与状态"),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                return 0;
            }
            if key == VK_F12 {
                if let Err(e) = app(|a| capture::save(a)) {
                    notify(hwnd, &format!("截图保存失败。{e}"), true);
                }
                return 0;
            }
            if app(|a| a.docked) {
                match wp as u16 {
                    VK_ESCAPE | 0x44 => action(hwnd, DOCK),
                    VK_SPACE => action(hwnd, PAUSE),
                    _ => (),
                }
                return 0;
            }
            if app(|a| a.dialog.is_some()) {
                if key == VK_ESCAPE {
                    action(hwnd, 71)
                } else if key == VK_RETURN
                    && app(|a| {
                        matches!(a.dialog, Some(Dialog::Notice(_) | Dialog::MemoryClean(..)))
                    })
                {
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
                0x44 if !app(|a| a.mini) => DOCK,
                0x54 if !app(|a| a.mini) => SENSOR_TAB,
                0x41 if app(|a| a.tools_page == SENSOR_TAB && !a.mini) => CHANNEL_SOURCE,
                0x43 if !app(|a| a.mini) => CPU_DETAIL,
                VK_ESCAPE if app(|a| a.cpu_detail && !a.mini) => CPU_DETAIL,
                0x4c if !app(|a| a.mini) => MEMORY_TAB,
                0x4b if !app(|a| a.mini) => TRAY_HIDE,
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
                VK_ESCAPE if app(|a| a.panel.is_some() || a.device || a.tools_page != 0) => 31,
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
            tray::remove(hwnd);
            app(|a| {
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
        app(|a| a.data.back_mut().unwrap().period_ms = a.interval);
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
        resize(hwnd, x, y);
        let round = 2i32;
        DwmSetWindowAttribute(hwnd, 33, (&round as *const i32).cast(), 4);
        SetTimer(hwnd, 1, app(|a| a.interval), None);
        update_tool_timer(hwnd);
        if let Some(seconds) = duration {
            SetTimer(hwnd, 4, seconds * 1000, None);
        }
        if duration.is_none() {
            window_fx::start(hwnd, window_fx::Kind::Open);
        }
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

//! Optional notification area view. Only active while the main window is hidden.
use super::*;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};

pub const CALLBACK: u32 = WM_APP + 17;

// A paused tray window has no periodic samples to repair its icon after Explorer restarts.
pub unsafe fn taskbar_created() -> u32 {
    static MESSAGE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MESSAGE.get_or_init(|| RegisterWindowMessageW(w!("TaskbarCreated")))
}
#[derive(Default)]
pub struct Tray {
    pub active: bool,
    percent: Option<u8>,
}

unsafe fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n
}

unsafe fn badge(value: u8) -> HICON {
    let dc = GetDC(null_mut());
    if dc.is_null() {
        return null_mut();
    }
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, 32, 32);
    ReleaseDC(null_mut(), dc);
    let mask = CreateBitmap(32, 32, 1, 1, [0u8; 128].as_ptr().cast());
    let mut icon = null_mut();
    if !mem.is_null() && !bmp.is_null() && !mask.is_null() {
        let old = SelectObject(mem, bmp);
        {
            let c = canvas::Canvas::new(mem, 1.);
            c.rect(
                0.,
                0.,
                32.,
                32.,
                0.,
                if value >= 90 {
                    0xa53e35
                } else if value >= 80 {
                    0x976116
                } else {
                    0x086956
                },
            );
            c.text(
                0.,
                16.,
                32.,
                if value == 100 { 16. } else { 23. },
                true,
                canvas::WHITE,
                &value.to_string(),
                1,
            );
        }
        SelectObject(mem, old);
        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: bmp,
        };
        icon = CreateIconIndirect(&info);
    }
    if !mask.is_null() {
        DeleteObject(mask);
    }
    if !bmp.is_null() {
        DeleteObject(bmp);
    }
    if !mem.is_null() {
        DeleteDC(mem);
    }
    icon
}

unsafe fn publish(hwnd: HWND, adding: bool) -> bool {
    let (memory, paused, previous, summary) = app(|a| {
        (
            a.data.back().and_then(|s| {
                let r = s.reading(1);
                let r = if a.paused { r } else { r.at(Instant::now()) };
                r.value.map(|pct| (pct, s.total - s.used))
            }),
            a.paused,
            a.tray.percent,
            a.cleaner.history.front().map(|r| r.summary()),
        )
    });
    let mut n = data(hwnd);
    n.uFlags = NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = CALLBACK;
    let pct = memory.map(|(pct, _)| pct.round() as u8);
    let text = memory
        .map(|(pct, available)| format!("内存 {pct:.1}%  ·  可用 {:.2} GiB", available / GIB))
        .unwrap_or_else(|| "内存读数不可用".into());
    let tip = format!(
        "StillMeter{}  ·  {}\n{}",
        if paused { "（暂停）" } else { "" },
        text,
        if app(|a| a.updates.available.is_some()) {
            "有新版本，单击恢复后查看「关于与更新」"
        } else {
            summary.as_deref().unwrap_or("单击恢复，右击查看清理选项")
        }
    );
    for (d, v) in n.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
        *d = v;
    }
    let mut owned = false;
    if adding || previous != pct {
        n.uFlags |= NIF_ICON;
        n.hIcon = pct.map(|p| badge(p)).unwrap_or(null_mut());
        owned = !n.hIcon.is_null();
        if !owned {
            n.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as _);
        }
    }
    let ok = Shell_NotifyIconW(if adding { NIM_ADD } else { NIM_MODIFY }, &n) != 0;
    if owned {
        DestroyIcon(n.hIcon);
    }
    if ok {
        app(|a| {
            a.tray.active = true;
            a.tray.percent = pct;
        });
    }
    ok
}

pub unsafe fn hide(hwnd: HWND) {
    if app(|a| a.tray.active) {
        return;
    }
    app(|a| {
        a.cleaner.refresh();
        a.cleaner.observe_pages(false);
    });
    if publish(hwnd, true) {
        if app(|a| a.animate) && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
            window_fx::start(hwnd, window_fx::Kind::Hide);
        } else {
            ShowWindow(hwnd, SW_HIDE);
        }
    } else {
        notify(hwnd, "Windows 通知区域不可用，窗口已保留。", true);
    }
}
pub unsafe fn remove(hwnd: HWND) {
    if app(|a| std::mem::take(&mut a.tray).active) {
        Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
    }
}
pub unsafe fn restore(hwnd: HWND) {
    if app(|a| a.window_fx.is_some_and(|f| f.kind == window_fx::Kind::Hide)) {
        window_fx::advance(hwnd, true);
    }
    let was_hidden = IsWindowVisible(hwnd) == 0;
    remove(hwnd);
    if was_hidden {
        refit(hwnd);
        window_fx::start(hwnd, window_fx::Kind::Open);
    }
    ShowWindow(hwnd, SW_RESTORE);
    SetForegroundWindow(hwnd);
    update_tool_timer(hwnd);
}
pub unsafe fn refresh(hwnd: HWND) {
    if app(|a| a.tray.active) && !publish(hwnd, false) && !publish(hwnd, true) {
        restore(hwnd);
    }
}
pub unsafe fn callback(hwnd: HWND, event: u32) {
    if !app(|a| a.tray.active) {
        return;
    }
    if event == WM_LBUTTONUP {
        restore(hwnd);
        return;
    }
    if event != WM_RBUTTONUP {
        return;
    }
    let popup = CreatePopupMenu();
    if popup.is_null() {
        return;
    }
    let mut point = zeroed();
    GetCursorPos(&mut point);
    let paused = app(|a| a.paused);
    for (id, name) in [
        (1, "显示主窗口"),
        (2, "清理内存…"),
        (
            3,
            if paused {
                "继续监控"
            } else {
                "暂停监控"
            },
        ),
        (4, "退出 StillMeter"),
    ] {
        AppendMenuW(popup, MF_STRING, id, wide(name).as_ptr());
    }
    SetForegroundWindow(hwnd);
    let chosen = TrackPopupMenu(
        popup,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        point.x,
        point.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(popup);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    match chosen {
        1 => restore(hwnd),
        2 => {
            restore(hwnd);
            action(hwnd, MEMORY_TAB);
            action(hwnd, CLEAN);
        }
        3 => action(hwnd, PAUSE),
        4 => action(hwnd, CLOSE),
        _ => (),
    }
}

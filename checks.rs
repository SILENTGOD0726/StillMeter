unsafe fn capture(a: &App, name: &str) {
    let (w, h) = a.size();
    let dc = GetDC(null_mut());
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, w, h);
    let old = SelectObject(mem, bmp);
    {
        let c = canvas::Canvas::new(mem, a.scale);
        a.draw(&c);
    }
    SelectObject(mem, old);
    let mut img = null_mut();
    assert_eq!(GdipCreateBitmapFromHBITMAP(bmp, null_mut(), &mut img), 0);
    let encoder = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    assert_eq!(
        GdipSaveImageToFile(
            img.cast(),
            wide(&format!("build/qa110/{name}.png")).as_ptr(),
            &encoder,
            null()
        ),
        0
    );
    GdipDisposeImage(img.cast());
    DeleteObject(bmp);
    DeleteDC(mem);
    ReleaseDC(null_mut(), dc);
}
use super::*;
use std::{thread::sleep, time::Duration};
use windows_sys::{core::GUID, Win32::Graphics::GdiPlus::*};

// An opt-in check using real samples, with no desktop pixels in the output.
#[test]
#[ignore]
fn live_view() {
    unsafe {
        std::fs::create_dir_all("build/qa110").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut a = App::new();

        a.scale = 1.;
        a.welcome = Some(identity::Portrait::new());
        capture(&a, "welcome");
        a.welcome = None;
        a.device = true;
        capture(&a, "hardware");
        a.device = false;
        a.settings = Some(Settings::new(true, 250));
        capture(&a, "dialog");
        a.settings = None;
        a.interval = 500;
        a.custom = true;
        for i in 0..124 {
            sleep(Duration::from_millis(500));
            push(&mut a.data, a.monitor.sample());
            if i >= 84 && i % 2 == 0 {
                capture(&a, &format!("trend{i:03}"));
            }
        }
        let f = File::create("build/qa110/live.csv").unwrap();
        csv(&a.data, BufWriter::new(f)).unwrap();
        a.scale = 1.5;
        capture(&a, "overview");
        a.scale = 1.;
        for (i, k) in ["cpu", "memory", "disk", "network", "gpu"]
            .iter()
            .enumerate()
        {
            a.selected = i;
            capture(&a, k);
        }
        a.selected = 0;
        a.settings = Some(Settings::new(true, 250));
        capture(&a, "sampling");
        a.settings = None;
        a.mini = true;
        capture(&a, "mini");
        a.mini = false;
        a.panel = Some(processes::Panel::new(1));
        sleep(Duration::from_secs(1));
        a.panel.as_mut().unwrap().refresh();
        capture(&a, "processes");
        a.panel.as_mut().unwrap().scroll.jump(140.5);
        capture(&a, "scrolled");
        a.panel.as_mut().unwrap().closed = true;
        a.panel.as_mut().unwrap().layout();
        capture(&a, "empty");
        a.panel = None;
        a.scale = 0.85;
        capture(&a, "minimum");
        a.dialog = Some(Dialog::About);
        capture(&a, "about");
        a.dialog = None;
        GdiplusShutdown(token);
    }
}

#[test]
#[ignore]
fn gpu_readout() {
    let mut m = Monitor::new();
    assert!(m.toggle_gpu());
    std::thread::sleep(Duration::from_millis(550));
    let s = m.sample();
    println!(
        "GPU {}%, temperature {} C, VRAM {} MiB",
        s.gpu,
        s.temp,
        s.vram / MIB
    );
    assert!((0.0..=100.).contains(&s.gpu));
    assert!(s.temp > 0. && s.vram > 0.);
    assert!(m.toggle_gpu());
    assert!(!m.enabled());
}

// Exercise the production window procedure on a private test HWND.
// No global input injection, focus changes or interaction with other windows.
#[test]
#[ignore]
fn native_scroll() {
    unsafe {
        std::fs::create_dir_all("build/qa110").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = instance;
        wc.lpszClassName = w!("StillMeterScrollTest");
        wc.lpfnWndProc = Some(window);
        assert_ne!(RegisterClassW(&wc), 0);
        app(|a| {
            a.ephemeral = true;
            a.scale = 1.;
            a.dpi = 1.;
        });
        let h = CreateWindowExW(
            0,
            wc.lpszClassName,
            w!("StillMeter test"),
            WS_POPUP,
            0,
            0,
            W,
            H,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        assert!(!h.is_null());
        let send = |msg, wp, lp| {
            SendMessageW(h, msg, wp, lp);
        };
        let settle = || {
            for _ in 0..40 {
                send(WM_TIMER, 5, 0);
            }
            app(|a| a.list().unwrap().pos)
        };
        let point = |x: isize, y: isize| x | (y << 16);
        send(WM_KEYDOWN, 0x50, 0);
        sleep(Duration::from_millis(1150));
        send(WM_TIMER, 3, 0);
        send(WM_TIMER, 1, 0);
        send(WM_LBUTTONDOWN, 1, point(335, 202));
        assert!(app(|a| a.panel.as_ref().unwrap().selection.is_some()));
        assert_eq!(settle(), 0.);
        app(|a| capture(a, "wheel-start"));
        send(WM_MOUSEWHEEL, (-120i16 as u16 as usize) << 16, 0);
        let first = settle();
        assert!(first > 0., "Check that Windows wheel scrolling is enabled");
        app(|a| capture(a, "wheel-down"));
        send(WM_MOUSEWHEEL, (-15i16 as u16 as usize) << 16, 0);
        let fine = settle();
        assert!((fine - first * 1.125).abs() < 0.1);
        send(WM_KEYDOWN, VK_NEXT as usize, 0);
        let page = settle();
        assert_eq!(page, fine + 352.);
        send(WM_KEYDOWN, VK_PRIOR as usize, 0);
        assert_eq!(settle(), fine);
        send(WM_KEYDOWN, VK_HOME as usize, 0);
        assert_eq!(settle(), 0.);
        send(WM_LBUTTONDOWN, 1, point(976, 189));
        send(WM_MOUSEMOVE, 1, point(976, 321));
        send(WM_LBUTTONUP, 0, point(976, 321));
        let drag = settle();
        assert!(drag > first && !app(|a| a.list().unwrap().dragging()));
        app(|a| capture(a, "thumb-drag"));
        send(WM_KEYDOWN, VK_UP as usize, 0);
        assert!((settle() - drag + 44.).abs() < 0.1);
        send(WM_KEYDOWN, VK_DOWN as usize, 0);
        assert!((settle() - drag).abs() < 0.1);
        println!("Wheel 0 -> {first}, fractional -> {fine}, PageDown -> {page}, drag -> {drag}");
        send(WM_KEYDOWN, 0x50, 0);
        send(WM_LBUTTONDOWN, 1, point(114, 542));
        send(WM_LBUTTONDOWN, 1, point(452, 346));
        app(|a| capture(a, "settings-click"));
        send(WM_LBUTTONDOWN, 1, point(604, 423));
        assert_eq!(app(|a| a.interval), 250);
        DestroyWindow(h);
        UnregisterClassW(wc.lpszClassName, instance);
        GdiplusShutdown(token);
    }
}

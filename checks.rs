unsafe fn capture(a: &App, name: &str) {
    capture_to(a, &format!("build/qa110/{name}.png"));
}

unsafe fn capture_to(a: &App, path: &str) {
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
        GdipSaveImageToFile(img.cast(), wide(path).as_ptr(), &encoder, null()),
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
            push(&mut a.data, a.monitor.sample_at(a.interval));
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
                sleep(Duration::from_millis(13));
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

// Exercise live Win32 counters and the same page handlers used by the installed app.
#[test]
#[ignore]
fn live_tools() {
    unsafe {
        std::fs::create_dir_all("build/qa122").unwrap();
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 1,
        };
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);

        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = instance;
        wc.lpszClassName = w!("StillMeterTestLiveTools");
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
            w!("StillMeter 3.0.1 test"),
            WS_POPUP,
            60,
            80,
            W,
            H,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        assert!(!h.is_null());
        let send = |message, wp, lp| {
            SendMessageW(h, message, wp, lp);
        };
        let click = |x: isize, y: isize| send(WM_LBUTTONDOWN, 1, x | (y << 16));
        let capture = |name: &str| app(|a| capture_to(a, &format!("build/qa122/{name}.png")));
        app(|a| {
            a.restore();
            assert!(a.welcome.is_none() && a.dialog.is_none());
            assert!(a.monitor.gpu_requested());
        });
        sleep(Duration::from_millis(1100));
        send(WM_TIMER, 1, 0);
        capture("direct-start");
        app(|a| a.welcome = Some(identity::Portrait::new()));
        capture("welcome-dev");
        send(WM_KEYDOWN, VK_RETURN as usize, 0);
        assert!(app(|a| a.welcome.is_none()));
        send(WM_KEYDOWN, 0x54, 0); // T
        assert_eq!(app(|a| a.tools_page), SENSOR_TAB);
        assert!(!app(|a| a.monitor.channels_enabled()));
        capture("default-sources");
        click(420, 195);
        app(|a| {
            assert!(a.cpu_detail && !a.hardware_detail);
            let s = a.current_sample();
            assert!(!a.monitor.channels_enabled() && s.cpu_mhz.is_nan());
            assert!(!s.native.rows.is_empty() && s.native.busiest().is_finite());
            println!(
                "PDH rows={} busiest={:.1}% mean performance={:.1}% zone={:?} GPU enabled={}",
                s.native.rows.len(),
                s.native.busiest(),
                s.native.mean_performance(),
                s.native.hottest_zone,
                a.monitor.enabled()
            );
        });
        capture("native-cpu");
        send(WM_KEYDOWN, VK_ESCAPE as usize, 0);
        click(655, 118);
        assert!(app(|a| a.monitor.channels_enabled()));
        if !app(|a| a.monitor.enabled()) {
            click(799, 262);
        }
        let gpu = app(|a| a.monitor.enabled());
        for _ in 0..10 {
            sleep(Duration::from_millis(580));
            send(WM_TIMER, 1, 0);
        }
        app(|a| {
            let s = a.data.back().unwrap();
            println!("CPU {:.0} MHz, RAM {:?}, GPU {:.0} MHz, GPU VRAM {:.0} MHz, GPU {:.1} C, GPU {:.2} W, Disk read {:.0} B/s, write {:.0} B/s, paging {:.1}%",
                s.cpu_mhz, a.ram, s.gpu_mhz, s.gpu_mem_mhz, s.temp, s.gpu_watts, s.read, s.write, s.pagefile_pct);
            assert!(s.ram_configured_mt > 0. && s.read.is_finite() && s.write.is_finite());
            println!(
                "Page in/out {:.0}/{:.0} pages/s, GPU fan target {:.1}%, VRAM {:.2}/{:.2} GiB",
                s.pages_in,
                s.pages_out,
                s.fan_pct,
                s.vram / GIB,
                s.vram_total / GIB
            );
            assert!(s.pages_in.is_finite() && s.pages_out.is_finite());
            if gpu {
                assert!(s.gpu_mhz > 0. && s.gpu_mem_mhz > 0.);
                assert!(s.temp.is_finite());
            }
            csv(&a.data, File::create("build/qa122/live.csv").unwrap()).unwrap();
        });
        capture("sensors");
        send(WM_KEYDOWN, 0x43, 0);
        assert!(app(|a| a.cpu_detail && !a.hardware_detail));
        if app(|a| a.current_sample().channels.is_ok()) {
            click(655, 118);
            assert!(app(|a| a.hardware_detail));
            capture("optional-clocks");
            click(655, 118);
            assert!(app(|a| !a.hardware_detail));
        }
        send(WM_KEYDOWN, VK_ESCAPE as usize, 0);
        send(WM_KEYDOWN, VK_SPACE as usize, 0);
        let len = app(|a| a.data.len());
        send(WM_TIMER, 1, 0);
        assert!(app(|a| a.paused && a.data.len() == len));
        send(WM_KEYDOWN, VK_SPACE as usize, 0);
        send(WM_TIMER, 1, 0);
        assert!(app(|a| !a.paused
            && a.data.back().unwrap().gap
            && a.data.back().unwrap().value(0).is_nan()));
        send(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC as usize, 0);
        assert!(app(
            |a| a.data.back().unwrap().gap && a.data.back().unwrap().value(3).is_nan()
        ));
        click(420, 195);
        assert!(app(|a| a.cpu_detail));
        capture("channels");
        send(WM_KEYDOWN, VK_ESCAPE as usize, 0);
        assert!(app(|a| !a.cpu_detail && a.tools_page == SENSOR_TAB));
        // Native dock transitions and metric visibility selections.
        click(309, 540);
        assert_eq!(app(|a| a.dock_config.groups), 30);
        click(309, 540);
        click(880, 120);
        assert!(app(|a| a.docked && a.dock_config.groups == 31));
        let mut window_bounds: RECT = zeroed();
        assert_ne!(GetWindowRect(h, &mut window_bounds), 0);
        assert_eq!(
            window_bounds.right - window_bounds.left,
            app(|a| a.size().0)
        );
        capture("dock");
        let (scale, bottom) = app(|a| (a.scale, a.dock_config.height()));
        click(
            (120. * scale) as isize,
            ((bottom - 45) as f32 * scale) as isize,
        );
        assert!(app(|a| !a.docked && a.tools_page == MEMORY_TAB));
        send(WM_KEYDOWN, 0x4c, 0); // L
        assert_eq!(app(|a| a.tools_page), MEMORY_TAB);
        click(604, 326);
        click(919, 326);
        click(604, 371);
        assert!(app(|a| {
            let o = a.cleaner.options;
            o.threshold_on && o.timer_on && o.percent == 85
        }));
        click(874, 116);
        assert!(app(|a| matches!(
            a.dialog,
            Some(Dialog::MemoryClean(memory_tools::WORKING))
        )));
        capture("confirm");
        send(WM_KEYDOWN, VK_ESCAPE as usize, 0);
        assert!(!app(|a| a.cleaner.busy()));
        click(604, 326);
        click(604, 371);
        // Exercise the real selection, exclusion, confirmation, asynchronous trim and follow-up.
        let mut fixture = std::process::Command::new("build/memory-fixture.exe")
            .arg("--retouch")
            .spawn()
            .unwrap();
        // Under memory pressure startup can take longer than the old 620 ms.
        // Wait for the disposable child to actually populate its working set.
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        let started = Instant::now();
        loop {
            let mut info: PROCESS_MEMORY_COUNTERS = zeroed();
            info.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if K32GetProcessMemoryInfo(fixture.as_raw_handle(), &mut info, info.cb) != 0
                && info.WorkingSetSize > 128 * 1024 * 1024
            {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "fixture failed to become resident"
            );
            sleep(Duration::from_millis(40));
        }
        println!("fixture ready after {:?}", started.elapsed());
        click(876, 473);
        assert_eq!(app(|a| a.panel.as_ref().unwrap().sort), 1);
        let pid = fixture.id();
        let row_index = app(|a| {
            let p = a.panel.as_mut().unwrap();
            let i = (0..p.count())
                .find(|&i| p.pick(i).unwrap().pid == pid)
                .unwrap();
            p.scroll.jump(i as f32 * 44.);
            i - (p.scroll.pos / 44.) as usize
        });
        click(340, 200 + row_index as isize * 44);
        assert_eq!(
            app(|a| a.panel.as_ref().unwrap().selected().unwrap().pid),
            pid
        );
        click(760, 550);
        assert_eq!(app(|a| a.cleaner.excluded.clone()), ["memory-fixture.exe"]);
        click(900, 550);
        assert!(app(|a| a.dialog.is_none()));
        click(760, 550);
        click(900, 550);
        assert!(app(|a| matches!(a.dialog, Some(Dialog::Trim(_)))));
        click(603, 385);
        assert!(app(|a| a.cleaner.busy()));
        for _ in 0..80 {
            sleep(Duration::from_millis(100));
            send(WM_TIMER, 6, 0);
            if app(|a| {
                a.cleaner
                    .history
                    .front()
                    .is_some_and(|r| r.observed.is_some())
            }) {
                break;
            }
        }
        assert!(fixture.try_wait().unwrap().is_none());
        app(|a| {
            let r = a.cleaner.history.front().unwrap();
            println!("{}   {:?}   {:?}", r.summary(), r.observed, r.change_mib());
            let (before, after) = r.resident.unwrap();
            assert!(before > 120 * 1024 * 1024 && after < 20 * 1024 * 1024);
            let (_, resident, elapsed) = r.observed.unwrap();
            assert!(elapsed >= 5 && resident.unwrap() > 120 * 1024 * 1024);
            assert!(r.fault_delta.is_some_and(|n| n > 0));
            println!("Post-trim page fault delta {:?}", r.fault_delta);
            assert!(a.cleaner.pages.is_some());
            let mut csv = Vec::new();
            assert_eq!(a.cleaner.write_history(&mut csv).unwrap(), 1);
            let csv = String::from_utf8(csv).unwrap();
            assert_eq!(csv.lines().count(), 2);
            assert_eq!(csv.lines().last().unwrap().split(',').count(), 19);
            std::fs::write("build/qa122/history.csv", csv).unwrap();
        });
        fixture.kill().unwrap();
        fixture.wait().unwrap();
        send(WM_TIMER, 1, 0);
        capture("memory");
        click(693, 115);
        assert!(app(|a| a.cleaner.history_open));
        capture("history");
        click(700, 113);
        click(472, 297);
        assert_eq!(app(|a| a.cleaner.options.targets), memory_tools::WORKING);
        click(444, 328);
        click(310, 370);
        click(310, 412);
        click(450, 412);
        click(450, 370);
        // Previous system-scope hitboxes must be inert, even for an elevated test runner.
        assert_eq!(app(|a| a.cleaner.options.targets), memory_tools::WORKING);
        click(874, 116);
        assert!(app(|a| matches!(
            a.dialog,
            Some(Dialog::MemoryClean(memory_tools::WORKING))
        )));
        send(WM_KEYDOWN, VK_ESCAPE as usize, 0);
        assert!(!app(|a| a.cleaner.busy()));
        capture("memory-session-only");
        click(472, 297);
        click(564, 114);
        assert!(app(|a| a.tray.active));
        send(WM_TIMER, 6, 0);
        assert!(app(|a| a.tray.active));
        send(tray::CALLBACK, 1, WM_LBUTTONUP as isize);
        assert!(!app(|a| a.tray.active));
        assert_ne!(IsWindowVisible(h), 0);
        ShowWindow(h, SW_HIDE);
        println!("Tray add, modify, restore and removal passed");
        send(WM_KEYDOWN, 0x33, 0); // 3, disk
        capture("disk");
        send(WM_KEYDOWN, 0x31, 0); // 1, CPU
        capture("cpu");
        DestroyWindow(h);
        UnregisterClassW(wc.lpszClassName, instance);
        GdiplusShutdown(token);
    }
}

thread_local! {
 static TIMINGS: RefCell<Vec<Instant>> = const { RefCell::new(Vec::new()) };
 static RECORDER: RefCell<Option<std::io::BufWriter<File>>> = const {RefCell::new(None)};
}
pub unsafe fn record_frame(dc: HDC, bmp: HBITMAP, w: i32, h: i32) {
    use std::io::Write;
    TIMINGS.with(|v| v.borrow_mut().push(Instant::now()));
    RECORDER.with(|f| {
        if let Some(out) = f.borrow_mut().as_mut() {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bytes = vec![0u8; (w * h * 4) as usize];
            if GetDIBits(
                dc,
                bmp,
                0,
                h as u32,
                bytes.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            ) == h
            {
                out.write_all(&bytes).unwrap();
            }
        }
    });
}
#[test]
#[ignore]
fn v3_motion() {
    unsafe {
        std::fs::create_dir_all("build/v3").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = w!("StillMeter3MotionTest");
        wc.lpfnWndProc = Some(window);
        assert_ne!(RegisterClassW(&wc), 0);
        app(|a| {
            a.ephemeral = true;
            a.scale = 1.;
            a.dpi = 1.;
            a.restore();
            a.system_animation = false;
            a.apply_prefs(preferences::Prefs::parse("animation=true"));
            assert!(a.animate);
            a.sync_animation();
            assert!(a.animate);
        });
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wc.lpszClassName,
            w!("StillMeter QA"),
            WS_POPUP,
            -4000,
            -4000,
            W,
            H,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        assert!(!h.is_null());
        let samples = std::env::var("QA_SAMPLES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(18);
        app(|a| a.interval = 250);
        for _ in 0..samples {
            sleep(Duration::from_millis(250));
            SendMessageW(h, WM_TIMER, 1, 0);
        }
        app(|a| {
            a.interval = 250;
            for (scale, name) in [(1., "main"), (0.85, "small"), (1.5, "large")] {
                a.scale = scale;
                capture_to(a, &format!("build/v3/{name}.png"));
            }
            a.scale = 1.;
            for (width, height) in [
                (318, 132),
                (318, 640),
                (1000, 132),
                (670, 415),
                (549, 325),
                (550, 326),
            ] {
                a.extent = (width as f32, height as f32);
                assert_eq!(a.size(), (width, height));
                assert!(a.drawer());
                assert_eq!(a.drawer_hit(width as f32 - 81., 28.), EXPAND);
                capture_to(a, &format!("build/v3/drawer-{width}-{height}.png"));
            }
            a.extent = (1000., 640.);
        });
        ShowWindow(h, SW_SHOWNOACTIVATE);
        RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
        let pump = |delay: u64| {
            let end = Instant::now() + Duration::from_millis(delay);
            let mut msg: MSG = zeroed();
            while Instant::now() < end {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let wait = end.saturating_duration_since(Instant::now()).as_millis() as u32;
                if wait > 0 {
                    MsgWaitForMultipleObjectsEx(0, null(), wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
        };
        pump(120);
        InvalidateRect(h, null(), 0);
        pump(80);
        app(|a| a.paused = true);
        let mut deltas = vec![];
        for key in [0x32, 0x35, 0x31, 0x54, 0x43, 0x1b, 0x31] {
            TIMINGS.with(|v| v.borrow_mut().clear());
            SendMessageW(h, WM_KEYDOWN, key, 0);
            pump(340);
            let frames = TIMINGS.with(|v| v.borrow().clone());
            println!("key {key} frames {}", frames.len());
            assert!(frames.len() >= 3, "missing transition");
            if key == 0x43 {
                assert!(app(|a| !a.current_sample().native.rows.is_empty()));
            }
            if key == 0x43 || key == 0x54 {
                app(|a| {
                    capture_to(
                        a,
                        if key == 0x43 {
                            "build/v3/cpu-detail.png"
                        } else {
                            "build/v3/sensors.png"
                        },
                    )
                });
            }
            deltas.extend(
                frames
                    .windows(2)
                    .map(|p| p[1].duration_since(p[0]).as_secs_f64() * 1000.),
            );
        }
        assert!(!deltas.is_empty());
        deltas.sort_by(f64::total_cmp);
        println!(
            "paint intervals n={} median={:.2}ms p95={:.2}ms max={:.2}ms",
            deltas.len(),
            deltas[deltas.len() / 2],
            deltas[deltas.len() * 95 / 100],
            deltas.last().unwrap()
        );
        std::fs::write(
            "build/v3/intervals.json",
            serde_json::to_vec(&deltas).unwrap(),
        )
        .unwrap();
        TIMINGS.with(|v| v.borrow_mut().clear());
        pump(160);
        assert_eq!(
            TIMINGS.with(|v| v.borrow().len()),
            0,
            "idle animation must stop"
        );
        app(|a| {
            a.animation = Some(false);
            a.sync_animation();
            assert!(!a.animate);
        });
        SendMessageW(h, WM_KEYDOWN, 0x32, 0);
        pump(80);
        assert!(app(|a| a.motion.offset == [0.; 3] && a.motion.opacity == 0));
        app(|a| {
            a.animation = None;
            a.sync_animation();
            assert!(!a.animate);
            a.cycle_animation();
            assert!(a.animate);
            a.paused = true;
        });
        if std::env::var_os("QA_RECORD").is_some() {
            let start = Instant::now();
            RECORDER.with(|o| {
                *o.borrow_mut() = Some(BufWriter::new(
                    File::create("build/v3/frames.bgra").unwrap(),
                ))
            });
            TIMINGS.with(|v| v.borrow_mut().clear());
            InvalidateRect(h, null(), 0);
            pump(430);
            for (key, delay) in [
                (0x31, 630),
                (0x35, 670),
                (0x32, 650),
                (0x54, 640),
                (0x43, 840),
                (0x31, 760),
            ] {
                SendMessageW(h, WM_KEYDOWN, key, 0);
                pump(delay);
            }
            let point = |x: isize, y: isize| x | (y << 16);
            for (x, y, delay) in [
                (843, 119, 570),
                (927, 119, 600),
                (768, 119, 640),
                (104, 223, 550),
                (108, 388, 650),
                (106, 545, 610),
            ] {
                SendMessageW(h, WM_MOUSEMOVE, 0, point(x, y));
                pump(170);
                SendMessageW(h, WM_LBUTTONDOWN, 1, point(x, y));
                SendMessageW(h, WM_LBUTTONUP, 0, point(x, y));
                pump(delay);
            }
            SendMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
            pump(430);
            for (key, delay) in [(0x31, 140), (0x35, 140), (0x32, 160), (0x31, 510)] {
                SendMessageW(h, WM_KEYDOWN, key, 0);
                pump(delay);
            }
            RECORDER.with(|o| *o.borrow_mut() = None);
            let times: Vec<_> = TIMINGS.with(|v| {
                v.borrow()
                    .iter()
                    .map(|t| t.duration_since(start).as_secs_f64())
                    .collect()
            });
            std::fs::write("build/v3/present.json", serde_json::to_vec(&times).unwrap()).unwrap();
        }
        DestroyWindow(h);
        UnregisterClassW(wc.lpszClassName, wc.hInstance);
        GdiplusShutdown(token);
    }
}

#[test]
#[ignore = "render the About panel with a simulated newer release, no network"]
fn update_panel() {
    unsafe {
        std::fs::create_dir_all("build/v3").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut a = App::new();
        a.scale = 1.;
        a.updates.automatic = true;
        a.updates.available = Some(updates::example());
        a.dialog = Some(Dialog::About);
        for (x, y, id) in [
            (390, 245, 73),
            (590, 245, 78),
            (500, 312, 79),
            (500, 362, 76),
            (370, 440, 74),
            (560, 440, 75),
            (200, 90, 71),
        ] {
            assert_eq!(a.target((x | (y << 16)) as LPARAM), id);
        }
        capture_to(&a, "build/v3/about-new.png");
        drop(a);
        GdiplusShutdown(token);
    }
}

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
        let c = canvas::Canvas::layout(mem, a);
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
    if s.gpu_windows {
        assert!(s.temp.is_nan() && s.vram.is_nan());
    } else {
        assert!(s.temp > 0. && s.vram > 0.);
    }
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
        send(WM_LBUTTONDOWN, 1, point(400, 35));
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
        send(WM_LBUTTONDOWN, 1, point(303, 35));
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
            w!("StillMeter 3.1.0 test"),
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
        // Docking may select a monitor with a different DPI. Resolve the logical
        // click against the active window geometry for every interaction.
        let click = |x: isize, y: isize| {
            let (sx, sy) = app(|a| a.axes());
            let pos = (x as f32 * sx).round() as isize | (((y as f32 * sy).round() as isize) << 16);
            send(WM_LBUTTONDOWN, 1, pos);
            send(WM_LBUTTONUP, 0, pos);
        };
        let capture = |name: &str| app(|a| capture_to(a, &format!("build/qa122/{name}.png")));
        app(|a| {
            a.restore();
            assert!(a.welcome.is_none() && a.dialog.is_none());
            assert!(a.monitor.enabled());
        });
        sleep(Duration::from_millis(1100));
        send(WM_TIMER, 1, 0);
        capture("direct-start");
        app(|a| a.welcome = Some(identity::Portrait::new()));
        capture("welcome-dev");
        send(WM_KEYDOWN, VK_RETURN as usize, 0);
        assert!(app(|a| a.welcome.is_none()));
        click(596, 35);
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
        click(720, 118);
        assert!(app(
            |a| matches!(a.dialog, Some(Dialog::Extensions)) && !a.monitor.channels_enabled()
        ));
        capture("extensions");
        click(727, 245);
        assert!(app(|a| a.monitor.channels_enabled()));
        click(750, 115);
        assert!(app(|a| a.dialog.is_none()));
        sleep(Duration::from_millis(180));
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
            if gpu && s.gpu_windows {
                assert!(s.temp.is_nan() && s.gpu_mhz.is_nan());
            } else if gpu {
                assert!(s.gpu_mhz > 0. && s.gpu_mem_mhz > 0.);
                assert!(s.temp.is_finite());
            }
            csv(&a.data, File::create("build/qa122/live.csv").unwrap()).unwrap();
        });
        capture("sensors");
        click(420, 195);
        assert!(app(|a| a.cpu_detail && !a.hardware_detail));
        if app(|a| a.current_sample().channels.is_ok()) {
            click(655, 118);
            assert!(app(|a| a.hardware_detail));
            capture("optional-clocks");
            click(655, 118);
            assert!(app(|a| !a.hardware_detail));
        }
        send(WM_KEYDOWN, VK_ESCAPE as usize, 0);
        click(760, 604);
        let len = app(|a| a.data.len());
        send(WM_TIMER, 1, 0);
        assert!(app(|a| a.paused && a.data.len() == len));
        click(760, 604);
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
        let bottom = app(|a| a.dock_config.height());
        click(120, (bottom - 45) as isize);
        assert!(app(|a| !a.docked && a.tools_page == MEMORY_TAB));
        click(691, 35);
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
        // This test drives the window without a normal message loop. Wait for
        // the background snapshot before selecting the disposable child.
        let deadline = Instant::now() + Duration::from_secs(6);
        while !app(|a| a.panel.as_ref().unwrap().find_pid(pid).is_some()) {
            assert!(
                Instant::now() < deadline,
                "fixture missing from background snapshot"
            );
            let mut msg: MSG = zeroed();
            if PeekMessageW(
                &mut msg,
                h,
                workers::PROCESSES,
                workers::PROCESSES,
                PM_REMOVE,
            ) != 0
            {
                DispatchMessageW(&msg);
            } else {
                sleep(Duration::from_millis(10));
            }
        }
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
        assert_eq!(
            fixture.try_wait().unwrap(),
            None,
            "fixture exited before recheck, elapsed {:?}",
            started.elapsed()
        );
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
        click(99, 300);
        capture("disk");
        click(99, 140);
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
        let click = |x: isize, y: isize| {
            let pos = x | (y << 16);
            SendMessageW(h, WM_MOUSEMOVE, 0, pos);
            SendMessageW(h, WM_LBUTTONDOWN, 1, pos);
            SendMessageW(h, WM_LBUTTONUP, 0, pos);
        };
        click(870, 547);
        pump(310);
        assert!(app(|a| a.pin.is_some()));
        app(|a| capture_to(a, "build/v3/review.png"));
        click(503, 604);
        pump(330);
        app(|a| capture_to(a, "build/v3/sources.png"));
        click(750, 118);
        pump(320);
        click(660, 118);
        pump(270);
        assert!(app(|a| a.pin.is_none()));
        let mut deltas = vec![];
        for (page, x, y) in [
            ("memory", 100, 220),
            ("gpu", 100, 465),
            ("cpu", 100, 139),
            ("sensors", 595, 35),
            ("cores", 420, 195),
            ("back", 880, 118),
            ("monitor", 303, 35),
        ] {
            TIMINGS.with(|v| v.borrow_mut().clear());
            click(x, y);
            pump(340);
            let frames = TIMINGS.with(|v| v.borrow().clone());
            println!("{page} frames {}", frames.len());
            assert!(frames.len() >= 3, "missing transition");
            if page == "cores" {
                assert!(app(|a| !a.current_sample().native.rows.is_empty()));
            }
            if page == "cores" || page == "sensors" {
                app(|a| {
                    capture_to(
                        a,
                        if page == "cores" {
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
        click(100, 220);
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
            app(|a| a.paused = false);
            SetTimer(h, 1, 250, None);
            let start = Instant::now();
            RECORDER.with(|o| {
                *o.borrow_mut() = Some(BufWriter::new(
                    File::create("build/v3/frames.bgra").unwrap(),
                ))
            });
            TIMINGS.with(|v| v.borrow_mut().clear());
            InvalidateRect(h, null(), 0);
            pump(430);
            let point = |x: isize, y: isize| x | (y << 16);
            for (x, y, delay) in [
                (100, 139, 630),
                (870, 547, 1200),
                (100, 220, 840),
                (100, 300, 820),
                (500, 604, 1600),
                (750, 118, 500),
                (660, 118, 750),
                (100, 465, 670),
                (100, 220, 650),
                (595, 35, 640),
                (420, 195, 840),
                (880, 118, 550),
                (100, 139, 760),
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
                if x == 870 {
                    app(|a| {
                        assert!(a.pin.is_some() && !a.paused);
                        assert!(a.data.back().unwrap().tick > a.pin.unwrap().end);
                        capture_to(a, "build/v3/live-review.png")
                    });
                }
                if x == 500 {
                    app(|a| capture_to(a, "build/v3/live-sources.png"));
                }
            }
            KillTimer(h, 1);
            SendMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0);
            pump(430);
            for (x, y, delay) in [
                (100, 139, 140),
                (100, 465, 140),
                (100, 220, 160),
                (100, 139, 510),
            ] {
                click(x, y);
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

#[test]
fn responsive_hit_targets_and_work_area() {
    let mut a = App::new();
    a.extent = (1500., 800.);
    a.dpi = 1.5;
    a.fit_work(2560, 1440);
    assert_eq!(a.size(), (2250, 1200));
    let (sx, sy) = a.axes();
    let point = |x: f32, y: f32| ((x * sx) as isize) | (((y * sy) as isize) << 16);
    assert_eq!(a.target(point(100., 602.)), 33);
    assert_eq!(a.target(point(963., 30.)), CLOSE);
    assert_eq!(a.target(point(780., 35.)), DOCK);
    assert_eq!(a.target(point(850., 35.)), SIZE);
    assert_eq!(a.target(point(665., 604.)), TRAY_HIDE);
    assert_eq!(a.target(point(502., 604.)), READ_SOURCES);
    assert_eq!(a.target(point(585., 604.)), SCREENSHOT);
    assert_eq!(a.target(point(760., 604.)), PAUSE);
    assert_eq!(a.target(point(880., 604.)), SAVE);
    a.dialog = Some(Dialog::About);
    assert_eq!(a.target(point(372., 245.)), 73);
    a.fit_work(1024, 640);
    let (w, h) = a.size();
    assert!(w <= 1024 && h <= 640);
    assert!(!a.drawer());
}

// A synthetic pointer move may arrive between the last drag and the button-up
// event. It must not commit the desktop cursor's unrelated position.
#[test]
fn drawer_rejects_unpressed_motion() {
    unsafe {
        let module = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = module;
        wc.lpszClassName = w!("StillMeterDrawerEventTest");
        wc.lpfnWndProc = Some(window);
        assert_ne!(RegisterClassW(&wc), 0);
        app(|a| {
            a.ephemeral = true;
            a.dpi = 1.5;
            a.scale = 1.5;
            a.animate = false;
        });
        let h = CreateWindowExW(
            0,
            wc.lpszClassName,
            w!("Drawer test"),
            WS_POPUP,
            155,
            130,
            1500,
            960,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        assert!(!h.is_null());
        let send = |msg, flags, x: i32, y: i32| {
            let point = ((x as u16 as usize) | ((y as u16 as usize) << 16)) as isize;
            SendMessageW(h, msg, flags, point);
        };
        let size = || {
            let mut r = zeroed();
            assert_ne!(GetWindowRect(h, &mut r), 0);
            (r.right - r.left, r.bottom - r.top)
        };
        send(WM_LBUTTONDOWN, 1, 1497, 957);
        send(WM_MOUSEMOVE, 1, -3, -3);
        assert_eq!(size(), (477, 198));
        send(WM_MOUSEMOVE, 0, 696, 623);
        assert_eq!(size(), (477, 198));
        send(WM_MOUSEMOVE, 2, 790, 700);
        assert_eq!(size(), (477, 198));
        send(WM_MOUSEMOVE, 5, 897, 397);
        assert_eq!(size(), (900, 400));
        send(WM_LBUTTONUP, 0, 897, 397);
        send(WM_MOUSEMOVE, 1, 996, 600);
        assert_eq!(size(), (900, 400));
        assert!(app(|a| a.sizing.is_none()));
        send(WM_LBUTTONDOWN, 1, 897, 397);
        send(WM_CANCELMODE, 0, 0, 0);
        assert!(app(|a| a.sizing.is_none()));
        assert_ne!(GetCapture(), h);
        DestroyWindow(h);
        UnregisterClassW(wc.lpszClassName, module);
    }
}

#[test]
#[ignore = "verify visible controls and absence of command keys via Win32"]
fn direct_controls_window() {
    unsafe {
        std::fs::create_dir_all("build/qa303").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = w!("StillMeterControlsTest");
        wc.lpfnWndProc = Some(window);
        assert_ne!(RegisterClassW(&wc), 0);
        app(|a| {
            a.ephemeral = true;
            a.scale = 1.;
            a.dpi = 1.;
            a.apply_prefs(preferences::Prefs::parse("animation=false"));
            a.paused = true;
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wc.lpszClassName,
            w!("StillMeter controls test"),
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
        assert!(!hwnd.is_null());
        let click = |x: isize, y: isize| {
            SendMessageW(hwnd, WM_LBUTTONDOWN, 1, x | (y << 16));
            SendMessageW(hwnd, WM_LBUTTONUP, 0, x | (y << 16));
        };
        let key = |k: u16| {
            SendMessageW(hwnd, WM_KEYDOWN, k as usize, 0);
        };
        app(|a| capture_to(a, "build/qa303/home.png"));
        for k in (0x41..=0x5a)
            .chain(0x30..=0x39)
            .chain(VK_F1..=VK_F12)
            .chain([VK_SPACE])
        {
            key(k);
            SendMessageW(hwnd, WM_KEYDOWN, k as usize, 1 << 30);
            assert!(
                app(|a| a.paused
                    && !a.mini
                    && !a.docked
                    && a.tools_page == 0
                    && a.panel.is_none()
                    && !a.device
                    && a.dialog.is_none()
                    && a.selected == 0
                    && !a.animate),
                "unexpected command for key {k}"
            );
        }
        click(100, 463);
        assert_eq!(app(|a| a.selected), 4);
        click(650, 118);
        assert!(app(|a| matches!(
            a.dialog,
            Some(Dialog::FramePicker { .. })
        ) && a.return_to_chart));
        click(752, 114);
        assert!(app(|a| a.dialog.is_none()
            && a.panel.is_none()
            && a.route().tab == 0
            && a.selected == 4));
        click(100, 140);
        click(595, 35);
        click(715, 117);
        assert!(app(|a| matches!(a.dialog, Some(Dialog::Extensions))
            && !a.monitor.channels_enabled()
            && a.sensor_source.is_none()));
        click(753, 112);
        assert!(app(|a| a.dialog.is_none() && a.tools_page == SENSOR_TAB));
        click(302, 35);
        // Use samples with known timestamps so this exercises real capture, not
        // only the math helper. The drag may continue outside the plot rect.
        app(|a| {
            a.data.clear();
            let mut row = a.monitor.sample();
            let start = row.tick;
            row.total = 100.;
            for i in 0..=60 {
                row.tick = start + Duration::from_secs(i);
                row.used = i as f64;
                row.cpu = if i == 45 {
                    86.
                } else if i == 60 {
                    54.
                } else {
                    12.
                };
                if i == 60 {
                    row.top = Some(std::sync::Arc::new(processes::Top {
                        start: row.tick - Duration::from_secs(1),
                        end: row.tick,
                        groups: [
                            vec![
                                ("ExampleGame.exe".into(), 32.1),
                                ("VideoEditor.exe".into(), 10.7),
                                ("Browser.exe".into(), 5.7),
                                ("AudioService.exe".into(), 2.4),
                                ("StillMeter.exe".into(), 0.2),
                            ],
                            vec![("ExampleGame.exe".into(), 1024. * MIB)],
                            vec![],
                        ],
                    }));
                }
                row.gap = false;
                a.data.push_back(row.clone());
            }
        });
        click(100, 220);
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, 588 | (360 << 16));
        assert!(app(
            |a| a.scrubbing && a.review_sample().unwrap().used == 30.
        ));
        SendMessageW(hwnd, WM_MOUSEMOVE, 1, 743 | (380 << 16));
        assert_eq!(app(|a| a.review_sample().unwrap().used), 45.);
        SendMessageW(hwnd, WM_LBUTTONUP, 0, 743 | (380 << 16));
        assert!(!app(|a| a.scrubbing));
        assert_ne!(GetCapture(), hwnd);
        click(860, 547);
        assert_eq!(app(|a| a.review_sample().unwrap().used), 60.);
        click(670, 547);
        assert!(
            app(|a| a.dialog.is_some() && a.pin.is_some()),
            "missing historical applications"
        );
        assert!(app(|a| a.ranked().is_some()));
        click(293, 194);
        assert!(app(|a| matches!(a.dialog, Some(Dialog::Breakdown(0)))));
        std::fs::create_dir_all("build/v3").unwrap();
        app(|a| capture_to(a, "build/v3/process-history-example.png"));
        click(700, 194);
        assert!(app(|a| matches!(a.dialog, Some(Dialog::Breakdown(2)))));
        click(755, 115);
        assert!(app(|a| a.dialog.is_none() && a.pin.is_some()));
        assert!(app(|a| a.pin.is_some() && a.paused));
        click(500, 604);
        assert!(app(|a| matches!(a.dialog, Some(Dialog::Sources))));
        click(754, 115);
        assert!(app(|a| a.pin.is_some() && a.dialog.is_none()));
        click(100, 139);
        assert!(app(|a| a.selected == 0 && a.pin.is_some()));
        click(650, 115);
        assert!(app(|a| a.pin.is_none() && a.paused));
        click(401, 35);
        for _ in 0..100 {
            SendMessageW(hwnd, workers::PROCESSES, 0, 0);
            if app(|a| a.panel.as_ref().is_some_and(|p| p.count() > 0)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(app(
            |a| a.paused && a.panel.as_ref().is_some_and(|p| p.count() > 0)
        ));
        click(644, 110);
        assert!(app(|a| matches!(
            a.dialog,
            Some(Dialog::FramePicker {
                all: false,
                page: 0
            })
        )));
        click(348, 164);
        click(523, 162);
        for ch in "Example.Test".chars() {
            SendMessageW(hwnd, WM_CHAR, ch as usize, 0);
        }
        assert!(app(|a| a.panel.as_ref().unwrap().query == "Example.Test"));
        click(670, 162);
        assert!(app(|a| a.panel.as_ref().unwrap().query.is_empty()));
        // Opening from pause requests one fresh list. Wait for its completion
        // before paging, just like the first process snapshot above.
        for _ in 0..100 {
            SendMessageW(hwnd, workers::PROCESSES, 0, 0);
            if app(|a| !a.panel.as_ref().unwrap().refreshing()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(app(|a| a.panel.as_ref().is_some_and(|p| !p.refreshing()
            && !p.error
            && p.targets(true).count() > 0)));
        click(757, 510);
        assert!(app(
            |a| matches!(a.dialog,Some(Dialog::FramePicker{all:true,page}) if page==usize::from(a.panel.as_ref().unwrap().targets(true).count()>PICK_SIZE))
        ));
        click(662, 510);
        click(222, 164);
        assert!(app(|a| matches!(
            a.dialog,
            Some(Dialog::FramePicker {
                all: false,
                page: 0
            })
        )));
        click(750, 164);
        assert!(!app(|a| a.frames.active()));
        app(|a| {
            a.frames.status = frames::problem(ERROR_ACCESS_DENIED);
            a.frames.name = "ExampleGame.exe".into();
        });
        click(259, 510);
        assert!(app(|a| a.panel.is_none()
            && a.dialog.is_none()
            && a.paused
            && a.review_sample().is_some_and(|s| s.cpu == 86.)));
        click(595, 35);
        click(420, 195);
        assert!(app(|a| a.cpu_detail));
        click(690, 119);
        assert!(app(|a| matches!(a.dialog, Some(Dialog::Sources))));
        click(750, 118);
        click(303, 35);
        assert!(app(|a| a.dialog.is_none() && !a.cpu_detail));
        click(850, 35);
        assert!(app(|a| a.mini));
        key(VK_ESCAPE);
        assert!(!app(|a| a.mini));
        app(|a| {
            a.scale = 1.;
            a.dpi = 1.;
            a.extent = (1000., 640.);
        });
        click(780, 35);
        assert!(app(|a| a.docked));
        key(VK_ESCAPE);
        assert!(!app(|a| a.docked));
        DestroyWindow(hwnd);
        UnregisterClassW(wc.lpszClassName, wc.hInstance);
        GdiplusShutdown(token);
    }
}

#[test]
fn chart_has_direct_review_target() {
    let mut a = App::new();
    a.dpi = 1.;
    a.scale = 1.;
    a.extent = (1000., 640.);
    // Even while waiting for data, a click must not be routed to another page.
    let pt = |x: isize, y: isize| x | (y << 16);
    assert_eq!(a.target(pt(875, 547)), PEAK);
    assert_eq!(a.target(pt(899, 522)), NONE);
    assert_eq!(a.target(pt(857, 118)), 6);
}

#[test]
#[ignore = "requires qa/dxgi-fixture.rs and local Windows trace permission"]
fn windows_dxgi_fixture() {
    unsafe {
        std::fs::create_dir_all("build/v3").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut a = App::new();
        a.scale = 1.;
        a.ephemeral = true;
        let mut child = std::process::Command::new("build/dxgi-fixture.exe")
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let panel = processes::Panel::new(0);
        let row = panel.find_pid(child.id()).unwrap();
        a.frames.start(row);
        for _ in 0..36 {
            std::thread::sleep(Duration::from_millis(100));
            a.frames.poll();
            if !a.frames.active() {
                break;
            }
        }
        let count = a.frames.values.len();
        println!("status {}, intervals {}", a.frames.status, count);
        a.dialog = Some(Dialog::Frames);
        capture_to(&a, "build/v3/game.png");
        assert!(child.wait().unwrap().success());
        for _ in 0..30 {
            a.frames.poll();
            if !a.frames.active() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!a.frames.active());
        assert!(count >= 20);
        assert!(a.frames.status.contains("退出"));
        assert!(a.frames.requires_selection());
        assert!(a.frames.values.len() >= count);
        let mut other = row.clone();
        other.born += 1;
        a.frames.sync_target(Some(&other));
        assert!(a.frames.values.is_empty() && a.frames.name.is_empty());
        a.frames.start(&other);
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(30));
            a.frames.poll();
            if !a.frames.active() {
                break;
            }
        }
        assert!(!a.frames.active() && a.frames.values.is_empty());
        a.frames.status = frames::problem(ERROR_ACCESS_DENIED);
        a.frames.name = "ExampleGame.exe".into();
        capture_to(&a, "build/v3/game-denied-example.png");
        drop(a);
        GdiplusShutdown(token);
    }
}

#[test]
#[ignore = "requires Windows trace permission, uses only this test process"]
fn windows_no_frame_timeout_and_reconnect() {
    let panel = processes::Panel::new(0);
    let row = panel.find_pid(std::process::id()).unwrap();
    let mut meter = frames::Meter::default();
    meter.start(row);
    let before = Instant::now();
    while meter.active() && before.elapsed() < Duration::from_secs(22) {
        std::thread::sleep(Duration::from_millis(100));
        meter.poll();
    }
    println!(
        "No-frame result {:?} in {:?}",
        meter.status,
        before.elapsed()
    );
    assert!(!meter.active() && meter.values.is_empty() && meter.status.contains("15 秒"));
    // Same process means the same logger name. A leaked session would reject restart.
    meter.start(row);
    let before = Instant::now();
    while meter.active() && meter.status != "正在测量" && before.elapsed() < Duration::from_secs(5)
    {
        std::thread::sleep(Duration::from_millis(50));
        meter.poll();
    }
    assert_eq!(meter.status, "正在测量");
    meter.stop();
    meter.shutdown();
    assert!(!meter.active());
}

#[path = "qa/gpu_history.rs"]
mod gpu_history;

#[path = "qa/restricted.rs"]
mod restricted;

#[test]
#[ignore = "requires Windows GPU Engine and GPU Adapter Memory counters"]
fn windows_only_dashboard() {
    unsafe {
        std::fs::create_dir_all("build/v3").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut a = App::new();
        a.ephemeral = true;
        a.scale = 1.;
        a.dpi = 1.;
        a.selected = 4;
        a.interval = 250;
        a.monitor.windows_only_gpu();
        for _ in 0..8 {
            sleep(Duration::from_millis(260));
            push(&mut a.data, a.monitor.sample_at(250));
        }
        let sample = a.current_sample();
        assert!(
            sample.gpu_windows
                && sample.value(4).is_finite()
                && sample.vram.is_nan()
                && sample.temp.is_nan()
        );
        assert!(
            sample.windows_memory.dedicated.is_some() || sample.windows_memory.shared.is_some()
        );
        assert!(sample.channels.is_err() && sample.measured_core_temp().is_nan());
        println!(
            "GPU display label: {} identified={}",
            sample.gpu_label(),
            sample.gpu_key.is_some()
        );
        assert!(sample.gpu_key.is_some());
        println!(
            "Windows only GPU load {:.2}% memory {:?}",
            sample.gpu, sample.windows_memory
        );
        capture_to(&a, "build/v3/windows-gpu.png");
        a.tools_page = SENSOR_TAB;
        capture_to(&a, "build/v3/windows-sensors.png");
        a.tools_page = 0;
        a.dialog = Some(Dialog::Sources);
        capture_to(&a, "build/v3/windows-sources.png");
        let mut stale = sample.clone();
        stale.tick -= Duration::from_secs(6);
        assert_eq!(
            a.monitor.display(&stale, false).windows_memory,
            windows_cpu::GpuMemory::default()
        );
        assert_eq!(
            a.monitor.display(&stale, true).windows_memory,
            sample.windows_memory
        );
        a.monitor.set_gpu(false);
        assert_eq!(
            a.current_sample().windows_memory,
            windows_cpu::GpuMemory::default()
        );
        drop(a);
        GdiplusShutdown(token);
    }
}

#[test]
fn direct_animation_controls_and_frame_choices() {
    for (x, expected) in [
        (102, ANIMATION_ON),
        (149, ANIMATION_OFF),
        (190, ANIMATION_SYSTEM),
    ] {
        assert_eq!(hit(false, x, 571), expected);
    }
    assert_eq!(frames::picker_hit(490, 220), NONE);
    assert_eq!(frames::picker_hit(750, 220), PICK_FIRST);
    assert_eq!(frames::picker_hit(750, 441), PICK_LAST);
    assert_eq!(frames::picker_hit(750, 461), NONE);
    assert_eq!(frames::hit(609, 114), FRAME_CHANGE);
}

#[test]
fn small_screen_close_targets_survive_dpi_fitting() {
    let mut a = App::new();
    for (w, h) in [
        (1024, 560),
        (1280, 640),
        (1366, 728),
        (1920, 1040),
        (2560, 1400),
    ] {
        for dpi in [1., 1.25, 1.5, 1.75, 2., 2.5, 3.] {
            for (ew, eh, x, y) in [(1000., 640., 964., 35.), (318., 132., 289., 28.)] {
                a.extent = (ew, eh);
                a.dpi = dpi;
                a.fit_work(w, h);
                let (cx, cy) = ((x * a.scale).round() as i32, (y * a.scale).round() as i32);
                assert_eq!(a.target((cx as isize) | ((cy as isize) << 16)), CLOSE);
                assert!(window_fx::resize_edge(&a, cx, cy).is_none());
                assert!(window_fx::resize_edge(&a, a.size().0 - 2, 2).is_some());
            }
        }
    }
}
#[test]
fn return_to_saved_display_and_fit_after_removal() {
    let mut a = App::new();
    let work = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    let r = a.main_bounds(work(0, 0, 2560, 1400), 1.5, 120, 80);
    assert_eq!((r.left, r.top, a.size()), (120, 80, (1500, 960)));
    let r = a.main_bounds(work(-1920, -100, 0, 980), 1., -1800, -60);
    assert_eq!((r.left, r.top, a.size()), (-1800, -60, (1000, 640)));
    a.dock_config.display = 2;
    a.sync_screens(1);
    assert_eq!(a.dock_config.display, 0);
    let r = a.main_bounds(work(0, 0, 1280, 680), 1.5, -1800, -60);
    assert_eq!((r.left, r.top), (0, 0));
    assert!(r.right <= 1280 && r.bottom <= 680);
    assert_eq!((r.right - r.left, r.bottom - r.top), a.size());
}

#[test]
#[ignore = "real Windows GPU device refresh and sampler isolation"]
fn live_display_change() {
    let mut worker = workers::Sampler::new().unwrap();
    let next = |worker: &mut workers::Sampler| {
        let before = Instant::now();
        loop {
            worker.request(null_mut(), 250, true);
            sleep(Duration::from_millis(60));
            if let Some(s) = worker.take() {
                if s.value(4).is_finite() {
                    return s;
                }
            }
            assert!(before.elapsed().as_secs() < 15);
        }
    };
    let first = next(&mut worker);
    worker.request(null_mut(), 250, true);
    worker.devices_changed();
    let second = next(&mut worker);
    assert!(second.tick > first.tick);
    assert!(second.value(1).is_finite());
    assert_ne!(second.reading(0).status, crate::monitor::Status::Loading);
    println!(
        "After display refresh: {} / {} / {:.1}%",
        second.gpu_label(),
        second.reading(4).source,
        second.gpu
    );
    assert_eq!(first.gpu_name, second.gpu_name);
    worker.request(null_mut(), 250, false);
    let start = Instant::now();
    loop {
        if let Some(off) = worker.take() {
            assert!(!off.gpu_enabled && off.gpu_name.is_none() && off.gpu_key.is_none());
            break;
        }
        assert!(start.elapsed().as_secs() < 10);
        sleep(Duration::from_millis(20));
    }
}

#[test]
fn missing_gpu_actions_avoid_invisible_controls() {
    let mut a = App::new();
    a.ephemeral = true;
    a.selected = 4;
    a.monitor.simulate_missing_gpu();
    push(&mut a.data, a.monitor.sample());
    assert!(a.monitor.enabled());
    assert!(!a.has_gpu_history());
    let hit = |a: &App, x: f32, y: f32| {
        let (sx, sy) = a.axes();
        a.target(((x * sx).round() as isize) | (((y * sy).round() as isize) << 16))
    };
    assert_eq!(hit(&a, 500., 605.), READ_SOURCES);
    assert_eq!(hit(&a, 523., 410.), NONE);
    assert_eq!(hit(&a, 522., 224.), GPU);
    assert_eq!(hit(&a, 848., 549.), NONE);
    assert_eq!(hit(&a, 702., 355.), NONE);
    assert_eq!(hit(&a, 765., 602.), PAUSE);
    a.monitor.toggle_gpu();
    assert!(!a.monitor.enabled());
    assert_eq!(hit(&a, 390., 435.), GPU);
    assert_eq!(hit(&a, 378., 410.), NONE);
}

#[test]
#[ignore = "render GPU states without requiring graphics counters"]
fn gpu_empty_views() {
    unsafe {
        std::fs::create_dir_all("build/v3").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut a = App::new();
        a.ephemeral = true;
        a.scale = 1.;
        a.dpi = 1.;
        a.selected = 4;
        a.monitor.simulate_missing_gpu();
        push(&mut a.data, a.monitor.sample());
        capture_to(&a, "build/v3/gpu-empty.png");
        a.dialog = Some(Dialog::Sources);
        capture_to(&a, "build/v3/gpu-empty-sources.png");
        a.dialog = None;
        a.tools_page = SENSOR_TAB;
        capture_to(&a, "build/v3/gpu-empty-sensors.png");
        a.tools_page = 0;
        a.paused = true;
        capture_to(&a, "build/v3/gpu-empty-paused.png");
        let s = a.data.back_mut().unwrap();
        s.gpu_enabled = true;
        s.gpu_windows = true;
        s.gpu = 0.;
        s.windows_memory.dedicated = Some(384. * MIB);
        a.monitor.toggle_gpu();
        a.peak();
        assert_eq!(a.review_sample().unwrap().value(4), 0.);
        capture_to(&a, "build/v3/gpu-off-review.png");
        a.pin = None;
        capture_to(&a, "build/v3/gpu-off.png");
        drop(a);
        GdiplusShutdown(token);
    }
}

#[test]
#[ignore = "Windows GDI+ raster check for a chart with two isolated samples"]
fn isolated_samples_are_visible_without_bridging_a_pause() {
    unsafe {
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut a = App::new();
        a.ephemeral = true;
        a.scale = 1.;
        a.dpi = 1.;
        a.selected = 1;
        a.paused = true;
        let mut s = a.data.pop_back().unwrap();
        s.total = 100.;
        s.used = 25.;
        s.tick -= Duration::from_secs(3);
        a.data.push_back(s.clone());
        s.gap = true;
        s.tick += Duration::from_secs(3);
        a.data.push_back(s);
        let dc = GetDC(null_mut());
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, 1000, 640);
        let old = SelectObject(mem, bmp);
        {
            let c = canvas::Canvas::layout(mem, &a);
            a.draw(&c);
        }
        let y = 365; // 25% at a 40% ceiling, plot [288,492].
        let mark = GetPixel(mem, 588, y);
        let between = GetPixel(mem, 743, y);
        let last = GetPixel(mem, 898, y);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(null_mut(), dc);
        drop(a);
        GdiplusShutdown(token);
        assert_ne!(last, 0xffffffff);
        assert_eq!(mark, last, "missing isolated sample");
        assert_ne!(between, last, "unexpected line across pause");
    }
}

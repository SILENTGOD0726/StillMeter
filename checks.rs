use super::*;
use std::{thread::sleep, time::Duration};
use windows_sys::{core::GUID, Win32::Graphics::GdiPlus::*};

// An opt-in check using real samples, with no desktop pixels in the output.
#[test]
#[ignore]
fn live_view() {
    unsafe {
        std::fs::create_dir_all("build").unwrap();
        let mut token = 0;
        let mut input: GdiplusStartupInput = zeroed();
        input.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut token, &input, null_mut()), 0);
        let mut a = App::new();
        a.interval = 500;
        for _ in 0..122 {
            sleep(Duration::from_millis(500));
            push(&mut a.data, a.monitor.sample());
        }
        let f = File::create("build/live.csv").unwrap();
        csv(&a.data, BufWriter::new(f)).unwrap();
        let capture = |a: &App, name: &str| {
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
                    wide(&format!("build/{name}.png")).as_ptr(),
                    &encoder,
                    null()
                ),
                0
            );
            GdipDisposeImage(img.cast());
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(null_mut(), dc);
        };
        a.custom = true;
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

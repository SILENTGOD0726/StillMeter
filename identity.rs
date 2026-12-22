//! Brand artwork is decoded only on the welcome screen.
use crate::canvas::*;
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{Graphics::GdiPlus::*, UI::Shell::SHCreateMemStream};
pub struct Portrait {
    image: *mut GpImage,
    stream: *mut c_void,
}
impl Portrait {
    pub fn new() -> Self {
        unsafe {
            static PNG: &[u8] = include_bytes!("kirin.png");
            let stream = SHCreateMemStream(PNG.as_ptr(), PNG.len() as u32);
            let mut image = null_mut();
            if !stream.is_null() {
                GdipLoadImageFromStream(stream, &mut image);
            }
            Self { image, stream }
        }
    }
    pub fn draw(&self, c: &Canvas, x: f32, y: f32, d: f32) {
        unsafe {
            let s = c.s;
            if self.image.is_null() {
                c.label(x, y + 100., d, 14., WHITE, "插画解码失败，请重新安装。");
                return;
            }
            GdipSetInterpolationMode(c.g, InterpolationModeHighQualityBicubic);
            GdipDrawImageRectI(
                c.g,
                self.image,
                (x * s) as i32,
                (y * s) as i32,
                (d * s) as i32,
                (d * s) as i32,
            );
        }
    }
}
impl Drop for Portrait {
    fn drop(&mut self) {
        unsafe {
            if !self.image.is_null() {
                GdipDisposeImage(self.image);
            }
            if !self.stream.is_null() {
                // SHCreateMemStream returns an owning IStream reference. Release follows QueryInterface and AddRef.
                let vtable = *(self.stream as *const *const *const c_void);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vtable.add(2));
                release(self.stream);
            }
        }
    }
}
pub fn mark(c: &Canvas, x: f32, y: f32, s: f32, col: u32) {
    let points = [
        (0., 12.),
        (6., 12.),
        (10., 5.),
        (15., 22.),
        (21., 0.),
        (25., 12.),
        (32., 12.),
    ];
    let path: Vec<_> = points.iter().map(|(u, v)| (x + u * s, y + v * s)).collect();
    c.plot(&path, 2.6 * s, col, None);
    c.dot(x + 32. * s, y + 12. * s, 2.5 * s, col);
}
pub fn petal(c: &Canvas, x: f32, y: f32, r: f32, color: u32) {
    for i in 0..5 {
        let a = i as f32 * std::f32::consts::TAU / 5. - 1.57;
        c.dot(x + r * a.cos(), y + r * a.sin(), r * 0.78, color);
    }
    c.dot(x, y, r * 0.39, 0xe5bd71);
}
pub fn welcome(c: &Canvas, p: &Portrait, hover: usize) {
    c.shade();
    c.rect(133., 99., 734., 442., 23., WHITE);
    c.rect(133., 99., 339., 442., 23., 0x103b34);
    c.rect(444., 99., 32., 442., 0., 0x103b34);
    for r in [126., 143., 146.] {
        c.ring(304., 309., r, 0.9, 0x335b50);
    }
    for (x, y, r) in [
        (190., 177., 6.),
        (405., 182., 3.7),
        (430., 398., 5.),
        (187., 421., 3.),
    ] {
        petal(c, x, y, r, 0xf0ecce);
    }
    p.draw(c, 148., 147., 311.);
    c.center(133., 493., 343., 13., 0xe3d6aa, "庄方宜   /   春梨");
    mark(c, 517., 161., 0.92, BLUE);
    c.text(561., 171., 206., 20., true, INK, "StillMeter", 0);
    c.text(515., 240., 340., 28., true, INK, "欢迎使用 StillMeter", 0);
    c.label(
        517.,
        289.,
        324.,
        15.,
        MUTE,
        "在本机查看实时负载，按 P 查找高占用进程。",
    );
    c.label(
        517.,
        319.,
        324.,
        15.,
        MUTE,
        "按 M 切换迷你窗，按 Ctrl + S 导出日志。",
    );
    c.rect(517., 358., 302., 1., 0., LINE);
    c.label(
        517.,
        389.,
        317.,
        13.,
        MUTE,
        "默认每秒采样一次。监控数据仅保存在内存中。",
    );
    c.rect(
        517.,
        438.,
        305.,
        48.,
        13.,
        if hover == 70 { 0x125846 } else { BLUE },
    );
    c.text(517., 462., 305., 16., true, WHITE, "开始监控", 1);
}

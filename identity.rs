//! Optional user artwork stays local. The bundled dial is the fallback when no local portrait is available.
use crate::canvas::*;
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{Graphics::GdiPlus::*, UI::Shell::SHCreateMemStream};
pub struct Portrait {
    image: *mut GpImage,
    stream: *mut c_void,
}
impl Portrait {
    pub fn new() -> Self {
        Self::decode(include_bytes!("assets/needle.png"))
    }
    pub fn local() -> Option<Self> {
        let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("StillMeter-3")
            .join("portrait.png");
        if std::fs::metadata(&path).ok()?.len() > 1_048_576 {
            return None;
        }
        let data = std::fs::read(path).ok()?;
        if data.len() < 24 || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return None;
        }
        let width = u32::from_be_bytes(data[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(data[20..24].try_into().ok()?);
        if width != height || !(16..=1024).contains(&width) {
            return None;
        }
        let p = Self::decode(&data);
        (!p.image.is_null()).then_some(p)
    }
    fn decode(data: &[u8]) -> Self {
        unsafe {
            let stream = SHCreateMemStream(data.as_ptr(), data.len() as u32);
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
                c.label(x, y + 100., d, 14., WHITE, "无法载入应用图标");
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
    let (cx, cy) = (x + 15. * s, y + 11. * s);
    let arc: Vec<_> = (0..=40)
        .map(|i| {
            let a = (38. + 284. * i as f32 / 40.).to_radians();
            (cx + 12. * s * a.cos(), cy + 12. * s * a.sin())
        })
        .collect();
    c.plot(&arc, 3.2 * s, col, None);
    c.line(cx, cy, cx + 15. * s, cy, 3.6 * s, col);
    c.dot(cx, cy, 3.1 * s, col);
    c.dot(cx + 15. * s, cy, 1.8 * s, col);
}
pub fn welcome(c: &Canvas, p: &Portrait, hover: usize) {
    c.shade();
    c.rect(133., 99., 734., 442., 23., 0xf4f1e8);
    c.rect(133., 99., 339., 442., 23., 0x123c35);
    c.rect(444., 99., 32., 442., 0., 0x123c35);
    p.draw(c, 218., 178., 172.);
    c.text(145., 391., 318., 31., true, 0xf4f1e8, "StillMeter", 1);
    c.center(
        145.,
        432.,
        318.,
        14.,
        0x9dd7c8,
        concat!("v", env!("CARGO_PKG_VERSION"), "  ·  Windows x64"),
    );
    c.text(515., 161., 330., 25., true, INK, "查看这台电脑的负载", 0);
    for (i, (title, detail)) in [
        (
            "基础监控在本机运行",
            "点击「读数来源」查看每项数据的来源与状态。",
        ),
        (
            "点击「最忙逻辑处理器」查看分项负载",
            "GPU 默认开启，可能增加独显功耗。",
        ),
        ("随时暂停或退出", "点底栏可暂停采样、保存截图或导出日志。"),
    ]
    .iter()
    .enumerate()
    {
        let y = 220. + i as f32 * 72.;
        c.text(517., y, 323., 16., true, INK, title, 0);
        c.label(517., y + 26., 331., 13.5, 0x405c53, detail);
    }
    c.rect(
        517.,
        438.,
        305.,
        48.,
        13.,
        if hover == 70 { 0x125846 } else { 0x123c35 },
    );
    c.text(517., 462., 305., 16., true, WHITE, "返回监控", 1);
}

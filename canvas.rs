use std::ptr::null_mut;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::RECT,
        Graphics::{Gdi::*, GdiPlus::*},
    },
};
#[derive(Default)]
struct Fonts(Vec<((i32, bool, bool), HFONT)>);
impl Drop for Fonts {
    fn drop(&mut self) {
        for (_, f) in self.0.drain(..) {
            unsafe {
                DeleteObject(f);
            }
        }
    }
}
thread_local! {static FONTS:std::cell::RefCell<Fonts>=Default::default();}
pub struct Canvas {
    h: HDC,
    pub g: *mut GpGraphics,
    pub s: f32,
    sx: f32,
    sy: f32,
}
pub const INK: u32 = 0x192d35;
pub const MUTE: u32 = 0x5b6b76;
pub const BLUE: u32 = 0x006e66;
pub const WHITE: u32 = 0xffffff;
pub const LINE: u32 = 0xe1e8ea;
pub const PALETTE: [u32; 5] = [BLUE, 0x6556a2, 0xb26b28, 0x2e6eaa, 0xb94750];
impl Canvas {
    pub unsafe fn new(h: HDC, s: f32) -> Self {
        let mut g = null_mut();
        GdipCreateFromHDC(h, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        SetBkMode(h, TRANSPARENT as i32);
        Self {
            h,
            g,
            s,
            sx: s,
            sy: s,
        }
    }
    pub unsafe fn layout(h: HDC, app: &crate::App) -> Self {
        let (sx, sy) = app.axes();
        let mut c = Self::new(h, sx.min(sy));
        c.sx = sx;
        c.sy = sy;
        if (sx - sy).abs() > 0.0001 {
            GdipScaleWorldTransform(c.g, sx / c.s, sy / c.s, MatrixOrderAppend);
        }
        c
    }
    fn p(&self, x: f32, y: f32) -> PointF {
        PointF {
            X: x * self.s,
            Y: y * self.s,
        }
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(0xff000000 | color, &mut brush);
            let s = self.s;
            if r == 0. {
                GdipFillRectangle(self.g, brush.cast(), x * s, y * s, w * s, h * s);
            } else {
                let mut path = null_mut();
                GdipCreatePath(FillModeWinding, &mut path);
                let d = 2. * r;
                for (a, b, angle) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    GdipAddPathArc(path, a * s, b * s, d * s, d * s, angle, 90.);
                }
                GdipClosePathFigure(path);
                GdipFillPath(self.g, brush.cast(), path);
                GdipDeletePath(path);
            }
            GdipDeleteBrush(brush.cast());
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: u32) {
        unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(c | 0xff000000, &mut b);
            let s = self.s;
            GdipFillEllipse(
                self.g,
                b.cast(),
                (x - r) * s,
                (y - r) * s,
                2. * r * s,
                2. * r * s,
            );
            GdipDeleteBrush(b.cast());
        }
    }
    pub fn line(&self, x: f32, y: f32, u: f32, v: f32, t: f32, color: u32) {
        self.plot(&[(x, y), (u, v)], t, color, None)
    }
    pub fn plot(&self, points: &[(f32, f32)], width: f32, c: u32, fill: Option<(f32, f32)>) {
        unsafe {
            if points.len() < 2 {
                return;
            }
            let mut pts: Vec<_> = points.iter().map(|&(x, y)| self.p(x, y)).collect();
            let count = pts.len() as i32;
            if let Some((top, bottom)) = fill {
                let mut grad = null_mut();
                GdipCreateLineBrush(
                    &self.p(0., top),
                    &self.p(0., bottom + 1.),
                    0x42000000 | c,
                    0x02000000 | c,
                    WrapModeTileFlipY,
                    &mut grad,
                );
                pts.push(self.p(points.last().unwrap().0, bottom));
                pts.push(self.p(points[0].0, bottom));
                GdipFillPolygon(
                    self.g,
                    grad.cast(),
                    pts.as_ptr(),
                    count + 2,
                    FillModeWinding,
                );
                GdipDeleteBrush(grad.cast());
            }
            let mut pen = null_mut();
            GdipCreatePen1(0xff000000 | c, width * self.s, UnitPixel, &mut pen);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipDrawLines(self.g, pen, pts.as_ptr(), count);
            GdipDeletePen(pen);
        }
    }
    pub fn text(
        &self,
        x: f32,
        y: f32,
        w: f32,
        sz: f32,
        bold: bool,
        c: u32,
        t: &str,
        align: u32,
    ) -> f32 {
        unsafe {
            if t.is_empty() {
                return 0.;
            }
            let s = self.s;
            let face = if t.is_ascii() {
                if bold {
                    w!("Segoe UI Semibold")
                } else {
                    w!("Segoe UI")
                }
            } else {
                w!("Microsoft YaHei UI")
            };
            let key = ((sz * s).round() as i32, bold, t.is_ascii());
            let font = FONTS.with(|cache| {
                let mut fonts = cache.borrow_mut();
                if let Some((_, f)) = fonts.0.iter().find(|(k, _)| *k == key) {
                    return *f;
                }
                let font = CreateFontW(
                    -key.0,
                    0,
                    0,
                    0,
                    if bold { 600 } else { 400 },
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    face,
                );
                if !font.is_null() {
                    if fonts.0.len() >= 64 {
                        let (_, old) = fonts.0.remove(0);
                        DeleteObject(old);
                    }
                    fonts.0.push((key, font));
                }
                font
            });
            let prev = SelectObject(self.h, font);
            SetTextColor(self.h, c.swap_bytes() >> 8);
            let chars: Vec<_> = t.encode_utf16().chain([0]).collect();
            let mut bounds = RECT {
                left: (x * self.sx).round() as i32,
                right: ((x + w) * self.sx).round() as i32,
                top: ((y - sz) * self.sy).round() as i32,
                bottom: ((y + sz) * self.sy).round() as i32,
            };
            let mut size = std::mem::zeroed();
            GetTextExtentPoint32W(self.h, chars.as_ptr(), (chars.len() - 1) as i32, &mut size);
            DrawTextW(
                self.h,
                chars.as_ptr(),
                (chars.len() - 1) as i32,
                &mut bounds,
                DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS | align,
            );
            SelectObject(self.h, prev);
            size.cx as f32 / self.sx
        }
    }
    pub fn label(&self, x: f32, y: f32, w: f32, size: f32, c: u32, t: &str) {
        self.text(x, y, w, size, false, c, t, 0);
    }
    pub fn center(&self, x: f32, y: f32, w: f32, size: f32, c: u32, t: &str) {
        self.text(x, y, w, size, false, c, t, DT_CENTER);
    }
    pub fn right(&self, x: f32, y: f32, w: f32, size: f32, c: u32, t: &str) {
        self.text(x, y, w, size, false, c, t, DT_RIGHT);
    }
    pub fn shadow_strip(&self, x: i32, y: i32, w: i32, h: i32, alpha: u32) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill((alpha.min(255) << 24) | 0x0e3733, &mut brush);
            GdipFillRectangle(self.g, brush.cast(), x as f32, y as f32, w as f32, h as f32);
            GdipDeleteBrush(brush.cast());
        }
    }
    pub fn shade(&self) {
        unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(0x8010211f, &mut b);
            GdipFillRectangle(self.g, b.cast(), 0., 0., 1000. * self.s, 640. * self.s);
            GdipDeleteBrush(b.cast());
        }
    }
    pub fn clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            let s = self.s;
            IntersectClipRect(
                self.h,
                (x * self.sx) as i32,
                (y * self.sy) as i32,
                ((x + w) * self.sx) as i32,
                ((y + h) * self.sy) as i32,
            );
            GdipSetClipRect(self.g, x * s, y * s, w * s, h * s, CombineModeReplace);
        }
    }
    pub fn unclip(&self) {
        unsafe {
            SelectClipRgn(self.h, null_mut());
            GdipResetClip(self.g);
        }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, t: f32, col: u32) {
        unsafe {
            let mut pen = null_mut();
            let s = self.s;
            GdipCreatePen1(0xff000000 | col, t * s, UnitPixel, &mut pen);
            GdipDrawEllipse(
                self.g,
                pen,
                (x - r) * s,
                (y - r) * s,
                r * 2. * s,
                r * 2. * s,
            );
            GdipDeletePen(pen);
        }
    }
    pub fn logo(&self, x: f32, y: f32, size: f32) {
        use windows_sys::Win32::{
            System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
        };
        unsafe {
            let px = (size * self.s).round() as i32;
            let icon = LoadImageW(
                GetModuleHandleW(std::ptr::null()),
                1 as _,
                IMAGE_ICON,
                px,
                px,
                LR_SHARED,
            );
            DrawIconEx(
                self.h,
                (x * self.sx) as i32,
                (y * self.sy) as i32,
                icon,
                px,
                px,
                0,
                null_mut(),
                DI_NORMAL,
            );
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
        }
    }
}

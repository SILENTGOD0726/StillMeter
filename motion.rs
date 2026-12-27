//! Synchronized presentation only while there is motion. No idle poll or timer resolution change.
use crate::{canvas::Canvas, App};
use std::{
    cell::RefCell,
    sync::mpsc::{sync_channel, SyncSender},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmFlush, Gdi::*},
    UI::WindowsAndMessaging::*,
};

pub const FRAME: u32 = WM_APP + 82;
#[derive(Clone, Copy, PartialEq)]
pub struct Route {
    pub tab: usize,
    pub metric: usize,
    pub range: usize,
    pub detail: u8,
}
impl App {
    pub fn route(&self) -> Route {
        let tab = if self.tools_page == crate::tools_view::SENSOR_TAB {
            3
        } else if self.tools_page == crate::tools_view::MEMORY_TAB {
            4
        } else if self.panel.is_some() {
            1
        } else if self.device {
            2
        } else {
            0
        };
        Route {
            tab,
            metric: self.selected,
            range: self.range,
            detail: if self.cpu_detail {
                1 + self.hardware_detail as u8
            } else {
                0
            },
        }
    }
}
// Navigation, pointer feedback and the sampled chart use independent lifetimes.
#[derive(Default)]
pub struct Feedback {
    hover: Option<(usize, Instant)>,
    leave: Option<(usize, Instant, f32)>,
    press: Option<(usize, Instant)>,
    now: Option<Instant>,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Feedback {
    pub fn enter(&mut self, id: usize, now: Instant) {
        self.now = Some(now);
        if let Some((old, _)) = self.hover {
            let value = self.heat(old);
            self.leave = Some((old, now, value));
        }
        self.hover = (id != crate::view::NONE && id != crate::view::PLOT).then_some((id, now));
    }
    pub fn press(&mut self, id: usize, now: Instant) {
        self.press = Some((id, now));
        self.now = Some(now);
    }
    fn age(&self, t: Instant) -> f32 {
        self.now
            .unwrap_or(t)
            .saturating_duration_since(t)
            .as_secs_f32()
    }
    pub fn heat(&self, id: usize) -> f32 {
        if let Some((n, t)) = self.hover {
            if n == id {
                return smooth(self.age(t) / 0.125);
            }
        }
        if let Some((n, t, from)) = self.leave {
            if n == id {
                return from * (1. - smooth(self.age(t) / 0.14));
            }
        }
        0.
    }
    pub fn down(&self, id: usize) -> f32 {
        if let Some((n, t)) = self.press {
            if n == id {
                let x = self.age(t);
                return if x < 0.064 {
                    smooth(x / 0.064)
                } else {
                    1. - smooth((x - 0.064) / 0.156)
                };
            }
        }
        0.
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        self.now = Some(now);
        if self.press.is_some_and(|(_, t)| self.age(t) >= 0.22) {
            self.press = None;
        }
        if self.leave.is_some_and(|(_, t, _)| self.age(t) >= 0.14) {
            self.leave = None;
        }
        self.active()
    }
    fn active(&self) -> bool {
        self.press.is_some()
            || self.leave.is_some()
            || self.hover.is_some_and(|(_, t)| self.age(t) < 0.125)
    }
}

#[derive(Default)]
pub struct Motion {
    start: Option<Instant>,
    last_presented: Option<Instant>,
    prev: [f32; 3],
    pub offset: [f32; 3],
    pub opacity: u8,
    pub range_only: bool,
    metric_only: bool,
    direction: i32,
    modal: bool,
    opening: bool,
    bounds: [i32; 4],
    block_until: Option<Instant>,
    duration: f32,
    pub progress: f32,
    span_from: f64,
    pub capture: bool,
}
impl Motion {
    // Closing removes the dialog from hit testing before its pixels disappear.
    // Use wall time, not the animation clock, which can stretch after a slow paint.
    pub fn blocks_input(&self, x: i32, y: i32) -> bool {
        let [left, top, width, height] = self.bounds;
        self.modal
            && !self.opening
            && self.start.is_some()
            && self.block_until.is_some_and(|end| Instant::now() < end)
            && (left..left + width).contains(&x)
            && (top..top + height).contains(&y)
    }
    pub fn overlay(&mut self, opening: bool, bounds: [i32; 4], now: Instant) {
        let duration = Duration::from_millis(if opening { 200 } else { 160 });
        *self = Self {
            start: Some(now),
            modal: true,
            opening,
            bounds,
            duration: duration.as_secs_f32(),
            block_until: (!opening).then(|| now + duration),
            capture: true,
            opacity: 255,
            ..Self::default()
        };
    }
    pub fn span(&self, range: usize) -> f64 {
        self.fitted_span(range, f64::INFINITY)
    }
    pub fn fitted_span(&self, range: usize, available: f64) -> f64 {
        let target = (crate::view::RANGES[range] as f64).min(available);
        if self.range_only {
            let start = self.span_from.min(available);
            start * (target / start).powf(self.progress as f64)
        } else {
            target
        }
    }
    pub fn begin(&mut self, before: Route, after: Route, now: Instant) {
        if before == after {
            return;
        }
        self.tick(now);
        self.span_from = self.span(before.range);
        self.modal = false;
        self.metric_only = before.tab == 0 && after.tab == 0 && before.metric != after.metric;
        self.range_only = before.tab == 0 && after.tab == 0 && before.metric == after.metric;
        self.direction = if (after.tab, after.detail, after.metric)
            > (before.tab, before.detail, before.metric)
        {
            1
        } else {
            -1
        };
        self.duration = if self.range_only {
            0.30
        } else if self.metric_only {
            0.275
        } else {
            0.31
        };
        self.progress = 0.;
        let d = [
            (before.tab as f32 - after.tab as f32) * 98.,
            (before.metric as f32 - after.metric as f32) * 81.,
            (before.range as f32 - after.range as f32) * 74.,
        ];
        for (offset, delta) in self.offset.iter_mut().zip(d) {
            *offset += delta;
        }
        if before.tab != 0 || after.tab != 0 {
            self.offset[1] = 0.;
        }
        self.prev = self.offset;
        self.start = Some(now);
        self.last_presented = None;
        self.opacity = 255;
        self.capture = !self.range_only;
    }
    pub fn present(&mut self, now: Instant) -> bool {
        let Some(start) = self.start else {
            return false;
        };
        // Skip time spent preparing the first surface, then bound missed refreshes.
        let last = self.last_presented.replace(now);
        let gap = now.saturating_duration_since(last.unwrap_or(start));
        let budget = if last.is_some() {
            Duration::from_millis(32)
        } else {
            Duration::ZERO
        };
        self.start = Some(start + gap.saturating_sub(budget));
        self.tick(now)
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.start else {
            return false;
        };
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let t = (elapsed / self.duration).min(1.);
        if t >= 1. {
            *self = Self::default();
            return false;
        }
        // Critically damped step response. Normalize the tail so the final pixel settles exactly.
        let f = |x: f32| (1. + 8. * x) * (-8. * x).exp();
        let weight = (f(t) - f(1.)) / (1. - f(1.));
        self.offset = self.prev.map(|x| x * weight);
        // Fast initial response, then ease into a precise stop without overshooting a row.
        self.progress = if self.modal {
            smooth(t)
        } else {
            1. - (1. - t).powi(4) * (1. + 3. * t)
        };
        self.opacity = (255. * (1. - self.progress)).round() as u8;
        true
    }
}

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    w: i32,
    h: i32,
}
impl Surface {
    unsafe fn new(reference: HDC, w: i32, h: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(reference);
        if dc.is_null() {
            return None;
        }
        let bmp = CreateCompatibleBitmap(reference, w, h);
        if bmp.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp);
        if old.is_null() {
            DeleteObject(bmp);
            DeleteDC(dc);
            return None;
        }
        Some(Self { dc, bmp, old, w, h })
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
#[derive(Default)]
struct Renderer {
    tween: Option<(Instant, Surface)>,
    front: Option<Surface>,
    prior: Option<Surface>,
    target: Option<Surface>,
    clock: Option<SyncSender<usize>>,
    pending: bool,
    chart: Option<(Instant, i32)>,
    chart_frame: bool,
}
thread_local! {static RENDER:RefCell<Renderer>=RefCell::new(Renderer::default());}

pub fn dispose() {
    RENDER.with(|r| *r.borrow_mut() = Renderer::default());
}
pub fn ready() {
    RENDER.with(|r| r.borrow_mut().pending = false);
}
pub fn pace(hwnd: HWND) {
    RENDER.with(|state| {
        let mut r = state.borrow_mut();
        if r.pending {
            return;
        }
        if r.clock.is_none() {
            let (tx, rx) = sync_channel::<usize>(1);
            if std::thread::Builder::new()
                .name("presentation".into())
                .spawn(move || {
                    while let Ok(target) = rx.recv() {
                        let start = Instant::now();
                        unsafe {
                            if DwmFlush() < 0 || start.elapsed() < Duration::from_millis(2) {
                                std::thread::sleep(Duration::from_millis(8));
                            }
                            if PostMessageW(target as HWND, FRAME, 0, 0) == 0 {
                                break;
                            }
                        }
                    }
                })
                .is_ok()
            {
                r.clock = Some(tx);
            }
        }
        r.pending = r
            .clock
            .as_ref()
            .is_some_and(|tx| tx.try_send(hwnd as usize).is_ok());
        if !r.pending {
            unsafe {
                SetTimer(hwnd, 2, 16, None);
            }
        }
    });
}
// Advance the plot from the previous timestamp without synthesizing sensor values.
// Only the chart rectangle is copied during the short reveal. The chart remains
// fixed while inspecting points or when the effective animation preference is off.
fn chart_shift(a: &App) -> Option<i32> {
    if !a.animate
        || a.mini
        || a.drawer()
        || a.docked
        || a.paused
        || a.route().tab != 0
        || a.motion.start.is_some()
        || a.feedback.active()
        || a.pin.is_some()
        || a.hover == crate::view::PLOT
        || a.dialog.is_some()
        || a.settings.is_some()
        || a.welcome.is_some()
        || a.data.len() < 3
    {
        return None;
    }
    let span = Duration::from_secs(crate::view::RANGES[a.range]);
    let first = a.data.front()?.tick;
    let new = a.data.back()?;
    // When the visible range is growing the scale changes too. Only translate
    // a chart whose old and new endpoints both had a full, fixed time axis.
    if new.tick.saturating_duration_since(first) < span {
        return None;
    }
    // Fast sources may produce several samples per visible refresh. Check the
    // entire displayed interval, including an adapter switch and back.
    for old in a.data.iter().rev() {
        if old.gap
            || !old.value(a.selected).is_finite()
            || (a.selected == 4 && !old.same_gpu_source(new))
        {
            return None;
        }
        if old.tick <= a.refresh {
            if old.tick.saturating_duration_since(first) < span {
                return None;
            }
            let elapsed = new.tick.saturating_duration_since(old.tick).as_secs_f64();
            let width = f64::from(crate::review::WIDTH * a.axes().0);
            let shift = (elapsed * width / span.as_secs_f64()).round() as i32;
            // Very large steps reveal an empty strip instead of smooth motion.
            return (1..60).contains(&shift).then_some(shift);
        }
    }
    None
}
pub fn next_sample(a: &App) {
    let shift = chart_shift(a);
    RENDER.with(|r| {
        let mut r = r.borrow_mut();
        r.chart = shift.map(|dx| (Instant::now(), dx));
        r.chart_frame = false;
    });
}
pub fn frame_region(a: &App) -> Option<RECT> {
    RENDER.with(|cell| {
        let mut r = cell.borrow_mut();
        if a.motion.start.is_some()
            || a.feedback.active()
            || a.route().tab != 0
            || a.mini
            || a.drawer()
            || a.docked
            || !a.animate
            || a.paused
            || a.settings.is_some()
            || a.dialog.is_some()
            || a.pin.is_some()
            || a.hover == crate::view::PLOT
        {
            r.chart = None;
        }
        r.chart?;
        r.chart_frame = true;
        let px = |x: f32| (x * a.axes().0).round() as i32;
        let py = |y: f32| (y * a.axes().1).round() as i32;
        Some(RECT {
            left: px(278.),
            top: py(280.),
            right: px(905.),
            bottom: py(500.),
        })
    })
}
pub fn chart_active() -> bool {
    RENDER.with(|r| r.borrow().chart.is_some())
}

pub unsafe fn paint(dc: HDC, w: i32, h: i32, a: &mut App) {
    RENDER.with(|state| {
        let mut r = state.borrow_mut();
        let r = &mut *r;
        if let Some(fx) = a.window_fx {
            r.chart = None;
            r.chart_frame = false;
            if !r
                .tween
                .as_ref()
                .is_some_and(|(start, _)| *start == fx.start)
            {
                let (tw, th) = a.size();
                r.tween = Surface::new(dc, tw, th).map(|s| {
                    a.draw(&Canvas::layout(s.dc, a));
                    (fx.start, s)
                });
            }
            if let Some((_, dst)) = &r.tween {
                use crate::window_fx::Kind;
                let stretch = |s: &Surface, ww: i32, hh: i32| {
                    SetStretchBltMode(dc, HALFTONE);
                    SetBrushOrgEx(dc, 0, 0, std::ptr::null_mut());
                    StretchBlt(dc, 0, 0, ww, hh, s.dc, 0, 0, s.w, s.h, SRCCOPY);
                };
                if fx.kind == Kind::Reveal {
                    BitBlt(dc, 0, 0, w, h, dst.dc, 0, 0, SRCCOPY);
                    if let Some(old) = &r.front {
                        AlphaBlend(
                            dc,
                            0,
                            0,
                            old.w,
                            old.h,
                            old.dc,
                            0,
                            0,
                            old.w,
                            old.h,
                            BLENDFUNCTION {
                                BlendOp: 0,
                                BlendFlags: 0,
                                SourceConstantAlpha: ((1. - smooth(fx.progress * 2.)) * 255.) as u8,
                                AlphaFormat: 0,
                            },
                        );
                    }
                    return;
                }
                if matches!(fx.kind, Kind::Dock | Kind::Undock) {
                    if let Some(old) = &r.front {
                        // Keep the two layouts at their native aspect ratios as the frame narrows.
                        let paint_fit = |s: &Surface, alpha: u8| {
                            let scale = (w as f32 / s.w as f32).max(h as f32 / s.h as f32);
                            let dw = (s.w as f32 * scale).ceil() as i32;
                            let dh = (s.h as f32 * scale).ceil() as i32;
                            AlphaBlend(
                                dc,
                                (w - dw) / 2,
                                0,
                                dw,
                                dh,
                                s.dc,
                                0,
                                0,
                                s.w,
                                s.h,
                                BLENDFUNCTION {
                                    BlendOp: 0,
                                    BlendFlags: 0,
                                    SourceConstantAlpha: alpha,
                                    AlphaFormat: 0,
                                },
                            );
                        };
                        let alpha = (255. * smooth((fx.progress - 0.34) / 0.32)) as u8;
                        if alpha < 255 {
                            paint_fit(old, 255);
                        }
                        if alpha > 0 {
                            paint_fit(dst, alpha);
                        }
                        return;
                    }
                }
                if matches!(fx.kind, Kind::Compact | Kind::Expand) {
                    if let Some(src) = &r.front {
                        let (big, small, amount) = if fx.kind == Kind::Compact {
                            (src, dst, fx.progress)
                        } else {
                            (dst, src, 1. - fx.progress)
                        };
                        // Preserve the aspect ratio of the dashboard and reveal the compact
                        // strip only near its resting size. No stretching text into a new shape.
                        stretch(big, w, (big.h * w / big.w).max(h));
                        let opacity = (255. * smooth((amount - 0.62) / 0.38)).round() as u8;
                        if opacity != 0 {
                            let hh = (small.h * w / small.w).min(h);
                            AlphaBlend(
                                dc,
                                0,
                                0,
                                w,
                                hh,
                                small.dc,
                                0,
                                0,
                                small.w,
                                small.h,
                                BLENDFUNCTION {
                                    BlendOp: 0,
                                    BlendFlags: 0,
                                    SourceConstantAlpha: opacity,
                                    AlphaFormat: 0,
                                },
                            );
                        }
                        return;
                    }
                }
                stretch(dst, w, h);
                return;
            }
        }
        r.tween = None;
        if !r.front.as_ref().is_some_and(|x| x.w == w && x.h == h) {
            r.front = Surface::new(dc, w, h);
            r.chart = None;
            r.prior = None;
            r.target = None;
            a.motion = Motion::default();
        }
        let Some(front) = r.front.as_ref() else {
            a.draw(&Canvas::layout(dc, a));
            return;
        };
        if a.motion.start.is_some()
            || a.feedback.active()
            || a.pin.is_some()
            || a.hover == crate::view::PLOT
            || a.paused
            || !a.animate
            || a.mini
            || a.drawer()
            || a.docked
            || a.settings.is_some()
            || a.dialog.is_some()
            || a.welcome.is_some()
            || a.route().tab != 0
        {
            r.chart = None;
        }
        let chart_only = std::mem::take(&mut r.chart_frame) && r.chart.is_some();
        let (sx, sy) = a.axes();
        let px = |n: f32| (n * sx).round() as i32;
        let py = |n: f32| (n * sy).round() as i32;
        let (x, y) = if a.motion.modal {
            (0, 0)
        } else {
            (px(234.), py(72.))
        };
        let width = w - x;
        let height = if a.motion.modal { h } else { py(568.) - y };
        if a.motion.capture {
            a.motion.capture = false;
            r.target = None;
            r.prior = Surface::new(dc, width, height);
            if let Some(p) = &r.prior {
                BitBlt(p.dc, 0, 0, width, height, front.dc, x, y, SRCCOPY);
            }
        }
        let snapshot = a.motion.start.is_some() && !a.motion.range_only;
        if !snapshot {
            r.target = None;
            r.prior = None;
        }
        if !chart_only {
            if let Some(dst) = &r.target {
                BitBlt(front.dc, 0, 0, w, h, dst.dc, 0, 0, SRCCOPY);
                if !a.motion.modal {
                    let canvas = Canvas::layout(front.dc, a);
                    a.moving_controls(&canvas);
                }
            } else {
                a.draw(&Canvas::layout(front.dc, a));
                if snapshot {
                    r.target = Surface::new(dc, w, h);
                    if let Some(dst) = &r.target {
                        BitBlt(dst.dc, 0, 0, w, h, front.dc, 0, 0, SRCCOPY);
                    }
                }
            }
            if let (Some(old), Some(new)) = (&r.prior, &r.target) {
                if a.motion.modal {
                    let (base, layer, t) = if a.motion.opening {
                        (old.dc, new.dc, a.motion.progress)
                    } else {
                        (new.dc, old.dc, 1. - a.motion.progress)
                    };
                    BitBlt(front.dc, 0, 0, w, h, base, 0, 0, SRCCOPY);
                    {
                        let c = Canvas::new(front.dc, 1.);
                        c.shadow_strip(0, 0, w, h, (128. * t) as u32);
                    }
                    let [x0, y0, w0, h0] = a.motion.bounds;
                    let (l, top, bw, bh) =
                        (px(x0 as f32), py(y0 as f32), px(w0 as f32), py(h0 as f32));
                    let scale = 0.90 + 0.10 * t;
                    let dw = (bw as f32 * scale).round() as i32;
                    let dh = (bh as f32 * scale).round() as i32;
                    let lift = (11. * a.scale * (1. - t)).round() as i32;
                    AlphaBlend(
                        front.dc,
                        l + (bw - dw) / 2,
                        top + (bh - dh) / 2 + lift,
                        dw,
                        dh,
                        layer,
                        l,
                        top,
                        bw,
                        bh,
                        BLENDFUNCTION {
                            BlendOp: 0,
                            BlendFlags: 0,
                            SourceConstantAlpha: (255. * (t * 1.35).min(1.)) as u8,
                            AlphaFormat: 0,
                        },
                    );
                } else {
                    // Keep the window chrome still. The outgoing page moves more slowly
                    // under the incoming sheet. The old and new labels never overlap.
                    let vertical = a.motion.metric_only;
                    let dir = a.motion.direction;
                    let p = a.motion.progress;
                    let draw_strip = |sx: i32, sy: i32, bw: i32, bh: i32| {
                        let len = if vertical { bh } else { bw };
                        let reveal = ((len as f32) * p).round() as i32;
                        let remain = len - reveal;
                        let copy = |src: HDC, to: i32, from: i32, n: i32, ox: i32, oy: i32| {
                            if n <= 0 {
                                return;
                            }
                            let (dx, dy, fx, fy, cw, ch) = if vertical {
                                (0, to, 0, from, bw, n)
                            } else {
                                (to, 0, from, 0, n, bh)
                            };
                            BitBlt(
                                front.dc,
                                sx + dx,
                                sy + dy,
                                cw,
                                ch,
                                src,
                                sx - ox + fx,
                                sy - oy + fy,
                                SRCCOPY,
                            );
                        };
                        let retreat = (reveal as f32 * 0.46).round() as i32;
                        if dir > 0 {
                            copy(old.dc, 0, retreat, remain, x, y);
                            copy(new.dc, remain, 0, reveal, 0, 0);
                        } else {
                            copy(old.dc, reveal, reveal - retreat, remain, x, y);
                            copy(new.dc, 0, remain, reveal, 0, 0);
                        }
                    };
                    draw_strip(x, y, width, height);
                    let len = if vertical { height } else { width };
                    let reveal = (len as f32 * p).round() as i32;
                    let edge = if dir > 0 { len - reveal } else { reveal };
                    let softness = px(14.).max(1);
                    if reveal > 0 && reveal < len {
                        let c = Canvas::new(front.dc, 1.);
                        for j in 0..softness.min(len - reveal) {
                            let offset = if dir > 0 { edge - 1 - j } else { edge + j };
                            let (dx, dy, w, h) = if vertical {
                                (0, offset, width, 1)
                            } else {
                                (offset, 0, 1, height)
                            };
                            let strength = (1. - j as f32 / softness as f32).powi(2);
                            let falloff =
                                (reveal.min(len - reveal) as f32 / softness as f32).min(1.);
                            c.shadow_strip(x + dx, y + dy, w, h, (32. * strength * falloff) as u32);
                        }
                    }
                }
            }
        }
        if !chart_only {
            BitBlt(dc, 0, 0, w, h, front.dc, 0, 0, SRCCOPY);
        }
        if let Some((start, dx)) = r.chart {
            // Long ranges often move only one or two physical pixels. Avoid
            // spending a full 170 ms redrawing the same integer position.
            let duration = (dx as f32 * 0.020).clamp(0.034, 0.170);
            let t = (start.elapsed().as_secs_f32() / duration).min(1.);
            let offset = (dx as f32 * (1. - t) * (1. - t) * (1. + 2. * t)).round() as i32;
            let px = |x: f32| (x * a.axes().0).round() as i32;
            let py = |y: f32| (y * a.axes().1).round() as i32;
            let (l, top, right, bottom) = (px(278.), py(280.), px(905.), py(500.));
            if offset > 0 {
                // Reveal only the actual range, never duplicate the leftmost samples.
                BitBlt(
                    dc,
                    l,
                    top,
                    offset,
                    bottom - top,
                    front.dc,
                    l - offset,
                    top,
                    SRCCOPY,
                );
                BitBlt(
                    dc,
                    l + offset,
                    top,
                    right - l - offset,
                    bottom - top,
                    front.dc,
                    l,
                    top,
                    SRCCOPY,
                );
            } else {
                BitBlt(
                    dc,
                    l,
                    top,
                    right - l,
                    bottom - top,
                    front.dc,
                    l,
                    top,
                    SRCCOPY,
                );
                r.chart = None;
            }
        }
        #[cfg(test)]
        crate::checks::record_frame(front.dc, front.bmp, w, h);
    });
}
#[test]
fn slow_first_paint_preserves_page_and_overlay_motion() {
    let mut m = Motion::default();
    let a = Route {
        tab: 0,
        metric: 0,
        range: 0,
        detail: 0,
    };
    let t = Instant::now();
    for modal in [false, true] {
        if modal {
            m.overlay(true, [0, 0, 300, 200], t);
        } else {
            m.begin(a, Route { tab: 1, ..a }, t);
        }
        let first = t + Duration::from_millis(480);
        assert!(m.present(first));
        assert_eq!(m.progress, 0.);
        assert!(m.present(first + Duration::from_millis(390)));
        assert!(m.progress > 0. && m.progress < 0.5);
        for i in 1..=25 {
            m.present(first + Duration::from_millis(390 + i * 16));
        }
        assert!(m.start.is_none());
    }
}
#[test]
fn continuity_and_settle() {
    let mut m = Motion::default();
    let a = Route {
        tab: 0,
        metric: 0,
        range: 0,
        detail: 0,
    };
    let b = Route { metric: 4, ..a };
    let t = Instant::now();
    m.begin(a, b, t);
    assert_eq!(m.offset[1], -324.);
    let mid = t + Duration::from_millis(80);
    assert!(m.tick(mid));
    let rendered = 324. + m.offset[1];
    assert!(rendered > 0. && rendered < 324.);
    m.begin(b, a, mid);
    assert!((m.offset[1] - rendered).abs() < 0.01);
    assert!(!m.tick(t + Duration::from_millis(500)));
    assert_eq!(m.offset, [0.; 3]);
    assert_eq!(m.opacity, 0);
}

#[test]
fn range_zoom_follows_samples_and_reverses_without_jumping() {
    let mut m = Motion::default();
    let a = Route {
        tab: 0,
        detail: 0,
        range: 0,
        metric: 0,
    };
    let b = Route { range: 2, ..a };
    let t = Instant::now();
    m.begin(a, b, t);
    assert_eq!(m.span(2), 60.);
    let mid = t + Duration::from_millis(92);
    m.tick(mid);
    let span = m.span(2);
    assert!((60.0..900.0).contains(&span));
    m.begin(b, a, mid);
    assert!((m.span(0) - span).abs() < 0.0001);
    assert!(!m.tick(mid + Duration::from_millis(350)));
    assert_eq!(m.span(0), 60.);
}

#[test]
fn feedback_settles_without_idle_frames() {
    let mut f = Feedback::default();
    let t = Instant::now();
    f.enter(3, t);
    f.press(3, t);
    assert!(f.tick(t + Duration::from_millis(64)));
    assert!(f.down(3) > 0.99 && f.heat(3) > 0.4);
    assert!(!f.tick(t + Duration::from_millis(250)));
    assert_eq!(f.down(3), 0.);
    assert_eq!(f.heat(3), 1.);
    f.enter(crate::view::NONE, t + Duration::from_millis(270));
    assert!(f.tick(t + Duration::from_millis(300)));
    assert!(!f.tick(t + Duration::from_millis(480)));
    assert_eq!(f.heat(3), 0.);
}

#[test]
fn closing_overlay_blocks_only_its_own_visible_area_and_expires_even_without_paint() {
    let mut m = Motion::default();
    let bounds = [154, 66, 692, 508];
    m.overlay(true, bounds, Instant::now());
    assert!(!m.blocks_input(755, 115));
    m.overlay(false, bounds, Instant::now());
    assert!(m.blocks_input(755, 115));
    assert!(m.blocks_input(154, 66));
    assert!(m.blocks_input(845, 573));
    assert!(!m.blocks_input(846, 573));
    assert!(!m.blocks_input(845, 574));
    assert!(!m.blocks_input(960, 35));
    m.overlay(false, bounds, Instant::now() - Duration::from_millis(180));
    assert!(!m.blocks_input(755, 115));
    assert!(m.present(Instant::now()));
    assert!(!m.blocks_input(755, 115));
}

#[test]
fn chart_shift_tracks_full_ranges_and_rejects_missing_segments() {
    let mut a = App::new();
    a.animate = true;
    a.scale = 1.5;
    a.selected = 1;
    let mut s = a.data.pop_back().unwrap();
    let base = s.tick;
    s.total = 100.;
    s.used = 20.;
    s.gap = false;
    s.gpu_enabled = true;
    s.gpu_windows = true;
    s.gpu = 0.;
    for ms in [0, 900000, 900500, 901000] {
        s.tick = base + Duration::from_millis(ms);
        a.data.push_back(s.clone());
    }
    a.refresh = a.data[1].tick;
    for (range, pixels) in [(0, 16), (1, 3), (2, 1)] {
        a.range = range;
        assert_eq!(chart_shift(&a), Some(pixels));
    }
    a.data[0].tick += Duration::from_millis(200);
    assert_eq!(chart_shift(&a), None);
    a.data[0].tick += Duration::from_secs(2);
    assert_eq!(chart_shift(&a), None);
    a.range = 1;
    a.data[2].gap = true;
    assert_eq!(chart_shift(&a), None);
    a.data[2].gap = false;
    a.selected = 4;
    assert_eq!(chart_shift(&a), Some(3));
    a.data[2].gpu_windows = false;
    assert_eq!(chart_shift(&a), None);
    a.data[2].gpu_windows = true;
    a.data[2].gpu = f64::NAN;
    assert_eq!(chart_shift(&a), None);
    a.selected = 1;
    a.range = 2;
    a.scale = 1.;
    a.refresh = a.data[2].tick;
    assert_eq!(chart_shift(&a), None);
}

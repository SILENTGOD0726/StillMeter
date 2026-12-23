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
#[derive(Default)]
pub struct Motion {
    start: Option<Instant>,
    prev: [f32; 3],
    pub offset: [f32; 3],
    pub opacity: u8,
    pub range_only: bool,
    metric_only: bool,
    pub capture: bool,
}
impl Motion {
    pub fn begin(&mut self, before: Route, after: Route, now: Instant) {
        if before == after {
            return;
        }
        self.tick(now);
        self.metric_only = before.tab == 0 && after.tab == 0 && before.metric != after.metric;
        self.range_only = before.tab == 0 && after.tab == 0 && before.metric == after.metric;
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
        self.opacity = 255;
        self.capture = true;
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.start else {
            return false;
        };
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let t = (elapsed / if self.range_only { 0.17 } else { 0.20 }).min(1.);
        if t >= 1. {
            *self = Self::default();
            return false;
        }
        // Critically damped step response. Normalize the tail so the final pixel settles exactly.
        let f = |x: f32| (1. + 8. * x) * (-8. * x).exp();
        let weight = (f(t) - f(1.)) / (1. - f(1.));
        self.offset = self.prev.map(|x| x * weight);
        let u = (elapsed / 0.165).min(1.);
        self.opacity = (255. * (1. - u) * (1. - u) * (1. + 2. * u)).round() as u8;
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
// fixed when inspecting points or when the user has disabled system animations.
pub fn next_sample(a: &App) {
    let mut shift = 0;
    if a.animate
        && !a.mini
        && !a.docked
        && !a.paused
        && a.route().tab == 0
        && a.range == 0
        && a.interval >= 500
        && a.interval <= 2000
        && a.motion.start.is_none()
        && a.hover != crate::view::PLOT
        && a.dialog.is_none()
        && a.settings.is_none()
        && a.welcome.is_none()
        && a.data.len() > 2
    {
        let new = a.data.back().unwrap();
        let old = &a.data[a.data.len() - 2];
        if !new.gap && new.value(a.selected).is_finite() && old.value(a.selected).is_finite() {
            shift = (new.tick.saturating_duration_since(old.tick).as_secs_f32() * 620. * a.scale
                / 60.)
                .round() as i32;
        }
    }
    RENDER.with(|r| {
        let mut r = r.borrow_mut();
        r.chart = (shift >= 3 && shift < 60).then(|| (Instant::now(), shift));
        r.chart_frame = false;
    });
}
pub fn frame_region(a: &App) -> Option<RECT> {
    RENDER.with(|cell| {
        let mut r = cell.borrow_mut();
        if a.motion.start.is_some()
            || a.route().tab != 0
            || a.mini
            || a.docked
            || !a.animate
            || a.paused
            || a.settings.is_some()
            || a.dialog.is_some()
            || a.hover == crate::view::PLOT
        {
            r.chart = None;
        }
        r.chart?;
        r.chart_frame = true;
        let px = |x: f32| (x * a.scale).round() as i32;
        Some(RECT {
            left: px(278.),
            top: px(280.),
            right: px(905.),
            bottom: px(500.),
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
        if !r.front.as_ref().is_some_and(|x| x.w == w && x.h == h) {
            r.front = Surface::new(dc, w, h);
            r.chart = None;
            r.prior = None;
            r.target = None;
            a.motion = Motion::default();
        }
        let Some(front) = r.front.as_ref() else {
            a.draw(&Canvas::new(dc, a.scale));
            return;
        };
        if a.motion.start.is_some()
            || a.hover == crate::view::PLOT
            || a.paused
            || !a.animate
            || a.mini
            || a.docked
            || a.settings.is_some()
            || a.dialog.is_some()
            || a.welcome.is_some()
            || a.route().tab != 0
        {
            r.chart = None;
        }
        let chart_only = std::mem::take(&mut r.chart_frame) && r.chart.is_some();
        let x = (234. * a.scale).round() as i32;
        let y = ((if a.motion.range_only { 269. } else { 72. }) * a.scale).round() as i32;
        let width = w - x;
        let height = (568. * a.scale).round() as i32 - y;
        if a.motion.capture {
            a.motion.capture = false;
            r.target = None;
            r.prior = Surface::new(dc, width, height);
            if let Some(p) = &r.prior {
                BitBlt(p.dc, 0, 0, width, height, front.dc, x, y, SRCCOPY);
            }
        }
        if a.motion.start.is_none()
            || a.dialog.is_some()
            || a.settings.is_some()
            || a.mini
            || a.docked
        {
            r.target = None;
        }
        if chart_only { /* use the cached chart */
        } else if let Some(dst) = &r.target {
            BitBlt(front.dc, 0, 0, w, h, dst.dc, 0, 0, SRCCOPY);
            let canvas = Canvas::new(front.dc, a.scale);
            a.moving_controls(&canvas);
        } else {
            {
                let c = Canvas::new(front.dc, a.scale);
                a.draw(&c);
            }
            if a.motion.start.is_some() {
                r.target = Surface::new(dc, w, h);
                if let Some(dst) = &r.target {
                    BitBlt(dst.dc, 0, 0, w, h, front.dc, 0, 0, SRCCOPY);
                }
            }
        }
        // Fade through the paper, never superimpose two numbers or different axes.
        if a.motion.opacity != 0 {
            if let (Some(old), Some(new)) = (&r.prior, &r.target) {
                let phase = 1. - a.motion.opacity as f32 / 255.;
                let outgoing = phase < 0.26;
                let amount = if outgoing {
                    1. - phase / 0.26
                } else {
                    (phase - 0.26) / 0.74
                };
                let dy = ((1. - amount) * a.scale * if outgoing { -5. } else { 9. }).round() as i32;
                // Maintain contrast at the hand-off to prevent a white flash.
                let opacity = (255. * (0.42 + 0.58 * amount.clamp(0., 1.))).round() as u8;
                let blend = BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: opacity,
                    AlphaFormat: 0,
                };
                let src = if outgoing { old.dc } else { new.dc };
                let (sx, sy) = if outgoing { (0, 0) } else { (x, y) };
                {
                    let c = Canvas::new(front.dc, 1.);
                    c.rect(
                        x as f32,
                        y as f32,
                        width as f32,
                        height as f32,
                        0.,
                        crate::view::BG,
                    );
                }
                AlphaBlend(
                    front.dc,
                    x,
                    y + dy.max(0),
                    width,
                    height - dy.abs(),
                    src,
                    sx,
                    sy + (-dy).max(0),
                    width,
                    height - dy.abs(),
                    blend,
                );
                if a.motion.metric_only {
                    let px = |n: f32| (n * a.scale).round() as i32;
                    BitBlt(
                        front.dc,
                        px(730.),
                        px(85.),
                        px(242.),
                        px(65.),
                        new.dc,
                        px(730.),
                        px(85.),
                        SRCCOPY,
                    );
                }
            }
        } else {
            r.prior = None;
        }
        if !chart_only {
            BitBlt(dc, 0, 0, w, h, front.dc, 0, 0, SRCCOPY);
        }
        if let Some((start, dx)) = r.chart {
            let t = (start.elapsed().as_secs_f32() / 0.170).min(1.);
            let offset = (dx as f32 * (1. - t) * (1. - t) * (1. + 2. * t)).round() as i32;
            let px = |x: f32| (x * a.scale).round() as i32;
            let (l, top, right, bottom) = (px(278.), px(280.), px(905.), px(500.));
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

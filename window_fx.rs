//! Independent drawer edges and short-lived presentation snapshots.
use super::*;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge(i32, i32);

impl Edge {
    pub fn hit(x: i32, y: i32, w: i32, h: i32, dpi: f32) -> Option<Self> {
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        let band = (8. * dpi).ceil() as i32;
        let corner = (19. * dpi).ceil() as i32;
        let near_corner = (x < corner || x >= w - corner) && (y < corner || y >= h - corner);
        let n = if near_corner { corner } else { band };
        let dir = |p: i32, len: i32| {
            if p < n {
                -1
            } else if p >= len - n {
                1
            } else {
                0
            }
        };
        let edge = Self(dir(x, w), dir(y, h));
        (edge != Self(0, 0)).then_some(edge)
    }
    pub fn cursor(self) -> *const u16 {
        match self {
            Self(0, _) => IDC_SIZENS,
            Self(_, 0) => IDC_SIZEWE,
            Self(x, y) if x == y => IDC_SIZENWSE,
            _ => IDC_SIZENESW,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Drag {
    edge: Edge,
    origin: POINT,
    rect: RECT,
    work: RECT,
    scale: f32,
}
pub unsafe fn pointer_edge(hwnd: HWND) -> Option<Edge> {
    let dpi = app(|a| {
        (!a.mini && !a.docked && a.overlay_bounds().is_none() && a.window_fx.is_none())
            .then_some(a.dpi)
    })?;
    let mut p = zeroed();
    let mut r = zeroed();
    if GetCursorPos(&mut p) == 0 || GetWindowRect(hwnd, &mut r) == 0 {
        return None;
    }
    Edge::hit(
        p.x - r.left,
        p.y - r.top,
        r.right - r.left,
        r.bottom - r.top,
        dpi,
    )
}
impl Drag {
    pub unsafe fn begin(hwnd: HWND, edge: Edge, lp: LPARAM) {
        let mut origin = POINT {
            x: lp as i16 as i32,
            y: (lp >> 16) as i16 as i32,
        };
        let mut rect = zeroed();
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if ClientToScreen(hwnd, &mut origin) == 0
            || GetWindowRect(hwnd, &mut rect) == 0
            || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0
        {
            return;
        }
        app(|a| {
            a.hover = NONE;
            a.motion = Default::default();
            a.feedback = Default::default();
            a.sizing = Some(Self {
                edge,
                origin,
                rect,
                work: info.rcWork,
                scale: a.scale,
            });
        });
        SetCapture(hwnd);
    }
    fn rect_at(&self, p: POINT) -> RECT {
        let Self {
            edge: Edge(x, y),
            origin,
            rect: r,
            work,
            scale,
        } = *self;
        let axis =
            |dir: i32, a: i32, b: i32, delta: i32, limits: (i32, i32), full: i32, min: i32| {
                if dir == 0 {
                    return (a, b);
                }
                let room = if dir < 0 { b - limits.0 } else { limits.1 - a };
                let max = (full as f32 * scale).round() as i32;
                let min = (min as f32 * scale).round() as i32;
                let limit = room.max(b - a).min(max).max(min);
                let requested = (b - a + dir * delta).clamp(min, limit);
                let length = if max - requested <= (9. * scale) as i32 && limit >= max {
                    max
                } else {
                    requested
                };
                if dir < 0 {
                    (b - length, b)
                } else {
                    (a, a + length)
                }
            };
        let (left, right) = axis(
            x,
            r.left,
            r.right,
            p.x - origin.x,
            (work.left, work.right),
            W,
            DRAWER_W,
        );
        let (top, bottom) = axis(
            y,
            r.top,
            r.bottom,
            p.y - origin.y,
            (work.top, work.bottom),
            H,
            DRAWER_H,
        );
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    pub unsafe fn update(self, hwnd: HWND, lp: LPARAM) {
        let mut p = POINT {
            x: lp as i16 as i32,
            y: (lp >> 16) as i16 as i32,
        };
        if ClientToScreen(hwnd, &mut p) == 0 {
            return;
        }
        let r = self.rect_at(p);
        let changed = app(|a| {
            let size = (r.right - r.left, r.bottom - r.top);
            if a.size() == size {
                return false;
            }
            a.extent = (size.0 as f32 / a.scale, size.1 as f32 / a.scale);
            true
        });
        if !changed {
            return;
        }
        SetWindowPos(
            hwnd,
            null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS,
        );
        InvalidateRect(hwnd, null(), 0);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Open,
    Close,
    Compact,
    Reveal,
    Expand,
}
#[derive(Clone, Copy)]
pub struct Tween {
    pub kind: Kind,
    pub start: Instant,
    from: RECT,
    to: RECT,
    pub progress: f32,
}
fn centered(r: RECT, f: f32) -> RECT {
    let dx = ((r.right - r.left) as f32 * (1. - f) * 0.5).round() as i32;
    let dy = ((r.bottom - r.top) as f32 * (1. - f) * 0.5).round() as i32;
    RECT {
        left: r.left + dx,
        right: r.right - dx,
        top: r.top + dy,
        bottom: r.bottom - dy,
    }
}
impl Tween {
    fn at(&self, now: Instant) -> (RECT, f32, u8) {
        let ms = match self.kind {
            Kind::Open => 290.,
            Kind::Close => 185.,
            _ => 310.,
        };
        let u = (now.saturating_duration_since(self.start).as_secs_f32() * 1000. / ms).min(1.);
        let t = match self.kind {
            Kind::Open => 1. - (1. - u).powi(4),
            Kind::Close => u * u * (2. - u),
            _ => u * u * u * (10. + u * (-15. + 6. * u)),
        };
        let alpha = match self.kind {
            Kind::Open => (255. * (u * 2.3).min(1.)) as u8,
            Kind::Close => (255. * (1. - u * u)) as u8,
            _ => 255,
        };
        let lerp = |l: i32, r: i32| l + ((r - l) as f32 * t).round() as i32;
        let (a, b) = (self.from, self.to);
        let r = RECT {
            left: lerp(a.left, b.left),
            top: lerp(a.top, b.top),
            right: lerp(a.right, b.right),
            bottom: lerp(a.bottom, b.bottom),
        };
        (r, t, alpha)
    }
}
unsafe fn layer(hwnd: HWND, alpha: Option<u8>) {
    let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    match alpha {
        Some(v) => {
            if style & WS_EX_LAYERED == 0 {
                SetWindowLongW(hwnd, GWL_EXSTYLE, (style | WS_EX_LAYERED) as i32);
            }
            SetLayeredWindowAttributes(hwnd, 0, v, LWA_ALPHA);
        }
        None => {
            if style & WS_EX_LAYERED != 0 {
                SetWindowLongW(hwnd, GWL_EXSTYLE, (style & !WS_EX_LAYERED) as i32);
            }
        }
    }
}
pub unsafe fn start(hwnd: HWND, kind: Kind) {
    if !app(|a| a.animate)
        || IsIconic(hwnd) != 0
        || (kind != Kind::Open && IsWindowVisible(hwnd) == 0)
    {
        if kind == Kind::Close {
            DestroyWindow(hwnd);
        }
        return;
    }
    let mut r = zeroed();
    GetWindowRect(hwnd, &mut r);
    let (from, to) = match kind {
        Kind::Open => (centered(r, 0.89), r),
        Kind::Close => (r, centered(r, 0.91)),
        _ => {
            let (w, h) = app(|a| a.size());
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
            let work = info.rcWork;
            let left = r.left.min(work.right - w).max(work.left);
            let top = r.top.min(work.bottom - h).max(work.top);
            (
                r,
                RECT {
                    left,
                    top,
                    right: left + w,
                    bottom: top + h,
                },
            )
        }
    };
    app(|a| {
        a.motion = Default::default();
        a.feedback = Default::default();
        a.hover = NONE;
        a.window_fx = Some(Tween {
            kind,
            start: Instant::now(),
            from,
            to,
            progress: 0.,
        });
    });
    if matches!(kind, Kind::Open | Kind::Close) {
        layer(hwnd, Some(if kind == Kind::Open { 0 } else { 255 }));
    }
    SetTimer(hwnd, 10, 50, None);
    advance(hwnd, false);
}
pub unsafe fn advance(hwnd: HWND, finish: bool) {
    let Some(fx) = app(|a| a.window_fx) else {
        return;
    };
    let now = if finish {
        fx.start + std::time::Duration::from_secs(1)
    } else {
        Instant::now()
    };
    let (r, t, alpha) = fx.at(now);
    let done = t >= 1.;
    if done {
        KillTimer(hwnd, 10);
        if fx.kind == Kind::Close {
            DestroyWindow(hwnd);
            return;
        }
    }
    app(|a| {
        if let Some(f) = &mut a.window_fx {
            f.progress = t;
        }
    });
    if matches!(fx.kind, Kind::Open | Kind::Close) {
        layer(hwnd, Some(alpha));
    }
    let z = if app(|a| a.mini) {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    SetWindowPos(
        hwnd,
        z,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        SWP_NOACTIVATE | SWP_NOCOPYBITS | if done { 0 } else { SWP_NOZORDER },
    );
    if done {
        if fx.kind == Kind::Open {
            layer(hwnd, None);
        }
        app(|a| {
            a.window_fx = None;
            if !a.docked {
                a.position = (r.left, r.top);
            }
        });
    } else {
        motion::pace(hwnd);
    }
    RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_edges_and_opposite_anchors() {
        let r = RECT {
            left: -1600,
            top: 160,
            right: -600,
            bottom: 800,
        };
        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let points = [
            (0, 320, -1, 0),
            (999, 320, 1, 0),
            (500, 0, 0, -1),
            (500, 639, 0, 1),
            (1, 1, -1, -1),
            (998, 1, 1, -1),
            (1, 638, -1, 1),
            (999, 639, 1, 1),
        ];
        for (px, py, x, y) in points {
            let edge = Edge::hit(px, py, 1000, 640, 1.).unwrap();
            assert_eq!(edge, Edge(x, y));
            let drag = Drag {
                edge,
                origin: POINT { x: 0, y: 0 },
                rect: r,
                work,
                scale: 1.,
            };
            for d in [-100, 100] {
                let out = drag.rect_at(POINT { x: d * x, y: d * y });
                assert_eq!(
                    out.right - out.left,
                    if x == 0 || d > 0 { 1000 } else { 900 }
                );
                assert_eq!(
                    out.bottom - out.top,
                    if y == 0 || d > 0 { 640 } else { 540 }
                );
                if x == 0 {
                    assert_eq!((out.left, out.right), (r.left, r.right));
                }
                if y == 0 {
                    assert_eq!((out.top, out.bottom), (r.top, r.bottom));
                }
                if x < 0 {
                    assert_eq!(out.right, r.right);
                }
                if x > 0 {
                    assert_eq!(out.left, r.left);
                }
                if y < 0 {
                    assert_eq!(out.bottom, r.bottom);
                }
                if y > 0 {
                    assert_eq!(out.top, r.top);
                }
            }
        }
        assert_eq!(Edge::hit(500, 320, 1000, 640, 1.), None);
    }
}

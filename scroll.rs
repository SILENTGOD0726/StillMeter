//! Pixel scrolling shared by process and hardware lists.
use crate::canvas::{Canvas, BLUE};
pub const TRACK: f32 = 974.;
#[derive(Default, Clone)]
pub struct Scroll {
    pub pos: f32,
    target: f32,
    last: Option<std::time::Instant>,
    drag: Option<f32>,
    top: f32,
    height: f32,
    total: f32,
}
impl Scroll {
    pub fn layout(&mut self, top: f32, height: f32, total: f32) {
        self.top = top;
        self.height = height;
        self.total = total;
        self.pos = self.pos.min(self.max());
        self.target = self.target.min(self.max());
    }
    pub fn max(&self) -> f32 {
        (self.total - self.height).max(0.)
    }
    pub fn more(&self) -> bool {
        self.max() > 0.
    }
    pub fn jump(&mut self, v: f32) {
        self.pos = v.clamp(0., self.max());
        self.target = self.pos;
        self.last = None;
    }
    pub fn by(&mut self, d: f32, animate: bool) {
        self.target = (self.target + d).clamp(0., self.max());
        if !animate {
            self.finish();
        } else {
            self.last.get_or_insert_with(std::time::Instant::now);
        }
    }
    pub fn finish(&mut self) {
        self.pos = self.target;
        self.last = None;
    }
    pub fn advance(&mut self) -> bool {
        let Some(last) = self.last else {
            return false;
        };
        let now = std::time::Instant::now();
        self.last = Some(now);
        let dt = now.duration_since(last).as_secs_f32();
        self.pos += (self.target - self.pos) * (1. - (-dt / 0.052).exp());
        if (self.pos - self.target).abs() < 0.4 {
            self.finish();
            false
        } else {
            true
        }
    }
    fn thumb(&self) -> (f32, f32) {
        let len = (self.height * self.height / self.total.max(1.)).clamp(32., self.height.max(32.));
        let y = self.top + self.pos / self.max().max(1.) * (self.height - len);
        (y, len)
    }
    pub fn hit(&self, x: i32, y: i32) -> bool {
        self.more()
            && (965..=989).contains(&x)
            && (self.top..=self.top + self.height).contains(&(y as f32))
    }
    pub fn begin(&mut self, y: f32) {
        let (start, len) = self.thumb();
        self.drag = Some(if (start..=start + len).contains(&y) {
            y - start
        } else {
            len * 0.5
        });
        self.drag_to(y);
    }
    pub fn drag_to(&mut self, y: f32) {
        if let Some(grab) = self.drag {
            let len = self.thumb().1;
            self.jump((y - grab - self.top) / (self.height - len).max(1.) * self.max());
        }
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub fn end(&mut self) {
        self.drag = None
    }
    pub fn draw(&self, c: &Canvas, hover: bool) {
        if !self.more() {
            return;
        }
        let (y, len) = self.thumb();
        c.rect(TRACK, self.top, 4., self.height, 2., 0xe6ece8);
        let active = hover || self.dragging();
        let w = if active { 9. } else { 6. };
        c.rect(
            TRACK + 2. - w / 2.,
            y,
            w,
            len,
            w / 2.,
            if active { BLUE } else { 0x8ca69c },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractional_delta_drag_and_clamp() {
        let mut s = Scroll::default();
        s.layout(100., 300., 1500.);
        s.by(2.25, true);
        s.by(3.5, true);
        while s.advance() {}
        assert_eq!(s.pos, 5.75);
        s.begin(s.thumb().0 + 4.);
        s.drag_to(500.);
        s.end();
        assert_eq!(s.pos, 1200.);
        s.by(-300., false);
        assert_eq!(s.pos, 900.);
        s.layout(100., 300., 50.);
        assert_eq!(s.pos, 0.);
        assert!(!s.more());
    }
}

//! A review pins timestamps in the existing ring. Collection and export stay live.
use crate::{
    monitor::{History, Sample},
    view::RANGES,
    App,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct Pin {
    pub at: Instant,
    pub end: Instant,
    history_span: f64,
}
pub const LEFT: f32 = 278.;
pub const WIDTH: f32 = 620.;

fn nearest(data: &History, end: usize, span: f64, x: f32, metric: usize) -> Option<usize> {
    if !(LEFT..=LEFT + WIDTH).contains(&x) || span <= 0. {
        return None;
    }
    let right = data.get(end)?.tick;
    let age = f64::from((LEFT + WIDTH - x) / WIDTH) * span;
    let when = right.checked_sub(Duration::from_secs_f64(age))?;
    let idx = match data.binary_search_by_key(&when, |s| s.tick) {
        Ok(i) => i,
        Err(0) => 0,
        Err(i) if i > end => end,
        Err(i) => {
            let before = when.duration_since(data[i - 1].tick).as_secs_f64();
            let after = data[i].tick.duration_since(when).as_secs_f64();
            // Only snap along a segment that the chart actually draws. An isolated
            // sample remains selectable near its marker, even at a slow cadence.
            let prev = &data[i - 1];
            let next = &data[i];
            let broken = next.gap
                || right.duration_since(prev.tick).as_secs_f64() > span
                || !prev.value(metric).is_finite()
                || !next.value(metric).is_finite()
                || (metric == 4 && !prev.same_gpu_source(next));
            if broken && before.min(after) > span / f64::from(WIDTH) * 4. {
                return None;
            }
            if before < after {
                i - 1
            } else {
                i
            }
        }
    };
    let s = &data[idx];
    let actual = right.duration_since(s.tick).as_secs_f64();
    if actual > span
        || (age > actual && idx == 0 && age - actual > span / f64::from(WIDTH) * 0.55)
        || !s.value(metric).is_finite()
    {
        return None;
    }
    Some(idx)
}

impl App {
    // Live GPU page only. A missing reading must not hide an earlier valid zero.
    pub fn has_gpu_history(&self) -> bool {
        let end = self.data.back().unwrap().tick;
        let span = self.plot_span();
        self.data
            .iter()
            .rev()
            .take_while(|s| end.duration_since(s.tick).as_secs_f64() <= span)
            .any(|s| s.reading(4).value.is_some())
    }
    pub fn review_sample(&self) -> Option<&Sample> {
        let pin = self.pin?;
        if self.drawer() || self.docked || self.mini || self.route().tab != 0 {
            return None;
        }
        self.data
            .binary_search_by_key(&pin.at, |s| s.tick)
            .ok()
            .map(|i| &self.data[i])
    }
    // Each range is a maximum. Until the buffer fills, fit real elapsed
    // history to the plot, keeping a small runway for the first few points.
    pub fn plot_span(&self) -> f64 {
        self.motion.fitted_span(self.range, self.history_span())
    }
    fn history_span(&self) -> f64 {
        // Eviction can advance the oldest available sample during a review.
        // Preserve the original scale as well as the right edge. Evicted time is blank.
        self.pin.map(|p| p.history_span).unwrap_or_else(|| {
            self.data
                .back()
                .unwrap()
                .tick
                .duration_since(self.data[0].tick)
                .as_secs_f64()
                .clamp(6., 900.)
        })
    }
    pub fn review_end(&self) -> usize {
        self.pin
            .and_then(|p| self.data.binary_search_by_key(&p.end, |s| s.tick).ok())
            .unwrap_or(self.data.len() - 1)
    }
    pub fn point_at(&self, x: f32, span: f64) -> Option<usize> {
        let end = self.review_end();
        let i = nearest(&self.data, end, span, x, self.selected)?;
        // A zoom can still show outgoing points. Paused views have no next
        // sample to validate the selection after the animation settles.
        let age = self.data[end].tick.duration_since(self.data[i].tick);
        (age <= Duration::from_secs(RANGES[self.range])).then_some(i)
    }
    pub fn inspect(&mut self, x: f32) -> bool {
        let span = self.plot_span();
        if let Some(i) = self.point_at(x, span) {
            let at = self.data[i].tick;
            let end = self.data[self.review_end()].tick;
            self.pin = Some(Pin {
                at,
                end,
                history_span: self.history_span(),
            });
            true
        } else {
            false
        }
    }
    pub fn peak(&mut self) {
        let end = self.data[self.review_end()].tick;
        let mut best = f64::NEG_INFINITY;
        let mut at = None;
        for s in self
            .data
            .iter()
            .take(self.review_end() + 1)
            .rev()
            .take_while(|s| end.duration_since(s.tick) <= Duration::from_secs(RANGES[self.range]))
        {
            let value = s.value(self.selected);
            if value.is_finite() && value > best {
                best = value;
                at = Some(s.tick);
            }
        }
        if let Some(at) = at {
            self.pin = Some(Pin {
                at,
                end,
                history_span: self.history_span(),
            });
        }
    }
    pub fn validate_pin(&mut self) {
        if let Some(p) = self.pin {
            if self.data.front().is_none_or(|s| s.tick > p.at)
                || p.end.duration_since(p.at) > Duration::from_secs(RANGES[self.range])
            {
                self.pin = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> App {
        let mut a = App::new();
        let mut s = a.data.pop_back().unwrap();
        let base = s.tick;
        s.total = 100.;
        for (sec, value) in [(0, 18.), (1, 98.), (2, 98.), (12, 42.), (13, 0.)] {
            s.tick = base + Duration::from_secs(sec);
            s.gap = sec == 12;
            s.used = value;
            a.data.push_back(s.clone());
        }
        a.selected = 1;
        a.range = 0;
        a
    }
    #[test]
    fn early_chart_fills_the_window_without_inventing_data() {
        let mut a = fixture();
        assert_eq!(a.plot_span(), 13.);
        a.range = 1;
        assert_eq!(a.plot_span(), 13.);
        a.range = 2;
        assert_eq!(a.plot_span(), 13.);
        a.range = 0;
        a.peak();
        let mut s = a.data.back().unwrap().clone();
        s.tick += Duration::from_secs(90);
        a.data.push_back(s);
        assert_eq!(a.plot_span(), 13.);
        a.pin = None;
        assert_eq!(a.plot_span(), 60.);
        a.data.drain(..5);
        assert_eq!(a.plot_span(), 6.);
    }
    #[test]
    fn empty_time_and_pause_have_no_phantom_reading() {
        let a = fixture();
        let x = |age: f32| LEFT + WIDTH - age * WIDTH / 60.;
        assert_eq!(a.point_at(x(41.), 60.), None);
        assert_eq!(a.point_at(x(7.), 60.), None);
        assert_eq!(a.point_at(x(1.), 60.), Some(3));
        assert_eq!(a.point_at(x(0.), 60.), Some(4));
    }
    #[test]
    fn peak_uses_latest_tie_and_stays_put_during_collection() {
        let mut a = fixture();
        a.peak();
        assert_eq!(a.review_sample().unwrap().tick, a.data[2].tick);
        let mut s = a.data.back().unwrap().clone();
        s.tick += Duration::from_secs(1);
        s.used = 100.;
        a.data.push_back(s);
        a.validate_pin();
        assert_eq!(a.review_end(), 4);
        a.selected = 0;
        assert_eq!(a.review_sample().unwrap().tick, a.data[2].tick);
        a.data.drain(..3);
        a.validate_pin();
        assert!(a.pin.is_none());
    }
    #[test]
    fn isolated_point_does_not_claim_empty_time_or_another_adapter() {
        let mut a = fixture();
        a.data.truncate(2);
        a.data[1].tick = a.data[0].tick + Duration::from_millis(60_200);
        assert_eq!(a.point_at(LEFT + WIDTH - 1., 60.), Some(1));
        assert_eq!(a.point_at(LEFT + WIDTH - 120., 60.), None);
        a.range = 1;
        assert_eq!(a.point_at(LEFT + WIDTH - 120., 300.), Some(0));
        a.data[0].used = f64::NAN;
        assert_eq!(a.point_at(LEFT + WIDTH - 30., 300.), None);
        a.selected = 4;
        for s in &mut a.data {
            s.gpu_enabled = true;
            s.gpu = 0.;
        }
        a.data[0].gpu_windows = true;
        assert_eq!(a.point_at(LEFT + WIDTH - 30., 300.), None);
        assert_eq!(a.point_at(LEFT + WIDTH, 300.), Some(1));
    }
    #[test]
    fn missing_values_are_not_zero_or_peak_candidates() {
        let mut a = fixture();
        for s in &mut a.data {
            s.used = f64::NAN;
        }
        a.peak();
        assert!(a.pin.is_none());
        assert!(!a.inspect(898.));
        a.data[2].used = 0.;
        a.peak();
        assert_eq!(a.review_sample().unwrap().used, 0.);
    }
}

#[cfg(test)]
#[test]
fn pinned_axis_survives_ring_rotation_and_reselection() {
    let mut a = App::new();
    a.selected = 1;
    let mut sample = a.data.pop_front().unwrap();
    let base = sample.tick;
    sample.total = 100.;
    for sec in 0..=60 {
        sample.tick = base + Duration::from_secs(sec);
        sample.used = if sec == 50 { 97. } else { 34. };
        a.data.push_back(sample.clone());
    }
    a.peak();
    let x = LEFT + WIDTH * 50. / 60.;
    assert_eq!(a.review_sample().unwrap().used, 97.);
    a.data.drain(..30);
    for sec in 61..=90 {
        sample.tick = base + Duration::from_secs(sec);
        a.data.push_back(sample.clone());
    }
    a.validate_pin();
    assert_eq!(a.plot_span(), 60.);
    assert!(a.inspect(x));
    assert_eq!(a.review_sample().unwrap().used, 97.);
    assert_eq!(a.plot_span(), 60.);
    a.peak();
    assert_eq!(a.plot_span(), 60.);
    assert!(!a.inspect(LEFT + 5.));
    a.range = 1;
    assert_eq!(a.plot_span(), 60.);
    a.range = 0;
    assert_eq!(a.plot_span(), 60.);
}

#[cfg(test)]
#[test]
fn paused_zoom_cannot_select_outside_target_range() {
    let mut a = App::new();
    a.paused = true;
    a.range = 1;
    a.selected = 1;
    let mut sample = a.data.pop_front().unwrap();
    let base = sample.tick;
    sample.total = 100.;
    sample.used = 47.;
    for sec in 0..=300 {
        sample.tick = base + Duration::from_secs(sec);
        a.data.push_back(sample.clone());
    }
    let before = a.route();
    a.range = 0;
    a.motion.begin(before, a.route(), Instant::now());
    assert_eq!(a.plot_span(), 300.);
    assert!(!a.inspect(LEFT + WIDTH / 2.));
    assert!(a.pin.is_none());
    assert!(a.inspect(LEFT + 0.9 * WIDTH));
    assert_eq!(a.pin.unwrap().at, base + Duration::from_secs(270));
}

#[test]
fn all_time_ranges_cap_real_history_and_keep_review_locked() {
    let mut a = App::new();
    let mut s = a.data.pop_back().unwrap();
    let base = s.tick;
    s.total = 100.;
    s.used = 8.;
    a.selected = 1;
    for i in 0..=360 {
        s.tick = base + Duration::from_secs(i);
        a.data.push_back(s.clone());
    }
    for (range, span) in [(0, 60.), (1, 300.), (2, 360.)] {
        a.range = range;
        assert_eq!(a.plot_span(), span);
    }
    assert!(a.inspect(LEFT + WIDTH / 2.));
    let at = a.pin.unwrap().at;
    assert_eq!(at, base + Duration::from_secs(180));
    a.data.drain(..90);
    s.tick = base + Duration::from_secs(960);
    a.data.push_back(s);
    assert_eq!(a.plot_span(), 360.);
    assert!(a.inspect(LEFT + WIDTH / 2.));
    assert_eq!(a.pin.unwrap().at, at);
    a.pin = None;
    assert_eq!(a.plot_span(), 870.);
}

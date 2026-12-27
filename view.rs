pub const PICK_SEARCH: usize = 177;
pub const PICK_CLEAR: usize = 178;
pub const PICK_WINDOWS: usize = 166;
pub const PICK_ALL: usize = 167;
pub const PICK_REFRESH: usize = 168;
pub const FRAME_CHANGE: usize = 169;
pub const PICK_PREV: usize = 170;
pub const PICK_NEXT: usize = 171;
pub const PICK_FIRST: usize = 172;
pub const PICK_LAST: usize = 176;
pub const PICK_SIZE: usize = PICK_LAST - PICK_FIRST + 1;
pub const SCREENSHOT: usize = 151;
pub const PEAK: usize = 153;
pub const LIVE: usize = 154;
pub const AT_TIME: usize = 156;
pub const FRAME_PEAK: usize = 159;
pub const ANIMATION_ON: usize = 163;
pub const ANIMATION_OFF: usize = 164;
pub const ANIMATION_SYSTEM: usize = 165;
pub const FRAME_VIEW: usize = 157;
pub const FRAME_TOGGLE: usize = 158;
pub const OPEN_SHOTS: usize = 155;
pub const READ_SOURCES: usize = 152;
use crate::{canvas::*, identity, monitor::*, App};
pub const W: i32 = 1000;
pub const H: i32 = 640;
pub const DRAWER_W: i32 = 318;
pub const DRAWER_H: i32 = 132;
pub const EXPAND: usize = 77;
pub const MINI: (i32, i32) = (354, 70);
pub const RANGES: [u64; 3] = [60, 300, 900];
pub const NAMES: [&str; 5] = ["CPU", "内存", "磁盘", "网络", "GPU"];
pub const SIZE: usize = 9;
pub const PAUSE: usize = 10;
pub const SAVE: usize = 11;
pub const MIN: usize = 12;
pub const CLOSE: usize = 13;
pub const GPU: usize = 14;
pub const RATE: usize = 15;
pub const PLOT: usize = 16;
pub const BAR: usize = 17;
pub const GRIP: usize = 18;
pub const NONE: usize = 99;
pub const RAIL: u32 = 0x173e40;
pub const JADE: u32 = 0x8ee2be;
pub const GOLD: u32 = 0xe2c887;
pub const BG: u32 = 0xfcfdfd;
pub fn hit(mini: bool, x: i32, y: i32) -> usize {
    if mini {
        return match (x, y) {
            (301..=326, 0..=69) => SIZE,
            (327..=353, 0..=69) => CLOSE,
            _ => NONE,
        };
    }
    match (x, y) {
        (15..=219, 99..=503) => ((y - 99) / 81) as usize,
        (255..=744, 10..=66) => [
            31,
            30,
            32,
            crate::tools_view::SENSOR_TAB,
            crate::tools_view::MEMORY_TAB,
        ][(x - 255) as usize / 98],
        (747..=811, 12..=60) => crate::tools_view::DOCK,
        (812..=882, 12..=60) => SIZE,
        (451..=551, 581..=626) => READ_SOURCES,
        (554..=626, 581..=626) => SCREENSHOT,
        (630..=706, 581..=626) => crate::tools_view::TRAY_HIDE,
        (895..=938, 5..=62) => MIN,
        (939..=993, 5..=62) => CLOSE,
        (16..=217, 516..=554) => RATE,
        (82..=216, 556..=587) => ANIMATION_ON + (x - 82) as usize / 45,
        (17..=216, 589..=633) => 33,
        (723..=807, 581..=626) => PAUSE,
        (814..=961, 581..=626) => SAVE,
        (978..=1000, 618..=640) => GRIP,
        (738..=959, 100..=139) => 5 + ((x - 738) / 74) as usize,
        (278..=898, 284..=494) => PLOT,
        (765..=959, 530..=565) => PEAK,
        _ => NONE,
    }
}

fn metric_icon(c: &Canvas, i: usize, x: f32, y: f32, col: u32) {
    let ln = |a: f32, b: f32, d: f32, e: f32| c.line(x + a, y + b, x + d, y + e, 1.45, col);
    let outline = |a: f32, b: f32, w: f32, h: f32| {
        c.plot(
            &[
                (x + a + 1., y + b),
                (x + a + w - 1., y + b),
                (x + a + w, y + b + 1.),
                (x + a + w, y + b + h - 1.),
                (x + a + w - 1., y + b + h),
                (x + a + 1., y + b + h),
                (x + a, y + b + h - 1.),
                (x + a, y + b + 1.),
                (x + a + 1., y + b),
            ],
            1.45,
            col,
            None,
        );
    };
    match i {
        0 => {
            outline(2., 2., 12., 12.);
            c.rect(x + 5., y + 5., 6., 6., 1.4, col);
            for v in [5., 8., 11.] {
                ln(v, 0., v, 2.);
                ln(v, 14., v, 16.);
                ln(0., v, 2., v);
                ln(14., v, 16., v);
            }
        }
        1 => {
            outline(0., 3., 16., 9.);
            for v in [3., 6., 9., 12.] {
                ln(v, 6., v, 9.);
                ln(v, 12., v, 14.);
            }
        }
        2 => {
            outline(1., 1., 14., 14.);
            ln(1., 9., 15., 9.);
            ln(4., 12., 6., 12.);
            c.dot(x + 12., y + 12., 1., col);
        }
        3 => {
            ln(4., 1., 4., 14.);
            ln(0.5, 5., 4., 1.);
            ln(4., 1., 7.5, 5.);
            ln(12., 2., 12., 15.);
            ln(8.5, 11., 12., 15.);
            ln(12., 15., 15.5, 11.);
        }
        _ => {
            outline(0., 2., 16., 11.);
            c.ring(x + 6., y + 7.5, 3., 1.45, col);
            ln(12., 5., 12., 10.);
            ln(3., 15., 10., 15.);
        }
    }
}

fn speed(v: f64) -> (String, &'static str) {
    if !v.is_finite() {
        return ("—".into(), "");
    }
    let (v, unit) = if v >= 1024. * MIB {
        (v / GIB, "GiB/s")
    } else if v >= MIB {
        (v / MIB, "MiB/s")
    } else if v >= 1024. {
        (v / 1024., "KiB/s")
    } else {
        (v, "B/s")
    };
    (
        if v >= 100. || unit == "B/s" {
            format!("{v:.0}")
        } else {
            format!("{v:.1}")
        },
        unit,
    )
}
pub fn gpu_memory(bytes: Option<f64>) -> String {
    match bytes {
        Some(b) if b >= GIB => format!("{:.2} GiB", b / GIB),
        Some(b) if b >= MIB => format!("{:.1} MiB", b / MIB),
        Some(b) if b >= 1024. => format!("{:.0} KiB", b / 1024.),
        Some(b) if b >= 0. => format!("{b:.0} B"),
        _ => "—".into(),
    }
}
fn number(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.1}")
    } else {
        "—".into()
    }
}
fn val(i: usize, v: f64) -> (String, &'static str) {
    if matches!(i, 2 | 3 | 5 | 6) {
        speed(v)
    } else {
        (number(v), if v.is_finite() { "%" } else { "" })
    }
}
pub fn compact(i: usize, v: f64) -> String {
    let (n, u) = val(i, v);
    if u == "%" {
        format!("{n}%")
    } else {
        format!("{n} {u}")
    }
}
fn bound(i: usize, peak: f64) -> f64 {
    if i == 2 || i == 3 {
        let p = peak.max(1024.);
        let scale = if p >= GIB {
            GIB
        } else if p >= MIB {
            MIB
        } else {
            1024.
        };
        let base = 10f64.powf((p / scale).log10().floor()) * scale;
        [1., 2., 4., 5., 8., 10.]
            .iter()
            .map(|v| v * base)
            .find(|v| *v >= p)
            .unwrap_or(p)
    } else {
        (peak / 20.).ceil().clamp(1., 5.) * 20.
    }
}
fn clock(t: &windows_sys::Win32::Foundation::SYSTEMTIME) -> String {
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}
pub(crate) fn tint(a: u32, b: u32, t: f32) -> u32 {
    let channel = |n: u32| {
        let x = ((a >> n) & 255) as f32;
        let y = ((b >> n) & 255) as f32;
        ((x + (y - x) * t.clamp(0., 1.)).round() as u32) << n
    };
    channel(0) | channel(8) | channel(16)
}
impl App {
    pub(crate) fn heat(&self, id: usize) -> f32 {
        if self.animate {
            self.feedback.heat(id)
        } else {
            (self.hover == id) as u8 as f32
        }
    }
    // Keep real timestamps, break lines across pauses and unavailable readings.
    fn graph(&self, c: &Canvas, i: usize, rect: [f32; 4], span: f64, ceiling: f64, large: bool) {
        let [x, y, w, h] = rect;
        let pin = self.review_sample();
        let last_idx = match pin {
            Some(_) if large => self.review_end(),
            Some(point) => self.data.partition_point(|s| s.tick <= point.tick) - 1,
            None => self.data.len() - 1,
        };
        let end = self.data[last_idx].tick;
        let mut path = Vec::new();
        let mut gap = false;
        let col = if large {
            if i == 5 {
                BLUE
            } else if i == 6 {
                0xa3602b
            } else {
                PALETTE[i]
            }
        } else {
            PALETTE[i]
        };
        let fill = (i < 5).then_some((y, y + h));
        let mut tip = None;
        let focus = if !large {
            None
        } else if let Some(p) = pin {
            Some(p.tick)
        } else if self.hover == PLOT {
            self.point_at(self.mouse, span)
                .map(|idx| self.data[idx].tick)
        } else {
            None
        };
        // GDI+ needs two points for a polyline. Keep an isolated historical
        // observation visible, without drawing through pauses or source changes.
        let draw_segment = |segment: &[(f32, f32)]| {
            if let &[(px, py)] = segment {
                if px < x + w {
                    c.dot(px, py, if large { 3.3 } else { 1.7 }, col);
                }
            } else {
                c.plot(segment, if large { 2.15 } else { 1.55 }, col, fill);
            }
        };
        let mut newer = None;
        for s in self.data.iter().take(last_idx + 1).rev() {
            let age = end.duration_since(s.tick).as_secs_f64();
            if age > span {
                break;
            }
            let v = if i == 5 {
                s.read
            } else if i == 6 {
                s.write
            } else {
                s.value(i)
            };
            if !v.is_finite()
                || gap
                || (i == 4 && newer.is_some_and(|next| !s.same_gpu_source(next)))
            {
                draw_segment(&path);
                path.clear();
            }
            newer = Some(s);
            gap = s.gap;
            if !v.is_finite() {
                continue;
            }
            let p = (
                x + w * (1. - (age / span) as f32),
                y + h * (1. - (v / ceiling).clamp(0., 1.) as f32),
            );
            path.push(p);
            if focus == Some(s.tick) {
                tip = Some((p.0, p.1, s));
            }
        }
        draw_segment(&path);
        // Read the endpoint directly. Cloning a full hardware snapshot per
        // sparkline also duplicates all per-core rows during every animation frame.
        let last = &self.data[last_idx];
        let fresh = pin.is_some()
            || self.paused
            || last.tick.elapsed().as_millis() <= u128::from(last.period_ms) * 3 + 1000;
        let v = if i == 5 {
            last.read
        } else if i == 6 {
            last.write
        } else {
            last.value(i)
        };
        if fresh && v.is_finite() {
            let py = y + h * (1. - (v / ceiling).clamp(0., 1.) as f32);
            if large {
                c.dot(x + w, py, 7., WHITE);
            }
            c.dot(x + w, py, if large { 4.3 } else { 2.1 }, col);
        }
        if let Some((px, py, s)) = tip {
            c.line(px, y, px, y + h, 1., 0xadb6c1);
            c.dot(px, py, 6., WHITE);
            c.dot(px, py, 4., col);
            if pin.is_some() || i == 5 {
                return;
            }
            let tw = if i == 6 { 238. } else { 178. };
            let left = (px - tw * 0.5).clamp(x, x + w - tw);
            let ty = if py < y + 60. { py + 13. } else { py - 46. };
            c.rect(left, ty, tw, 32., 8., INK);
            c.center(
                left,
                ty + 16.,
                tw,
                12.,
                WHITE,
                &if i == 6 {
                    format!("读 {}  ·  写 {}", compact(2, s.read), compact(2, s.write))
                } else {
                    format!("{}    {}", clock(&s.time), compact(i, s.value(i)))
                },
            );
        }
    }
    fn mini_view(&self, c: &Canvas) {
        c.rect(0., 0., 354., 70., 0., 0xeff4f5);
        c.rect(5., 5., 290., 60., 12., WHITE);
        for x in [103., 201.] {
            c.rect(x, 19., 1., 32., 0., LINE);
        }
        let s = self.current_sample();
        for (j, i) in [0, 1, if self.monitor.enabled() { 4 } else { 3 }]
            .iter()
            .copied()
            .enumerate()
        {
            let x = 16. + j as f32 * 97.;
            c.dot(x + 3., 21., 3., PALETTE[i]);
            c.label(x + 12., 21., 76., 13., MUTE, NAMES[i]);
            c.text(
                x,
                44.,
                93.,
                if i == 3 { 14. } else { 20. },
                true,
                INK,
                &compact(i, s.value(i)),
                0,
            );
        }
        for (id, x, colour) in [(SIZE, 299., 0xe2f2ec), (CLOSE, 326., 0xffe6df)] {
            let heat = self.heat(id);
            if heat > 0. {
                c.rect(x, 19., 26., 30., 8., tint(0xeff4f5, colour, heat));
            }
        }
        c.center(
            300.,
            34.,
            26.,
            18.,
            if self.hover == SIZE { INK } else { BLUE },
            "↗",
        );
        c.center(
            326.,
            34.,
            26.,
            18.,
            if self.hover == CLOSE { 0xd22e42 } else { MUTE },
            "×",
        );
        if self.paused {
            c.rect(0., 67., 354., 3., 0., 0xe69b35);
            c.rect(58., 10., 39., 21., 6., 0xffeed6);
            c.center(58., 20.5, 39., 11.5, 0x8b520b, "暂停");
        }
    }
    pub fn moving_controls(&self, c: &Canvas) {
        let area = self.route().tab;
        if self.motion.range_only {
            self.time_picker(c);
        } else {
            if area == 0 {
                c.rect(2., 96., 230., 414., 0., 0xeff4f5);
                if let Some(point) = self.review_sample() {
                    self.rail(c, area, point);
                } else {
                    self.rail(c, area, &self.current_sample());
                }
            }
            c.rect(254., 12., 492., 47., 0., BG);
            self.tabs(c, area);
        }
    }
    fn rail(&self, c: &Canvas, area: usize, s: &Sample) {
        let upto = self.data.partition_point(|a| a.tick <= s.tick);
        let span = s
            .tick
            .saturating_duration_since(self.data.front().unwrap().tick)
            .as_secs_f64()
            .clamp(5., 60.);
        if area == 0 {
            let top = 103. + self.selected as f32 * 81. + self.motion.offset[1];
            let inset = 3.0 * self.feedback.down(self.selected);
            c.rect(
                12. + inset,
                top + 2. + inset,
                209. - inset * 2.,
                73. - inset * 2.,
                15.,
                0xdce6e7,
            );
            c.rect(
                12. + inset,
                top + inset,
                209. - inset * 2.,
                73. - inset * 2.,
                15.,
                WHITE,
            );
        }
        for j in 0..5 {
            let y = 99. + j as f32 * 81.;
            let chosen = j == self.selected && area == 0;
            let heat = self.heat(j);
            if !chosen && heat > 0. {
                c.rect(13., y + 5., 207., 71., 14., tint(0xeff4f5, 0xdbe9e8, heat));
            }
            let disabled = j == 4 && s.reading(4).status == Status::Disabled;
            let col = if disabled { MUTE } else { PALETTE[j] };
            metric_icon(c, j, 29., y + 19. - heat * 1.6, col);
            c.text(
                54.,
                y + 27.,
                100.,
                14.,
                true,
                if chosen { col } else { INK },
                NAMES[j],
                0,
            );
            let v = if disabled {
                if self.review_sample().is_some() {
                    "当时未开启"
                } else {
                    "未开启"
                }
                .into()
            } else {
                compact(j, s.value(j))
            };
            c.text(
                28.,
                y + 53.,
                115.,
                if j == 2 || j == 3 || disabled {
                    15.
                } else {
                    18.
                },
                !disabled,
                if disabled { MUTE } else { INK },
                &v,
                0,
            );
            if disabled {
                c.rect(164., y + 31., 33., 18., 9., 0xc3d1d4);
                c.dot(173., y + 40., 6.5, WHITE);
            } else {
                let max = self
                    .data
                    .iter()
                    .take(upto)
                    .rev()
                    .take_while(|a| s.tick.duration_since(a.tick).as_secs_f64() <= span)
                    .map(|a| a.value(j))
                    .fold(0., f64::max);
                self.graph(c, j, [141., y + 24., 62., 32.], span, bound(j, max), false);
            }
        }
    }
    fn tabs(&self, c: &Canvas, area: usize) {
        let tab_x = 255. + area as f32 * 98. + self.motion.offset[0];
        let id = [
            31,
            30,
            32,
            crate::tools_view::SENSOR_TAB,
            crate::tools_view::MEMORY_TAB,
        ][area];
        let press = self.feedback.down(id);
        c.rect(
            tab_x + 3. + 2. * press,
            16. + press,
            90. - 4. * press,
            38. - 2. * press,
            12.,
            tint(0xe1efed, 0xc1e3dc, press),
        );
        for (j, name) in ["实时监控", "程序占用", "硬件信息", "传感器", "内存管理"]
            .iter()
            .enumerate()
        {
            let x = 255. + j as f32 * 98.;
            let active = area == j;
            let id = [
                31,
                30,
                32,
                crate::tools_view::SENSOR_TAB,
                crate::tools_view::MEMORY_TAB,
            ][j];
            let heat = self.heat(id);
            if heat > 0. && !active {
                c.rect(x + 2., 16., 92., 38., 10., tint(BG, 0xe4efef, heat));
            }
            c.text(
                x,
                36.,
                96.,
                15.,
                active,
                if active { BLUE } else { tint(MUTE, BLUE, heat) },
                name,
                1,
            );
        }
    }
    fn time_picker(&self, c: &Canvas) {
        c.rect(738., 99., 222., 39., 12., 0xecf0f2);
        let sel = 741. + 74. * self.range as f32 + self.motion.offset[2];
        c.rect(sel, 103., 68., 32., 9., 0xd9e1e4);
        let down = self.feedback.down(self.range + 5);
        c.rect(sel, 102. + down, 68., 32., 9., tint(WHITE, 0xd5ebe5, down));
        for (j, name) in ["1 分钟", "5 分钟", "15 分钟"].iter().enumerate() {
            let x = 738. + j as f32 * 74.;
            c.text(
                x,
                118.,
                74.,
                13.,
                j == self.range,
                if j == self.range {
                    BLUE
                } else {
                    tint(MUTE, BLUE, self.heat(j + 5))
                },
                name,
                1,
            );
        }
    }
    fn frame(&self, c: &Canvas) {
        let s = self.current_sample();
        let area = self.route().tab;
        c.rect(0., 0., 1000., 640., 0., BG);
        c.rect(0., 0., 234., 640., 0., 0xeff4f5);
        c.rect(233., 0., 1., 640., 0., 0xdfe7e9);
        if let Some(pic) = &self.portrait {
            pic.draw(c, 15., 12., 65.);
        } else {
            c.logo(25., 22., 46.);
        }
        c.text(89., 34., 142., 22., true, INK, "StillMeter", 0);
        c.label(90., 60., 136., 12., MUTE, "性能监视器");
        c.rect(23., 88., 186., 1., 0., 0xdce5e7);
        self.rail(c, area, self.review_sample().unwrap_or(&s));
        c.rect(23., 514., 186., 1., 0., 0xdce5e7);
        for (id, y) in [(RATE, 535.), (33, 611.)] {
            let heat = self.heat(id);
            if heat > 0. {
                c.rect(13., y - 18., 207., 36., 11., tint(0xeff4f5, 0xd7e7e7, heat));
            }
        }
        c.ring(37., 535., 8., 1.45, MUTE);
        c.plot(&[(37., 530.), (37., 535.), (41., 537.)], 1.4, MUTE, None);
        c.label(58., 535., 86., 14., INK, "采样间隔");
        c.right(
            127.,
            535.,
            60.,
            13.,
            MUTE,
            &crate::sampling::display(self.interval),
        );
        c.plot(
            &[(197., 533.), (201., 537.), (205., 533.)],
            1.35,
            MUTE,
            None,
        );
        c.label(27., 571., 52., 13.5, INK, "动画");
        c.rect(82., 556., 135., 31., 9., 0xe1eaec);
        for (j, (label, mode)) in [("开", Some(true)), ("关", Some(false)), ("系统", None)]
            .into_iter()
            .enumerate()
        {
            let x = 82. + j as f32 * 45.;
            let on = self.animation == mode;
            if on {
                c.rect(x + 2., 558., 41., 27., 7., WHITE);
            }
            c.text(
                x,
                571.,
                45.,
                12.5,
                on,
                if on {
                    BLUE
                } else {
                    tint(MUTE, BLUE, self.heat(ANIMATION_ON + j))
                },
                label,
                1,
            );
        }
        c.ring(37., 611., 8., 1.45, MUTE);
        c.dot(37., 607., 1.05, MUTE);
        c.rect(36.2, 610., 1.6, 5.5, 0.8, MUTE);
        c.label(58., 611., 100., 14., INK, "关于与更新");
        if self.updates.available.is_some() {
            c.rect(139., 599., 52., 24., 12., BLUE);
            c.center(139., 611., 52., 12., WHITE, "有新版");
        }
        c.plot(
            &[(199., 607.), (203., 611.), (199., 615.)],
            1.35,
            MUTE,
            None,
        );
        self.tabs(c, area);
        c.rect(260., 70., 708., 1., 0., LINE);
        c.rect(747., 16., 135., 38., 11., 0xeff4f4);
        c.rect(811., 24., 1., 22., 0., 0xd7e2e1);
        for (id, x, w) in [
            (crate::tools_view::DOCK, 747., 64.),
            (SIZE, 813., 69.),
            (MIN, 895., 42.),
            (CLOSE, 943., 43.),
        ] {
            let heat = self.heat(id);
            if heat > 0. {
                c.rect(
                    x,
                    16.,
                    w,
                    38.,
                    9.,
                    tint(
                        if x < 884. { 0xeff4f4 } else { BG },
                        if id == CLOSE { 0xffe6df } else { 0xdcece8 },
                        heat,
                    ),
                );
            }
        }
        for (id, x, title) in [
            (crate::tools_view::DOCK, 753., "侧窗"),
            (SIZE, 819., "迷你"),
        ] {
            let col = tint(MUTE, BLUE, self.heat(id));
            c.rect(x, 28., 18., 15., 3., col);
            c.rect(x + 1.5, 29.5, 15., 12., 1.8, BG);
            if id == SIZE {
                c.rect(x + 8., 35., 8., 6., 1., col);
            } else {
                c.rect(x + 11., 29., 5.5, 13., 1., col);
            }
            c.label(x + 24., 35., 37., 13.5, INK, title);
        }
        c.rect(887., 25., 1., 20., 0., LINE);
        c.line(910., 35., 922., 35., 1.5, INK);
        for d in [-1., 1.] {
            c.line(964. - 5. * d, 30., 964. + 5. * d, 40., 1.5, INK);
        }
        c.rect(234., 569., 766., 71., 0., BG);
        c.rect(260., 569., 708., 1., 0., LINE);
        c.dot(
            277.,
            605.,
            5.,
            if self.paused { 0xc58a33 } else { 0x15946d },
        );
        c.label(
            292.,
            604.,
            64.,
            14.,
            INK,
            if self.paused {
                "已暂停"
            } else {
                "监控中"
            },
        );
        if self.frames.active() && self.status_hint.is_none() {
            c.rect(
                350.,
                585.,
                99.,
                38.,
                9.,
                tint(0xe7f2ef, 0xd0e7e2, self.heat(FRAME_VIEW)),
            );
            c.center(350., 604., 99., 12., BLUE, "帧时间测量中 ›");
        } else if let Some(msg) = self.status_hint {
            c.rect(
                350.,
                585.,
                99.,
                38.,
                9.,
                tint(0xe7f2ef, 0xd0e7e2, self.heat(OPEN_SHOTS)),
            );
            c.center(350., 604., 99., 13., BLUE, msg);
        } else {
            c.label(354., 594., 96., 12., MUTE, &clock(&s.time));
            c.label(
                354.,
                613.,
                96.,
                12.,
                MUTE,
                &format!("{} 条记录", self.data.len()),
            );
        }
        for (id, x, w) in [
            (READ_SOURCES, 451., 100.),
            (SCREENSHOT, 554., 72.),
            (crate::tools_view::TRAY_HIDE, 630., 76.),
        ] {
            let bg = tint(BG, 0xe2efeb, self.heat(id));
            c.rect(x, 584., w, 40., 10., bg);
            let col = tint(MUTE, BLUE, self.heat(id));
            let l = x + 11.;
            match id {
                SCREENSHOT => {
                    c.label(l + 23., 604., 38., 14., INK, "截图");
                    c.rect(l, 598., 18., 13., 3., col);
                    c.rect(l + 1.5, 599.5, 15., 10., 1.5, bg);
                    c.rect(l + 5., 595.5, 8., 3., 1., col);
                    c.ring(l + 9., 604.5, 3., 1.4, col);
                }
                crate::tools_view::TRAY_HIDE => {
                    c.plot(
                        &[(l, 605.), (l, 610.), (l + 16., 610.), (l + 16., 605.)],
                        1.5,
                        col,
                        None,
                    );
                    c.line(l + 8., 596., l + 8., 605., 1.5, col);
                    c.plot(
                        &[(l + 4., 602.), (l + 8., 606.), (l + 12., 602.)],
                        1.5,
                        col,
                        None,
                    );
                    c.label(l + 23., 604., 38., 14., INK, "托盘");
                }
                _ => {
                    c.ring(l + 8., 604., 7.6, 1.5, col);
                    c.dot(l + 8., 600.5, 1.1, col);
                    c.line(l + 8., 604., l + 8., 608., 1.6, col);
                    c.label(l + 22., 604., 62., 14., INK, "读数来源");
                }
            }
        }
        let down = self.feedback.down(PAUSE);
        let heat = self.heat(PAUSE);
        if heat + down > 0. {
            c.rect(
                712. + down * 2.,
                583. + down * 2.,
                92. - down * 4.,
                42. - down * 4.,
                10.,
                tint(tint(BG, 0xe0efeb, heat), 0xb5ddd1, down),
            );
        }
        if self.paused {
            c.center(720., 604., 24., 14., INK, "▶");
        } else {
            for x in [727., 733.] {
                c.rect(x, 598., 3., 12., 1., INK);
            }
        }
        c.label(
            748.,
            604.,
            49.,
            14.,
            INK,
            if self.paused { "继续" } else { "暂停" },
        );
        c.rect(
            814.,
            583.,
            147.,
            42.,
            13.,
            tint(0x155c57, 0x007c6b, self.heat(SAVE)),
        );
        c.line(844., 595., 844., 606., 1.6, WHITE);
        c.plot(
            &[(839., 602.), (844., 607.), (849., 602.)],
            1.6,
            WHITE,
            None,
        );
        c.plot(
            &[(837., 607.), (837., 611.), (851., 611.), (851., 607.)],
            1.6,
            WHITE,
            None,
        );
        c.text(865., 604., 85., 14., true, WHITE, "导出日志", 0);
        c.rect(993., 302., 3., 36., 1.5, 0xb7cbca);
        c.rect(476., 632., 48., 3., 1.5, 0xb7cbca);
        for j in [0., 5., 10.] {
            c.line(
                982. + j,
                635.,
                995.,
                622. + j,
                1.,
                if self.hover == GRIP { BLUE } else { 0x9db2aa },
            );
        }
    }
    fn dashboard(&self, c: &Canvas) {
        let i = self.selected;
        let now = self.current_sample();
        let reviewing = self.review_sample();
        let s = reviewing.unwrap_or(&now);
        let end_idx = self.review_end();
        let end = &self.data[end_idx];
        let span = self.plot_span();

        c.text(
            272.,
            118.,
            425.,
            27.,
            true,
            INK,
            [
                "处理器",
                "物理内存",
                "磁盘吞吐量",
                "网络吞吐量",
                "图形处理器",
            ][i],
            0,
        );
        if reviewing.is_none() {
            let push = self.feedback.down(FRAME_VIEW);
            let y = 101. + 1.5 * push;
            c.rect(
                572.,
                y,
                149.,
                36.,
                10.,
                tint(0xeaf3f1, 0xd2e8e4, self.heat(FRAME_VIEW)),
            );
            c.plot(
                &[
                    (585., y + 21.),
                    (590., y + 21.),
                    (594., y + 11.),
                    (599., y + 25.),
                    (603., y + 16.),
                    (608., y + 16.),
                ],
                1.75,
                BLUE,
                None,
            );
            c.center(
                610.,
                y + 18.,
                103.,
                13.5,
                BLUE,
                if self.frames.active() {
                    "查看帧时间"
                } else {
                    "游戏帧时间"
                },
            );
        }
        let info = match i {
            0 => self.detail("处理器"),
            1 => self.detail("内存"),
            2 => "所有物理磁盘的读取与写入总速率",
            3 => "活动物理网卡的接收与发送总速率",
            _ => s.gpu_label(),
        };
        let info = match i {
            1 => format!("{info}    ·    {}", self.ram.rate()),
            4 if reviewing.is_some() && s.reading(4).status == Status::Disabled => {
                "所选时刻未开启 GPU 监控".into()
            }
            4 if reviewing.is_some() && s.reading(4).value.is_none() => {
                "所选时刻没有显卡读数".into()
            }
            4 if reviewing.is_none() && !self.monitor.enabled() => "监控已关闭".into(),
            4 if self.paused && s.reading(4).value.is_none() => {
                "采样已暂停，继续后将重新读取显卡数据".into()
            }
            4 if s.reading(4).status == Status::Loading => "正在读取显卡数据".into(),
            4 if s.reading(4).value.is_none() => "GPU 监控已开启，其他指标仍在记录。".into(),
            4 if s.gpu_windows && s.gpu_name.is_none() => "Windows 最忙引擎  ·  同卡显存".into(),
            4 if s.gpu_windows => format!("{info}  ·  Windows 最忙引擎  ·  同卡显存"),
            4 => format!(
                "{info}    ·    核心 {}    ·    显存 {}",
                crate::tools_view::mhz(s.gpu_mhz),
                crate::tools_view::mhz(s.gpu_mem_mhz)
            ),
            _ => info.to_owned(),
        };
        c.label(273., 157., 682., 14., MUTE, &info);
        if i != 4 || self.monitor.enabled() || reviewing.is_some() {
            self.time_picker(c);
        }
        if reviewing.is_some() {
            c.rect(446., 100., 277., 38., 11., 0xe6f3ef);
            c.text(
                459.,
                119.,
                140.,
                14.,
                true,
                BLUE,
                &format!("回看  {}.{:03}", clock(&s.time), s.time.wMilliseconds),
                0,
            );
            c.rect(
                598.,
                103.,
                122.,
                32.,
                9.,
                tint(0x16655e, 0x0d4642, self.heat(LIVE)),
            );
            c.center(
                598.,
                119.,
                122.,
                14.,
                WHITE,
                if self.paused {
                    "返回最新"
                } else {
                    "返回实时"
                },
            );
        }
        if i == 4 && reviewing.is_none() && !self.monitor.enabled() {
            c.rect(273., 202., 686., 315., 20., 0xe8f1eb);
            identity::mark(c, 320., 261., 1.5, BLUE);
            c.text(320., 324., 520., 23., true, INK, "按需监控显卡", 0);
            c.label(
                320.,
                364.,
                610.,
                15.,
                MUTE,
                "多显卡时自动跟随最忙引擎，监控可能唤醒独显。",
            );
            c.rect(
                320.,
                411.,
                164.,
                44.,
                12.,
                if self.hover == GPU { RAIL } else { BLUE },
            );
            c.center(320., 433., 164., 15., WHITE, "开启 GPU 监控");
            return;
        }
        let (mut sum, mut peak, mut n, mut strongest) = (0., 0f64, 0, 0f64);
        let mut earliest = end.tick;
        for a in self
            .data
            .iter()
            .take(end_idx + 1)
            .rev()
            .take_while(|a| end.tick.duration_since(a.tick).as_secs_f64() <= span)
        {
            let v = a.value(i);
            if v.is_finite() {
                earliest = a.tick;
                sum += v;
                n += 1;
                peak = peak.max(v);
                if i == 2 {
                    strongest = strongest.max(a.read.max(a.write));
                }
            }
        }
        if i == 4 && n == 0 && reviewing.is_none() {
            let (title, detail) = if self.paused {
                ("采样已暂停", "点击底栏的「继续」，即可重新读取显卡负载。")
            } else if s.reading(4).status == Status::Loading {
                ("等待首组读数", "采样完成后，负载曲线会自动显示在这里。")
            } else {
                (
                    "系统或驱动暂未提供显卡读数",
                    "StillMeter 会自动重试。你可以在底栏查看「读数来源」。",
                )
            };
            c.text(269., 222., 180., 42., true, MUTE, "—", 0);
            c.label(485., 235., 135., 14., BLUE, "关闭监控");
            c.rect(273., 283., 686., 216., 16., 0xeff4f5);
            metric_icon(c, 4, 313., 320., BLUE);
            c.text(312., 374., 585., 21., true, INK, title, 0);
            c.label(312., 416., 620., 15., MUTE, detail);
            return;
        }
        let ceiling = bound(i, if i == 2 { strongest } else { peak });
        let (num, unit) = val(i, s.value(i));
        let nw = c.text(269., 222., 244., 60., true, INK, &num, 0);
        c.label(
            278. + nw,
            234.,
            100.,
            if unit == "%" { 26. } else { 18. },
            MUTE,
            unit,
        );
        let stats = match i {
            1 => [
                ("已使用", format!("{} GiB", number(s.used / GIB))),
                ("可用", format!("{} GiB", number((s.total - s.used) / GIB))),
            ],
            2 => [("读取", compact(2, s.read)), ("写入", compact(2, s.write))],
            3 => [("接收", compact(3, s.down)), ("发送", compact(3, s.up))],
            4 if s.gpu_windows => [
                ("专用显存", gpu_memory(s.windows_memory.dedicated)),
                ("共享显存", gpu_memory(s.windows_memory.shared)),
            ],
            4 => [
                ("核心温度", format!("{} °C", number(s.temp))),
                ("已用显存", format!("{} GiB", number(s.vram / GIB))),
            ],
            _ => [
                if s.measured_mhz().is_finite() {
                    (
                        if reviewing.is_some() {
                            "本次最高频率"
                        } else {
                            "本次最高频率  ›"
                        },
                        crate::tools_view::ghz(s.measured_mhz()),
                    )
                } else {
                    (
                        if reviewing.is_some() {
                            "最忙逻辑处理器"
                        } else {
                            "最忙逻辑处理器  ›"
                        },
                        compact(0, s.native.busiest()),
                    )
                },
                (
                    "平均 / 峰值",
                    format!(
                        "{} / {}",
                        compact(0, sum / n as f64),
                        compact(0, if n == 0 { f64::NAN } else { peak })
                    ),
                ),
            ],
        };
        let heat = self.heat(crate::tools_view::CPU_DETAIL);
        if i == 0 && reviewing.is_none() && heat > 0. {
            c.rect(629., 185., 162., 76., 12., tint(BG, 0xdff1ed, heat));
        }
        c.rect(617., 197., 1., 52., 0., LINE);
        for (j, (name, v)) in stats.iter().enumerate() {
            let x = 642. + j as f32 * 166.;
            if i == 2 {
                c.dot(x + 4., 204., 3.4, if j == 0 { BLUE } else { 0xa3602b });
                c.label(x + 15., 204., 126., 13., MUTE, name);
            } else {
                c.label(x, 204., 144., 13., MUTE, name);
            }
            c.text(x, 236., 154., 21., true, INK, v, 0);
        }
        if i == 4 && reviewing.is_none() {
            c.label(485., 235., 135., 14., BLUE, "关闭监控");
        }
        for j in 0..=4 {
            let y = 288. + j as f32 * 51.;
            c.line(278., y, 898., y, 0.8, 0xe1e8ea);
            let tick = ceiling * (4 - j) as f64 / 4.;
            let t = if i == 2 || i == 3 {
                if j == 4 {
                    "0".into()
                } else {
                    compact(i, tick)
                        .replace("iB/s", "")
                        .replace("B/s", "")
                        .replace(".0 ", " ")
                        .replace(' ', "")
                }
            } else {
                format!("{tick:.0}%")
            };
            c.right(901., y, 56., 12., MUTE, &t);
            let sec = (span * (4 - j) as f64 / 4.).round() as u64;
            let t = if reviewing.is_some() {
                let t = end.time;
                let total = (u64::from(t.wHour) * 3600
                    + u64::from(t.wMinute) * 60
                    + u64::from(t.wSecond)
                    + 86400
                    - sec)
                    % 86400;
                format!(
                    "{:02}:{:02}:{:02}",
                    total / 3600,
                    total / 60 % 60,
                    total % 60
                )
            } else if j == 4 {
                if self.paused {
                    "暂停".into()
                } else {
                    "现在".into()
                }
            } else if sec < 60 {
                format!("{sec} 秒前")
            } else if sec % 60 == 0 {
                format!("{} 分前", sec / 60)
            } else {
                format!("{}分{}秒", sec / 60, sec % 60)
            };
            c.center(238. + j as f32 * 155., 512., 80., 12., MUTE, &t);
        }
        if i == 2 {
            for k in [5, 6] {
                self.graph(c, k, [278., 288., 620., 204.], span, ceiling, true);
            }
        } else {
            self.graph(c, i, [278., 288., 620., 204.], span, ceiling, true);
        }
        let current = s.reading(i);
        if n > 0 {
            let age = end
                .tick
                .duration_since(earliest)
                .as_secs_f64()
                .round()
                .max(1.) as u64;
            let duration = if age >= 60 {
                format!("{} 分 {} 秒", age / 60, age % 60)
            } else {
                format!("{} 秒", age)
            };
            let note = if self.hover == PLOT
                && reviewing.is_none()
                && self.point_at(self.mouse, span).is_none()
            {
                "此处没有有效读数，移到曲线有记录的位置查看".to_owned()
            } else if reviewing.is_some() {
                if current.value.is_none() {
                    "此刻该项无读数  ·  拖动游标查看其他时刻".to_owned()
                } else if self.paused {
                    "左侧同步显示所选时刻  ·  采样已暂停".to_owned()
                } else {
                    "左侧同步显示所选时刻  ·  后台仍在采样".to_owned()
                }
            } else if current.value.is_none() {
                current.status.reason().to_owned()
            } else if n == 1 {
                if self.range == 0
                    && self.interval >= 30_000
                    && self
                        .data
                        .iter()
                        .rev()
                        .skip_while(|p| end.tick.duration_since(p.tick).as_secs_f64() <= span)
                        .take_while(|p| end.tick.duration_since(p.tick).as_secs() <= RANGES[1])
                        .any(|p| p.value(i).is_finite())
                {
                    "当前仅有一个采样点，切到 5 分钟查看更长趋势".to_owned()
                } else if self.paused {
                    "当前仅有一个采样点，继续采样后可查看趋势".to_owned()
                } else {
                    "当前仅有一个采样点，等待下一次采样".to_owned()
                }
            } else {
                if span < RANGES[self.range] as f64 {
                    format!(
                        "已记录 {duration}    ·    自动扩展至 {} 分钟    ·    拖动回看",
                        RANGES[self.range] / 60
                    )
                } else {
                    format!("记录跨度 {duration}    ·    点击或拖动曲线回看")
                }
            };
            c.label(
                276.,
                547.,
                if reviewing.is_some() { 319. } else { 480. },
                13.,
                MUTE,
                &note,
            );
            c.rect(
                765.,
                531.,
                194.,
                32.,
                9.,
                tint(0xe7f2ef, 0xd0e7e2, self.heat(PEAK)),
            );
            c.center(
                765.,
                547.,
                194.,
                13.5,
                BLUE,
                &format!(
                    "定位{}峰值   {}   ›",
                    if i == 2 { "总" } else { "" },
                    compact(i, peak)
                ),
            );
        }
        if reviewing.is_some() {
            c.rect(
                602.,
                531.,
                153.,
                32.,
                9.,
                tint(0xe5efed, 0xcce4de, self.heat(AT_TIME)),
            );
            c.center(602., 547., 153., 13.5, BLUE, "当时的程序  ›");
        }
        if n == 0 {
            let hint = if current.status == Status::Loading {
                if self.paused {
                    "已暂停，继续采样后可查看曲线"
                } else {
                    "正在获取首组读数，收到后将自动绘制曲线"
                }
            } else if current.value.is_none() {
                current.status.reason()
            } else if self.data.len() < 3 {
                "正在采集，请稍候…"
            } else {
                "当前计数器未提供数据，请检查设备或系统性能计数器。"
            };
            c.rect(364., 361., 453., 54., 11., BG);
            c.center(364., 388., 453., 14., MUTE, hint);
        }
    }
    fn detail(&self, label: &str) -> &str {
        self.hardware
            .iter()
            .find(|r| r.0 == label)
            .map(|r| r.1.as_str())
            .unwrap_or("正在读取设备信息…")
    }
    fn inventory(&self, c: &Canvas) {
        c.text(272., 113., 300., 25., true, INK, "本机硬件", 0);
        c.rect(
            845.,
            94.,
            113.,
            37.,
            10.,
            if self.hover == 34 { 0xd7eae0 } else { 0xe6efe9 },
        );
        c.center(845., 112., 113., 14., BLUE, "重新识别");
        c.clip(264., 146., 698., 400.);
        for (j, (k, v)) in self.hardware.iter().enumerate() {
            let y = 146. + j as f32 * 50. - self.hwscroll.pos;
            c.rect(268., y, 690., 1., 0., LINE);
            c.label(274., y + 25., 121., 14., MUTE, k);
            c.text(
                402.,
                y + 25.,
                552.,
                if v.chars().count() > 58 { 12. } else { 14. },
                true,
                INK,
                v,
                0,
            );
        }
        c.unclip();
        self.hwscroll.draw(c, self.hover == BAR);
    }
    // A drawer reflows at natural type sizes instead of cropping dashboard controls.
    fn drawer_cells(&self) -> Vec<(usize, [f32; 4])> {
        let (w, h) = self.extent;
        let mut cells = Vec::with_capacity(5);
        if h >= 326. && w < 550. {
            let step = (h - 68.) / 5.;
            for i in 0..5 {
                cells.push((i, [12., 53. + step * i as f32, w - 24., step - 4.]));
            }
        } else {
            let all = [0, 1, 2, 3, 4];
            let short = [0, 1, if self.monitor.enabled() { 4 } else { 3 }];
            let indices: &[usize] = if w >= 550. { &all } else { &short };
            let step = (w - 24.) / indices.len() as f32;
            for (j, &i) in indices.iter().enumerate() {
                cells.push((
                    i,
                    [12. + step * j as f32, 54., step - 3., (h - 69.).min(132.)],
                ));
            }
        }
        cells
    }

    pub fn drawer_hit(&self, x: f32, y: f32) -> usize {
        let (w, _) = self.extent;
        if (9.0..=47.0).contains(&y) {
            if x > w - 48. {
                return CLOSE;
            }
            if x > w - 122. {
                return EXPAND;
            }
        }
        for (i, [l, top, width, height]) in self.drawer_cells() {
            if (l..l + width).contains(&x) && (top..top + height).contains(&y) {
                return i;
            }
        }
        NONE
    }

    fn drawer_view(&self, c: &Canvas) {
        let (w, h) = self.extent;
        let s = self.current_sample();
        c.rect(0., 0., w, h, 0., 0xeff4f5);
        c.logo(16., 12., 32.);
        c.text(
            55.,
            28.,
            132.,
            17.,
            true,
            INK,
            if self.paused && w <= 405. {
                "已暂停"
            } else {
                "StillMeter"
            },
            0,
        );
        if w > 405. || self.paused {
            let (label, col) = if self.paused {
                ("已暂停", 0xc37a2b)
            } else {
                ("监控中", BLUE)
            };
            c.dot(172., 28., 3.6, col);
            if w > 405. {
                c.label(182., 28., 78., 13., MUTE, label);
            } else {
                c.rect(12., h - 5., w - 24., 3., 1.5, col);
            }
        }
        c.rect(
            w - 121.,
            12.,
            72.,
            32.,
            10.,
            tint(0xddece8, 0xc4e0d9, self.heat(EXPAND)),
        );
        c.center(w - 121., 28., 72., 13., BLUE, "展开  ↗");
        c.center(
            w - 46.,
            28.,
            34.,
            19.,
            tint(MUTE, 0xb63c30, self.heat(CLOSE)),
            "×",
        );
        let vertical = h >= 326. && w < 550.;
        for (i, [x, y, width, height]) in self.drawer_cells() {
            let heat = self.heat(i);
            let color = PALETTE[i];
            let disabled = i == 4 && !self.monitor.enabled();
            let value = if disabled {
                "未开启".to_owned()
            } else {
                compact(i, s.value(i))
            };
            c.rect(x, y, width, height, 11., tint(WHITE, 0xe0f1ed, heat));
            if vertical {
                let cy = y + height * 0.5;
                metric_icon(c, i, x + 16., cy - 8., color);
                c.label(x + 42., cy, 58., 14., INK, NAMES[i]);
                c.right(
                    x + width - 139.,
                    cy,
                    123.,
                    if matches!(i, 2 | 3) { 15. } else { 19. },
                    INK,
                    &value,
                );
                if !disabled {
                    let peak = self
                        .data
                        .iter()
                        .rev()
                        .take(64)
                        .map(|p| p.value(i))
                        .fold(0., f64::max);
                    self.graph(
                        c,
                        i,
                        [x + 99., cy - 13., width - 239., 26.],
                        20.,
                        bound(i, peak),
                        false,
                    );
                }
            } else {
                c.dot(x + 14., y + 17., 3.4, color);
                c.label(x + 24., y + 17., width - 30., 14., INK, NAMES[i]);
                let size = if matches!(i, 2 | 3) && width < 137. {
                    13.
                } else if width < 134. {
                    19.
                } else {
                    21.
                };
                c.text(x + 10., y + 43., width - 15., size, true, INK, &value, 0);
                if height > 72. && !disabled {
                    let peak = self
                        .data
                        .iter()
                        .rev()
                        .take(64)
                        .map(|p| p.value(i))
                        .fold(0., f64::max);
                    self.graph(
                        c,
                        i,
                        [x + 11., y + 60., width - 22., height - 69.],
                        20.,
                        bound(i, peak),
                        false,
                    );
                }
            }
        }
        if !vertical && h >= 258. {
            let top = 194.;
            let i = self.selected;
            let span = RANGES[self.range] as f64;
            let peak = self
                .data
                .iter()
                .rev()
                .take_while(|p| s.tick.saturating_duration_since(p.tick).as_secs_f64() <= span)
                .map(|p| p.value(i))
                .fold(0., f64::max);
            c.rect(12., top, w - 24., h - top - 15., 13., WHITE);
            c.text(29., top + 22., 90., 14., true, PALETTE[i], NAMES[i], 0);
            c.right(
                w - 212.,
                top + 22.,
                182.,
                13.,
                MUTE,
                &format!("最近 {} 分钟", RANGES[self.range] / 60),
            );
            if h >= 290. && !(i == 4 && !self.monitor.enabled()) {
                let plot = [29., top + 44., w - 58., h - top - 75.];
                c.line(29., h - 31., w - 29., h - 31., 1., LINE);
                self.graph(c, i, plot, span, bound(i, peak), false);
            }
        }
        c.rect(w * 0.5 - 24., h - 9., 48., 3., 1.5, 0x9ab4b1);
        c.rect(w - 8., h * 0.5 - 15., 3., 30., 1.5, 0x9ab4b1);
    }
    pub fn draw(&self, c: &Canvas) {
        if self.docked {
            return self.draw_dock(c);
        }
        if self.mini {
            return self.mini_view(c);
        }
        if self.drawer() {
            return self.drawer_view(c);
        }
        self.frame(c);
        if self.tools_page == crate::tools_view::MEMORY_TAB {
            self.draw_memory_manager(c);
        } else if self.tools_page == crate::tools_view::SENSOR_TAB {
            self.draw_sensor_page(c);
        } else if let Some(ref p) = self.panel {
            p.draw(
                c,
                &self.closed,
                self.hover,
                &self.cleaner,
                self.frames.active(),
            );
        } else if self.device {
            self.inventory(c)
        } else {
            self.dashboard(c)
        }
        if let Some(ref s) = self.settings {
            s.draw(c);
        }
        if let Some(ref p) = self.welcome {
            identity::welcome(c, p, self.hover);
        }
        if let Some(ref d) = self.dialog {
            d.draw(c, self);
        }
    }
}

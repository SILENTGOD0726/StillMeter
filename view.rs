use crate::{canvas::*, identity, monitor::*, App};
pub const W: i32 = 1000;
pub const H: i32 = 640;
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
        (765..=863, 12..=60) => SIZE,
        (895..=938, 5..=62) => MIN,
        (939..=993, 5..=62) => CLOSE,
        (16..=217, 519..=571) => RATE,
        (17..=216, 579..=629) => 33,
        (723..=807, 581..=626) => PAUSE,
        (814..=961, 581..=626) => SAVE,
        (978..=1000, 618..=640) => GRIP,
        (738..=959, 100..=139) => 5 + ((x - 738) / 74) as usize,
        (278..=897, 284..=494) => PLOT,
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
impl App {
    // Keep real timestamps, break lines across pauses and unavailable readings.
    fn graph(&self, c: &Canvas, i: usize, rect: [f32; 4], span: f64, ceiling: f64, large: bool) {
        let [x, y, w, h] = rect;
        let end = self.data.back().unwrap().tick;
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
        for s in self.data.iter().rev() {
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
            if !v.is_finite() || gap {
                c.plot(&path, if large { 2.15 } else { 1.55 }, col, fill);
                path.clear();
            }
            gap = s.gap;
            if !v.is_finite() {
                continue;
            }
            let p = (
                x + w * (1. - (age / span) as f32),
                y + h * (1. - (v / ceiling).clamp(0., 1.) as f32),
            );
            path.push(p);
            if large
                && i != 5
                && self.hover == PLOT
                && tip.map_or(true, |(u, _, _): (f32, f32, &Sample)| {
                    (p.0 - self.mouse).abs() < (u - self.mouse).abs()
                })
            {
                tip = Some((p.0, p.1, s));
            }
        }
        c.plot(&path, if large { 2.15 } else { 1.55 }, col, fill);
        let last = self.current_sample();
        let v = if i == 5 {
            last.read
        } else if i == 6 {
            last.write
        } else {
            last.value(i)
        };
        if v.is_finite() {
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
            let left = (px - 84.).clamp(x, x + w - 168.);
            let ty = if py < y + 60. { py + 13. } else { py - 46. };
            c.rect(left, ty, 168., 32., 8., INK);
            c.center(
                left,
                ty + 16.,
                168.,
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
        c.rect(0., 0., 354., 70., 0., WHITE);
        let s = self.current_sample();
        for (j, i) in [0, 1, if self.monitor.enabled() { 4 } else { 3 }]
            .iter()
            .copied()
            .enumerate()
        {
            let x = 15. + j as f32 * 98.;
            c.dot(x + 3., 21., 3., PALETTE[i]);
            c.label(x + 12., 21., 74., 12., MUTE, NAMES[i]);
            c.text(
                x,
                44.,
                93.,
                if i == 3 { 14. } else { 18. },
                true,
                INK,
                &compact(i, s.value(i)),
                0,
            );
        }
        c.center(
            300.,
            34.,
            26.,
            18.,
            if self.hover == SIZE { BLUE } else { MUTE },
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
        }
    }
    pub fn moving_controls(&self, c: &Canvas) {
        let area = self.route().tab;
        if self.motion.range_only {
            self.time_picker(c);
        } else {
            if area == 0 {
                c.rect(2., 96., 230., 414., 0., 0xeff4f5);
                self.rail(c, area, &self.current_sample());
            }
            c.rect(254., 12., 492., 47., 0., BG);
            self.tabs(c, area);
        }
    }
    fn rail(&self, c: &Canvas, area: usize, s: &Sample) {
        let span = s
            .tick
            .saturating_duration_since(self.data.front().unwrap().tick)
            .as_secs_f64()
            .clamp(5., 60.);
        if area == 0 {
            let top = 103. + self.selected as f32 * 81. + self.motion.offset[1];
            c.rect(12., top + 2., 209., 73., 15., 0xe0e8ea);
            c.rect(12., top, 209., 73., 15., WHITE);
        }
        for j in 0..5 {
            let y = 99. + j as f32 * 81.;
            let chosen = j == self.selected && area == 0;
            if !chosen && self.hover == j {
                c.rect(13., y + 5., 207., 71., 14., 0xe4ecee);
            }
            let disabled = j == 4 && !self.monitor.enabled();
            let col = if disabled { MUTE } else { PALETTE[j] };
            metric_icon(c, j, 29., y + 19., col);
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
                "未开启".into()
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
        c.rect(tab_x + 3., 16., 90., 38., 12., 0xe1efed);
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
            if self.hover == id && !active {
                c.rect(x + 2., 16., 92., 38., 10., 0xf0f4f5);
            }
            c.text(
                x,
                36.,
                96.,
                15.,
                active,
                if active { BLUE } else { MUTE },
                name,
                1,
            );
        }
    }
    fn time_picker(&self, c: &Canvas) {
        c.rect(738., 99., 222., 39., 12., 0xecf0f2);
        let sel = 741. + 74. * self.range as f32 + self.motion.offset[2];
        c.rect(sel, 103., 68., 32., 9., 0xd9e1e4);
        c.rect(sel, 102., 68., 32., 9., WHITE);
        for (j, name) in ["1 分钟", "5 分钟", "15 分钟"].iter().enumerate() {
            let x = 738. + j as f32 * 74.;
            c.text(
                x,
                118.,
                74.,
                13.,
                j == self.range,
                if j == self.range || self.hover == j + 5 {
                    BLUE
                } else {
                    MUTE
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
        c.label(90., 60., 136., 12., MUTE, "性能监视器  3.0");
        c.rect(23., 88., 186., 1., 0., 0xdce5e7);
        self.rail(c, area, &s);
        c.rect(23., 514., 186., 1., 0., 0xdce5e7);
        for (id, y) in [(RATE, 545.), (33, 602.)] {
            if self.hover == id {
                c.rect(13., y - 20., 207., 40., 11., 0xe1e9eb);
            }
        }
        c.ring(37., 545., 8., 1.45, MUTE);
        c.plot(&[(37., 540.), (37., 545.), (41., 547.)], 1.4, MUTE, None);
        c.label(58., 545., 86., 14., INK, "采样间隔");
        c.right(
            127.,
            545.,
            60.,
            13.,
            MUTE,
            &crate::sampling::display(self.interval),
        );
        c.plot(
            &[(197., 543.), (201., 547.), (205., 543.)],
            1.35,
            MUTE,
            None,
        );
        c.ring(37., 602., 8., 1.45, MUTE);
        c.dot(37., 598., 1.05, MUTE);
        c.rect(36.2, 601., 1.6, 5.5, 0.8, MUTE);
        c.label(58., 602., 128., 14., INK, "关于与更新");
        c.plot(
            &[(199., 598.), (203., 602.), (199., 606.)],
            1.35,
            MUTE,
            None,
        );
        self.tabs(c, area);
        c.rect(260., 70., 708., 1., 0., LINE);
        for (id, x, w) in [(SIZE, 765., 98.), (MIN, 895., 42.), (CLOSE, 943., 43.)] {
            if self.hover == id {
                c.rect(
                    x,
                    16.,
                    w,
                    38.,
                    9.,
                    if id == CLOSE { 0xffe6df } else { 0xe6eeea },
                );
            }
        }
        c.rect(776., 28., 19., 15., 4., MUTE);
        c.rect(777.5, 29.5, 16., 12., 2.5, BG);
        c.rect(785., 35., 8., 6., 1., MUTE);
        c.label(805., 35., 57., 14., INK, "迷你窗");
        c.rect(879., 25., 1., 20., 0., LINE);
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
        c.label(
            362.,
            604.,
            320.,
            13.,
            MUTE,
            &format!("{}     /     {} 条记录", clock(&s.time), self.data.len()),
        );
        if self.hover == PAUSE {
            c.rect(712., 583., 92., 42., 10., 0xe9f1eb);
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
            if self.hover == SAVE {
                0x105746
            } else {
                0x155c57
            },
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
        let s = self.current_sample();
        let span = RANGES[self.range] as f64;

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
        let info = match i {
            0 => self.detail("处理器"),
            1 => self.detail("内存"),
            2 => "所有物理磁盘的读取与写入总速率",
            3 => "活动物理网卡的接收与发送总速率",
            _ => self.detail("显卡 1"),
        };
        let info = match i {
            1 => format!("{info}    ·    {}", self.ram.rate()),
            4 if self.monitor.enabled() => format!(
                "{info}    ·    核心 {}    ·    显存 {}",
                crate::tools_view::mhz(s.gpu_mhz),
                crate::tools_view::mhz(s.gpu_mem_mhz)
            ),
            _ => info.to_owned(),
        };
        c.label(273., 157., 682., 14., MUTE, &info);
        self.time_picker(c);
        if i == 4 && !self.monitor.enabled() {
            c.rect(273., 202., 686., 315., 20., 0xe8f1eb);
            identity::mark(c, 320., 261., 1.5, BLUE);
            c.text(320., 324., 520., 23., true, INK, "按需监控 NVIDIA 显卡", 0);
            c.label(
                320.,
                364.,
                610.,
                15.,
                MUTE,
                "通过驱动读取利用率、温度和显存。开启后可能唤醒独显，增加功耗。",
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
        let (mut sum, mut peak, mut n) = (0., 0f64, 0);
        for a in self
            .data
            .iter()
            .rev()
            .take_while(|a| s.tick.duration_since(a.tick).as_secs_f64() <= span)
        {
            let v = a.value(i);
            if v.is_finite() {
                sum += v;
                n += 1;
                peak = peak.max(v);
            }
        }
        let mut ceiling = bound(i, peak);
        if i == 2 {
            let strongest = self
                .data
                .iter()
                .rev()
                .take_while(|a| s.tick.duration_since(a.tick).as_secs_f64() <= span)
                .map(|a| a.read.max(a.write))
                .fold(0., f64::max);
            ceiling = bound(i, strongest);
        }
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
            4 => [
                ("核心温度", format!("{} °C", number(s.temp))),
                ("已用显存", format!("{} GiB", number(s.vram / GIB))),
            ],
            _ => [
                if s.cpu_mhz.is_finite() {
                    ("本次最高频率  ›", crate::tools_view::ghz(s.cpu_mhz))
                } else {
                    ("最忙逻辑处理器  ›", compact(0, s.native.busiest()))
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
        if i == 0 && self.hover == crate::tools_view::CPU_DETAIL {
            c.rect(629., 185., 162., 76., 12., 0xeaf3f2);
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
        if i == 4 {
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
            let sec = RANGES[self.range] * (4 - j) / 4;
            let t = if j == 4 {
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
            c.center(238. + j as f32 * 155., 523., 80., 12., MUTE, &t);
        }
        if i == 2 {
            for k in [5, 6] {
                self.graph(c, k, [278., 288., 620., 204.], span, ceiling, true);
            }
        } else {
            self.graph(c, i, [278., 288., 620., 204.], span, ceiling, true);
        }
        let current = s.reading(i);
        if n == 0 || current.value.is_none() {
            let hint = if current.value.is_none() {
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
    pub fn draw(&self, c: &Canvas) {
        if self.docked {
            return self.draw_dock(c);
        }
        if self.mini {
            return self.mini_view(c);
        }
        self.frame(c);
        if self.tools_page == crate::tools_view::MEMORY_TAB {
            self.draw_memory_manager(c);
        } else if self.tools_page == crate::tools_view::SENSOR_TAB {
            self.draw_sensor_page(c);
        } else if let Some(ref p) = self.panel {
            p.draw(c, &self.closed, self.hover, &self.cleaner);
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
            d.draw(c, self.hover);
        }
    }
}

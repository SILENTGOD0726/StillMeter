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
pub const RAIL: u32 = 0x103a33;
pub const JADE: u32 = 0x8ee2be;
pub const GOLD: u32 = 0xe2c887;
pub const BG: u32 = 0xf7f9f6;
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
        (264..=569, 10..=66) => [31, 30, 32][(x - 264) as usize / 102],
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
    if i == 2 || i == 3 {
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
            PALETTE[i]
        } else if i == self.selected {
            GOLD
        } else {
            JADE
        };
        let fill = large.then_some((y, y + h));
        let mut tip = None;
        for s in self.data.iter().rev() {
            let age = end.duration_since(s.tick).as_secs_f64();
            if age > span {
                break;
            }
            let v = s.value(i);
            if !v.is_finite() || gap {
                c.plot(&path, if large { 2.4 } else { 1.65 }, col, fill);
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
                && self.hover == PLOT
                && tip.map_or(true, |(u, _, _): (f32, f32, &Sample)| {
                    (p.0 - self.mouse).abs() < (u - self.mouse).abs()
                })
            {
                tip = Some((p.0, p.1, s));
            }
        }
        c.plot(&path, if large { 2.4 } else { 1.65 }, col, fill);
        let v = self.data.back().unwrap().value(i);
        if v.is_finite() {
            let py = y + h * (1. - (v / ceiling).clamp(0., 1.) as f32);
            if large {
                c.dot(x + w, py, 6., WHITE);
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
                &format!("{}    {}", clock(&s.time), compact(i, s.value(i))),
            );
        }
    }
    fn mini_view(&self, c: &Canvas) {
        c.rect(0., 0., 354., 70., 0., WHITE);
        let s = self.data.back().unwrap();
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
    fn frame(&self, c: &Canvas) {
        let s = self.data.back().unwrap();
        let area = if self.panel.is_some() {
            1
        } else if self.device {
            2
        } else {
            0
        };
        c.rect(0., 0., 1000., 640., 0., BG);
        c.rect(0., 0., 234., 640., 0., RAIL);
        identity::mark(c, 27., 31., 1.02, GOLD);
        c.text(77., 41., 152., 23., true, 0xf9f7e9, "StillMeter", 0);
        c.rect(25., 79., 184., 1., 0., 0x30554b);
        for j in 0..5 {
            let y = 99. + j as f32 * 81.;
            let chosen = j == self.selected && area == 0;
            if chosen || self.hover == j {
                let top = y + 4. + if chosen { self.slide } else { 0. };
                c.rect(
                    15.,
                    top,
                    204.,
                    73.,
                    14.,
                    if chosen { 0x235449 } else { 0x1b493e },
                );
                if chosen {
                    c.rect(15., top + 21., 3.5, 31., 1.7, GOLD);
                }
            }
            let disabled = j == 4 && !self.monitor.enabled();
            let col = if disabled {
                0x9ab7aa
            } else if chosen {
                GOLD
            } else {
                0xd9e6de
            };
            c.text(32., y + 25., 102., 14., true, col, NAMES[j], 0);
            let v = if disabled {
                "未开启".to_owned()
            } else {
                compact(j, s.value(j))
            };
            c.text(
                31.,
                y + 52.,
                110.,
                if j == 2 || j == 3 || disabled {
                    15.
                } else {
                    19.
                },
                !disabled,
                if disabled { col } else { WHITE },
                &v,
                0,
            );
            if disabled {
                c.rect(162., y + 30., 35., 20., 10., 0x43665b);
                c.dot(172., y + 40., 7., 0xd2e1d8);
            } else {
                let max = self
                    .data
                    .iter()
                    .rev()
                    .take_while(|a| s.tick.duration_since(a.tick).as_secs_f64() <= 60.)
                    .map(|a| a.value(j))
                    .fold(0., f64::max);
                self.graph(c, j, [141., y + 24., 59., 32.], 60., bound(j, max), false);
            }
        }
        c.rect(25., 513., 184., 1., 0., 0x30554b);
        for (id, y) in [(RATE, 545.), (33, 602.)] {
            if self.hover == id {
                c.rect(15., y - 20., 204., 40., 10., 0x204c41);
            }
        }
        c.ring(37., 545., 8., 1.6, JADE);
        c.plot(&[(37., 540.), (37., 545.), (41., 547.)], 1.5, JADE, None);
        c.label(58., 545., 90., 14., 0xe2ede4, "采样间隔");
        c.right(
            131.,
            545.,
            60.,
            13.,
            JADE,
            &crate::sampling::display(self.interval),
        );
        c.plot(&[(199., 543.), (203., 547.), (207., 543.)], 1.3, JADE, None);
        c.logo(24., 585., 34.);
        c.label(66., 602., 122., 14., 0xe5eee9, "关于与更新");
        c.plot(
            &[(199., 598.), (203., 602.), (199., 606.)],
            1.3,
            0xbfd1c5,
            None,
        );
        for (j, name) in ["实时监控", "程序占用", "硬件信息"].iter().enumerate() {
            let x = 264. + j as f32 * 102.;
            let active = area == j;
            let id = [31, 30, 32][j];
            if self.hover == id && !active {
                c.rect(x + 2., 16., 92., 38., 10., 0xe7efeb);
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
            if active {
                c.rect(x + 19., 67., 58., 3., 1.5, BLUE);
            }
        }
        c.rect(234., 70., 766., 1., 0., LINE);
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
        c.rect(234., 569., 766., 71., 0., WHITE);
        c.rect(234., 569., 766., 1., 0., LINE);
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
            &format!("{}     ·     {} 条记录", clock(&s.time), self.data.len()),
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
            11.,
            if self.hover == SAVE { 0x105746 } else { BLUE },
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
        let s = self.data.back().unwrap();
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
        c.label(273., 157., 682., 14., MUTE, info);
        c.rect(738., 99., 222., 39., 11., 0xe6ede9);
        for (j, name) in ["1 分钟", "5 分钟", "15 分钟"].iter().enumerate() {
            let x = 738. + j as f32 * 74.;
            if j == self.range {
                c.rect(x + 3., 103., 68., 32., 8., 0xd7e1da);
                c.rect(x + 3., 102., 68., 32., 8., WHITE);
            }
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
        let ceiling = bound(i, peak);
        let (num, unit) = val(i, s.value(i));
        let nw = c.text(269., 222., 244., 58., true, INK, &num, 0);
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
                ("平均使用率", compact(0, sum / n as f64)),
                ("峰值", compact(0, if n == 0 { f64::NAN } else { peak })),
            ],
        };
        for (j, (name, v)) in stats.iter().enumerate() {
            let x = 642. + j as f32 * 166.;
            c.label(x, 204., 144., 13., MUTE, name);
            c.text(x, 236., 154., 21., true, INK, v, 0);
        }
        if i == 4 {
            c.label(485., 235., 135., 14., BLUE, "关闭监控");
        }
        for j in 0..=4 {
            let y = 288. + j as f32 * 51.;
            c.line(278., y, 898., y, 0.9, 0xd6e2da);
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
        self.graph(c, i, [278., 288., 620., 204.], span, ceiling, true);
        if n < 2 {
            let hint = if self.data.len() < 3 {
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
        if self.mini {
            return self.mini_view(c);
        }
        self.frame(c);
        if let Some(ref p) = self.panel {
            p.draw(c, &self.closed, self.hover);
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

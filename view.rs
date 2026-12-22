use crate::{canvas::*, monitor::*, App};
pub const W: i32 = 850;
pub const H: i32 = 510;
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
pub const NONE: usize = 99;
pub fn hit(mini: bool, x: i32, y: i32) -> usize {
    if mini {
        return match (x, y) {
            (301..=326, 0..=69) => SIZE,
            (327..=353, 0..=69) => CLOSE,
            _ => NONE,
        };
    }
    match (x, y) {
        (14..=206, 72..=431) => ((y - 72) / 72) as usize,
        (621..=812, 81..=114) => 5 + (x - 621) as usize / 64,
        (506..=635, 10..=49) => 30,
        (643..=742, 10..=49) => SIZE,
        (755..=800, 0..=55) => MIN,
        (801..=849, 0..=55) => CLOSE,
        (19..=203, 455..=503) => RATE,
        (594..=675, 458..=498) => PAUSE,
        (688..=822, 458..=498) => SAVE,
        (253..=761, 214..=387) => PLOT,
        (255..=426, 124..=185) => GPU,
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
        let col = PALETTE[i];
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
    pub fn draw(&self, c: &Canvas) {
        if self.mini {
            return self.mini_view(c);
        }
        let i = self.selected;
        let s = self.data.back().unwrap();
        let span = RANGES[self.range] as f64;
        let off = !self.monitor.enabled();
        c.rect(0., 0., 850., 510., 0., WHITE);
        c.rect(0., 57., 220., 391., 0., 0xf6f8fa);
        c.rect(0., 56., 850., 1., 0., LINE);
        c.rect(219., 57., 1., 391., 0., LINE);
        c.logo(21., 9., 38.);
        c.text(69., 27., 132., 20., true, INK, "StillMeter", 0);
        if self.hover == 30 || self.panel.is_some() {
            c.rect(506., 11., 128., 34., 8., 0xe9f1ff);
        }
        for (j, h) in [8., 15., 11.].iter().enumerate() {
            c.rect(522. + j as f32 * 5., 35. - h, 3., *h, 1., BLUE);
        }
        c.label(
            546.,
            28.,
            85.,
            13.,
            if self.panel.is_some() { BLUE } else { INK },
            if self.panel.is_some() {
                "返回总览"
            } else {
                "程序占用"
            },
        );
        if self.hover == SIZE {
            c.rect(642., 11., 102., 34., 8., 0xf1f4f8);
        }
        c.rect(657., 21., 18., 14., 3., MUTE);
        c.rect(658.5, 22.5, 15., 11., 2., WHITE);
        c.rect(665., 27., 7., 5., 1., MUTE);
        c.label(682., 28., 58., 13., INK, "迷你窗");
        c.rect(751., 18., 1., 20., 0., LINE);
        if self.hover == MIN {
            c.rect(759., 10., 38., 36., 8., 0xf1f3f6);
        }
        if self.hover == CLOSE {
            c.rect(803., 10., 38., 36., 8., 0xffe9e9);
        }
        c.line(772., 28., 784., 28., 1.4, INK);
        for d in [-1., 1.] {
            c.line(822. - 5. * d, 23., 822. + 5. * d, 33., 1.4, INK);
        }
        if let Some(ref p) = self.panel {
            p.draw(c, &self.closed, self.hover);
        } else {
            for j in 0..5 {
                let y = 72. + j as f32 * 72.;
                if j == i || self.hover == j {
                    c.rect(
                        13.,
                        y + 3. + if j == i { self.slide } else { 0. },
                        193.,
                        66.,
                        12.,
                        if j == i {
                            [0xe3eeff, 0xefe9fb, 0xfcf0df, 0xdff3ef, 0xfbe7ed][j]
                        } else {
                            0xedf0f4
                        },
                    );
                }
                let accent = if j == 4 && off { 0x99a2ae } else { PALETTE[j] };
                c.dot(31., y + 24., 4., accent);
                c.text(44., y + 23., 85., 14., true, INK, NAMES[j], 0);
                let value = if j == 4 && off {
                    "未开启".into()
                } else {
                    compact(j, s.value(j))
                };
                c.label(44., y + 47., 110., 13., MUTE, &value);
                if j == 4 && off {
                    c.rect(158., y + 27., 32., 18., 9., 0xd9dfe6);
                    c.dot(167., y + 36., 7., WHITE);
                } else {
                    let max = self
                        .data
                        .iter()
                        .rev()
                        .take_while(|a| s.tick.duration_since(a.tick).as_secs_f64() <= 60.)
                        .map(|a| a.value(j))
                        .fold(0., f64::max);
                    self.graph(c, j, [133., y + 21., 56., 30.], 60., bound(j, max), false);
                }
            }
            let title = [
                "CPU 使用率",
                "内存使用率",
                "磁盘吞吐量",
                "网络吞吐量",
                "GPU 使用率",
            ][i];
            c.text(254., 97., 340., 20., true, INK, title, 0);
            c.rect(621., 81., 192., 33., 9., 0xf0f2f5);
            for (j, name) in ["1 分钟", "5 分钟", "15 分钟"].iter().enumerate() {
                let x = 621. + j as f32 * 64.;
                if j == self.range {
                    c.rect(x + 2., 84., 60., 28., 7., 0xdfe3e8);
                    c.rect(x + 2., 83., 60., 28., 7., WHITE);
                }
                c.center(
                    x,
                    97.,
                    64.,
                    12.,
                    if j == self.range {
                        INK
                    } else if self.hover == j + 5 {
                        BLUE
                    } else {
                        MUTE
                    },
                    name,
                );
            }
            let mut sum = 0.;
            let mut peak: f64 = 0.;
            let mut n = 0;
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
            if i == 4 && off {
                c.rect(
                    255.,
                    134.,
                    171.,
                    40.,
                    10.,
                    if self.hover == GPU { 0x095bcd } else { BLUE },
                );
                c.center(255., 154., 171., 14., WHITE, "开启 NVIDIA 监控");
                c.label(254., 244., 525., 16., INK, "按需读取显卡数据");
                c.label(
                    254.,
                    279.,
                    542.,
                    14.,
                    MUTE,
                    "开启后可查看利用率、温度和显存占用，可能唤醒独立显卡。",
                );
                c.label(
                    254.,
                    309.,
                    540.,
                    14.,
                    MUTE,
                    "需要 NVIDIA 驱动提供的 NVML，仅读取第一块支持的显卡。",
                );
            } else {
                let (num, unit) = val(i, s.value(i));
                let nw = c.text(251., 151., 240., 52., true, INK, &num, 0);
                c.label(
                    257. + nw,
                    161.,
                    100.,
                    if unit == "%" { 24. } else { 18. },
                    MUTE,
                    unit,
                );
                let stats = match i {
                    1 => [
                        ("已使用", format!("{} GiB", number(s.used / GIB))),
                        ("可用", format!("{} GiB", number((s.total - s.used) / GIB))),
                    ],
                    2 => [("读取", compact(2, s.read)), ("写入", compact(2, s.write))],
                    3 => [("下载", compact(3, s.down)), ("上传", compact(3, s.up))],
                    4 => [
                        ("温度", format!("{} °C", number(s.temp))),
                        ("已用显存", format!("{} GiB", number(s.vram / GIB))),
                    ],
                    _ => [
                        ("平均值", compact(0, sum / n as f64)),
                        ("峰值", compact(0, if n == 0 { f64::NAN } else { peak })),
                    ],
                };
                for (j, (name, v)) in stats.iter().enumerate() {
                    let x = 552. + j as f32 * 140.;
                    c.label(x, 142., 116., 12., MUTE, name);
                    c.text(x, 167., 130., 17., true, INK, v, 0);
                }
                if i == 4 {
                    c.label(410., 156., 130., 13., BLUE, "关闭监控");
                }
                for j in 0..=4 {
                    let y = 214. + j as f32 * 43.;
                    c.line(256., y, 760., y, 0.9, LINE);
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
                    c.right(762., y, 56., 11.5, MUTE, &t);
                }
                for j in 0..=4 {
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
                    c.center(222. + j as f32 * 126., 411., 68., 11.5, MUTE, &t);
                }
                self.graph(c, i, [256., 214., 504., 172.], span, ceiling, true);
            }
        }
        c.rect(0., 448., 850., 1., 0., LINE);
        c.dot(30., 479., 4., if self.paused { 0xde9027 } else { 0x18ae70 });
        c.label(
            43.,
            479.,
            58.,
            13.,
            INK,
            if self.paused {
                "已暂停"
            } else {
                "监控中"
            },
        );
        c.label(
            106.,
            479.,
            74.,
            13.,
            if self.hover == RATE { BLUE } else { MUTE },
            &crate::sampling::display(self.interval),
        );
        c.line(181., 477., 185., 481., 1.3, MUTE);
        c.line(185., 481., 189., 477., 1.3, MUTE);
        c.label(
            254.,
            479.,
            320.,
            13.,
            MUTE,
            &format!("{}     ·     {} 条记录", clock(&s.time), self.data.len()),
        );
        if self.hover == PAUSE {
            c.rect(592., 460., 82., 37., 9., 0xf1f4f7);
        }
        if self.paused {
            c.center(597., 479., 24., 14., INK, "▶");
        } else {
            for x in [604., 610.] {
                c.rect(x, 473., 3., 12., 1., INK);
            }
        }
        c.label(
            625.,
            479.,
            49.,
            14.,
            INK,
            if self.paused { "继续" } else { "暂停" },
        );
        c.rect(
            688.,
            460.,
            134.,
            38.,
            10.,
            if self.hover == SAVE { 0x095bce } else { BLUE },
        );
        c.line(712., 470., 712., 481., 1.5, WHITE);
        c.plot(
            &[(707., 477.), (712., 482.), (717., 477.)],
            1.5,
            WHITE,
            None,
        );
        c.plot(
            &[(705., 482.), (705., 486.), (719., 486.), (719., 482.)],
            1.4,
            WHITE,
            None,
        );
        c.label(731., 479., 85., 14., WHITE, "导出日志");
        if let Some(ref d) = self.settings {
            d.draw(c);
        }
    }
}

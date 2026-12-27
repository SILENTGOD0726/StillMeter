use crate::{
    canvas::*,
    memory_tools,
    monitor::*,
    view::{compact, CLOSE, GOLD, JADE, NONE, RAIL},
    App,
};

pub const SENSOR_TAB: usize = 35;
pub const MEMORY_TAB: usize = 36;
pub const CLEAN: usize = 110;
pub const WORK: usize = 111;
pub const THRESHOLD: usize = 114;
pub const TIMER: usize = 115;
pub const PERCENT_DOWN: usize = 116;
pub const PERCENT_UP: usize = 117;
pub const MINUTES_DOWN: usize = 118;
pub const MINUTES_UP: usize = 119;
pub const SENSOR_SOURCE: usize = 120;
pub const DOCK: usize = 121;
pub const DOCK_SIDE: usize = 122;
pub const DOCK_SCREEN: usize = 123;
pub const DOCK_TOP: usize = 124;
pub const GROUP: usize = 125;
pub const CLEAN_RESET: usize = 133;
pub const CLEAN_HISTORY: usize = 134;
pub const HISTORY_SAVE: usize = 135;
pub const CLEAN_APPS: usize = 136;
pub const TRAY_HIDE: usize = 137;
pub const DOCK_MEMORY: usize = 138;
pub const CPU_DETAIL: usize = 139;
pub const CHANNEL_SOURCE: usize = 140;
pub const CPU_VIEW: usize = 141;
pub const EXTENSIONS: usize = 142;
pub const DOCK_WIDTH: i32 = 306;
impl Dock {
    pub fn height(&self) -> i32 {
        118 + [126, 126, 126, 82, 82]
            .iter()
            .enumerate()
            .filter(|(i, _)| self.groups & (1 << i) != 0)
            .map(|(_, n)| *n)
            .sum::<i32>()
    }
}
const SOFT: u32 = 0xe6f0f0;
const GROUPS: [&str; 5] = ["处理器", "内存", "显卡", "磁盘", "网络"];

pub fn memory_hit(x: i32, y: i32, a: &memory_tools::Cleaner) -> usize {
    if a.history_open {
        if a.scroll.hit(x, y) {
            return crate::view::BAR;
        }
        return match (x, y) {
            (652..=781, 96..=137) => CLEAN_HISTORY,
            (793..=956, 96..=137) => HISTORY_SAVE,
            _ => NONE,
        };
    }
    match (x, y) {
        (793..=956, 96..=137) => CLEAN,
        (428..=524, 285..=308) => CLEAN_RESET,
        (652..=781, 96..=137) => CLEAN_HISTORY,
        (530..=641, 96..=137) => TRAY_HIDE,
        (818..=945, 459..=490) => CLEAN_APPS,
        (281..=403, 312..=344) => WORK,
        (569..=795, 309..=344) => THRESHOLD,
        (796..=829, 309..=344) => PERCENT_DOWN,
        (903..=936, 309..=344) => PERCENT_UP,
        (569..=795, 353..=388) => TIMER,
        (796..=829, 353..=388) => MINUTES_DOWN,
        (903..=936, 353..=388) => MINUTES_UP,
        _ => NONE,
    }
}

pub fn sensor_hit(x: i32, y: i32) -> usize {
    match (x, y) {
        (812..=954, 101..=137) => DOCK,
        (660..=800, 101..=137) => EXTENSIONS,
        (271..=491, 173..=304) => CPU_DETAIL,
        (274..=413, 487..=519) => DOCK_SIDE,
        (419..=558, 487..=519) => DOCK_SCREEN,
        (564..=703, 487..=519) => DOCK_TOP,
        (274..=733, 526..=555) => GROUP + ((x - 274) / 92) as usize,
        _ => NONE,
    }
}

pub fn dock_hit(x: i32, y: i32, height: i32) -> usize {
    match (x, y) {
        (174..=265, 10..=47) => DOCK,
        (267..=304, 10..=47) => CLOSE,
        (15..=290, _) if (height - 61..=height - 30).contains(&y) => DOCK_MEMORY,
        _ => NONE,
    }
}

fn label_measure(v: f64, decimals: usize, unit: &str) -> String {
    if v.is_finite() {
        format!("{v:.decimals$} {unit}")
    } else {
        "—".into()
    }
}
pub fn ghz(mhz: f64) -> String {
    if mhz.is_finite() {
        label_measure(mhz / 1000., 3, "GHz")
    } else {
        "未接入".into()
    }
}
pub fn mhz(mhz: f64) -> String {
    label_measure(mhz, 0, "MHz")
}

fn pill(c: &Canvas, r: [f32; 4], text: &str, accent: bool, hover: bool, enabled: bool) {
    let [x, y, w, h] = r;
    let (bg, ink) = if !enabled {
        (0xe8eeea, 0x7a8d85)
    } else if accent {
        (if hover { RAIL } else { BLUE }, WHITE)
    } else {
        (if hover { 0xd9e8e9 } else { SOFT }, BLUE)
    };
    c.rect(x, y, w, h, 8., bg);
    c.center(x, y + h / 2., w, 13., ink, text);
}

fn checkbox(c: &Canvas, x: f32, y: f32, on: bool) {
    c.rect(x, y - 8., 16., 16., 4., if on { BLUE } else { 0xc3d1c9 });
    if on {
        c.plot(
            &[(x + 4., y), (x + 7., y + 3.), (x + 12., y - 4.)],
            1.55,
            WHITE,
            None,
        );
    } else {
        c.rect(x + 1., y - 7., 14., 14., 3., WHITE);
    }
}

fn card(c: &Canvas, x: f32, y: f32, w: f32, h: f32) {
    c.rect(x, y, w, h, 13., LINE);
    c.rect(x + 1., y + 1., w - 2., h - 2., 12., WHITE);
}

fn pair_rows(
    c: &Canvas,
    x: f32,
    start: f32,
    w: f32,
    gap: f32,
    rows: &[(&str, String)],
    dark: bool,
) {
    for (i, (name, value)) in rows.iter().enumerate() {
        let y = start + i as f32 * gap;
        let mute = if dark { 0xbdd1c6 } else { MUTE };
        c.label(x, y, w * 0.53, 12., mute, name);
        c.right(
            x + w * 0.43,
            y,
            w * 0.57,
            13.,
            if dark { WHITE } else { INK },
            value,
        );
    }
}

fn draw_result(c: &Canvas, r: &memory_tools::Outcome, y: f32) {
    let change = r.change_mib().map_or_else(
        || "无可用内存差值".into(),
        |d| format!("可用内存 {d:+.1} MiB"),
    );
    let observation = match (r.before, r.observed) {
        (Some(before), Some((v, _, elapsed))) => format!(
            "  ·  {elapsed} 秒后 {:+.1} MiB",
            (v as f64 - before.available as f64) / MIB
        ),
        _ if r.after.is_some() && r.awaiting() => "  ·  等待复测".into(),
        _ if r.after.is_some() => "  ·  复测不可用".into(),
        _ => String::new(),
    };
    c.text(
        287.,
        y,
        521.,
        14.5,
        true,
        INK,
        &format!("{}  ·  {change}{observation}", r.trigger.label()),
        0,
    );
    let mut detail = r.summary();
    if let Some((_, Some(n), elapsed)) = r.observed {
        detail.push_str(&format!("  ·  {elapsed} 秒后 {:.1} MiB", n as f64 / MIB));
    }
    c.label(
        287.,
        y + 26.,
        655.,
        12.5,
        if r.has_failure() { 0xa33a29 } else { BLUE },
        &detail,
    );
    let extra=r.fault_delta.map(|n|format!("进程新增 {n} 次缺页（含软缺页）   ·   不等于读盘次数   ·   可用量受同期系统活动影响")).or_else(||r.page_changes()).unwrap_or_else(||match (r.before,r.after){
        (Some(b),Some(a))=>format!("可用 {:.2} → {:.2} GiB   ·   提交 {:.2} → {:.2} GiB   ·   差值包含同期系统活动",b.available as f64/GIB,a.available as f64/GIB,b.committed as f64/GIB,a.committed as f64/GIB),
        _=>"本次没有完整的前后读数。".into()
    });
    c.label(287., y + 51., 655., 12., MUTE, &extra);
}

impl App {
    pub fn draw_memory_manager(&self, c: &Canvas) {
        let s = self.current_sample();
        let action = &self.cleaner;
        if action.history_open {
            return self.draw_clean_history(c);
        }
        c.text(272., 115., 243., 26., true, INK, "内存管理", 0);
        pill(
            c,
            [530., 96., 111., 41.],
            "收入托盘",
            false,
            self.hover == TRAY_HIDE,
            true,
        );
        pill(
            c,
            [652., 96., 129., 41.],
            &format!("清理记录  {}", action.history.len()),
            false,
            self.hover == CLEAN_HISTORY,
            true,
        );
        let hint = match self.hover {
            WORK => "修剪本会话可访问的进程，跳过关键进程和保护名单中的程序。",
            TRAY_HIDE => "托盘数字显示内存占用百分比。单击恢复，右击打开快捷菜单。",
            _ if action.options.targets == 0 => "请先勾选至少一个清理范围。",
            _ => "先看可用内存。电脑运行流畅时，通常无需清理。",
        };
        c.label(273., 151., 683., 13., MUTE, hint);
        let can_clean = action.options.targets != 0 && !action.busy();
        pill(
            c,
            [793., 96., 163., 41.],
            if action.busy() {
                "正在清理…"
            } else {
                "立即清理"
            },
            true,
            self.hover == CLEAN,
            can_clean,
        );
        let mem = action.state;
        let used = s.used;
        let cap = s.total;
        let pct = s.value(1);
        let committed = mem.map_or(f64::NAN, |m| m.committed as f64);
        let limit = mem.map_or(f64::NAN, |m| m.limit as f64);
        let pages = action.pages;
        let standby = pages.and_then(|p| p.standby).unwrap_or(f64::NAN);
        let modified = pages.and_then(|p| p.modified).unwrap_or(f64::NAN);
        let cache = mem.map_or(f64::NAN, |m| m.cache as f64);
        c.rect(271., 172., 687., 97., 14., RAIL);
        for (j, (label, value, ratio, detail, color)) in [
            (
                "物理内存",
                label_measure(pct, 1, "%"),
                pct / 100.,
                format!(
                    "可用 {}  /  {}",
                    label_measure((cap - used) / GIB, 2, "GiB"),
                    label_measure(cap / GIB, 1, "GiB")
                ),
                JADE,
            ),
            (
                "提交量",
                label_measure(committed / GIB, 1, "GiB"),
                committed / limit,
                format!(
                    "上限 {}  ·  页文件 {}",
                    label_measure(limit / GIB, 1, "GiB"),
                    label_measure(s.pagefile_pct, 1, "%")
                ),
                GOLD,
            ),
            (
                "系统缓存",
                label_measure(cache / GIB, 1, "GiB"),
                cache / cap,
                if pages.is_some() {
                    format!(
                        "待机 {}  ·  修改 {}",
                        label_measure(standby / GIB, 1, "GiB"),
                        label_measure(modified / MIB, 0, "MiB")
                    )
                } else {
                    "页列表计数器不可用".into()
                },
                0x83cbe0,
            ),
        ]
        .iter()
        .enumerate()
        {
            let x = 288. + j as f32 * 228.;
            c.label(x, 197., 85., 13., 0xd3e5dd, label);
            c.text(x + 77., 196., 118., 20., true, WHITE, value, 2);
            c.rect(x, 217., 195., 6., 3., 0x326157);
            if ratio.is_finite() && *ratio > 0. {
                let w = (195. * ratio.clamp(0., 1.)) as f32;
                c.rect(x, 217., w, 6., 3f32.min(w / 2.), *color);
            }
            c.label(x, 245., 203., 11.5, 0xd4e7dd, detail);
        }
        card(c, 271., 280., 267., 162.);
        card(c, 554., 280., 404., 162.);
        c.text(286., 297., 236., 14., true, INK, "手动范围", 0);
        c.text(570., 297., 375., 14., true, INK, "自动清理", 0);
        let opts = action.options;
        pill(
            c,
            [430., 285., 95., 24.],
            "恢复默认",
            false,
            self.hover == CLEAN_RESET,
            true,
        );
        if self.hover == WORK {
            c.rect(282., 312., 121., 32., 7., SOFT);
        }
        checkbox(c, 289., 328., opts.targets == memory_tools::WORKING);
        c.label(311., 328., 200., 13., INK, "当前会话的程序");
        c.label(288., 369., 235., 12., MUTE, "跳过关键进程和受保护的程序。");
        c.label(288., 403., 235., 12., MUTE, "再次使用时可能需要重新读盘。");
        for (j, (label, on, value, id)) in [
            (
                "内存占用达到",
                opts.threshold_on,
                format!("{}%", opts.percent),
                PERCENT_DOWN,
            ),
            (
                "每隔指定时间",
                opts.timer_on,
                format!("{} 分钟", opts.minutes),
                MINUTES_DOWN,
            ),
        ]
        .iter()
        .enumerate()
        {
            let y = 326. + 44. * j as f32;
            if self.hover == THRESHOLD + j {
                c.rect(569., y - 16., 220., 32., 7., SOFT);
            }
            checkbox(c, 579., y, *on);
            c.label(605., y, 184., 13., INK, label);
            pill(
                c,
                [797., y - 14., 32., 28.],
                "−",
                false,
                self.hover == *id,
                true,
            );
            c.center(829., y, 74., 13., INK, value);
            pill(
                c,
                [903., y - 14., 32., 28.],
                "+",
                false,
                self.hover == *id + 1,
                true,
            );
        }
        let auto = if self.paused {
            "已暂停监控和自动清理".into()
        } else if !action.running_auto() {
            "仅回收 ≥64 MiB 的后台工作集，跳过保护名单".into()
        } else if action.chosen_targets(memory_tools::Trigger::Timer) == 0 {
            "已挂起  ·  自动清理须勾选「当前会话的程序」".into()
        } else {
            format!(
                "本会话后台 ≥64 MiB  ·  已保护 {} 个程序名",
                action.excluded.len()
            )
        };
        c.label(572., 412., 369., 12., MUTE, &auto);
        card(c, 271., 451., 687., 101.);
        pill(
            c,
            [818., 459., 127., 31.],
            "按程序回收",
            false,
            self.hover == CLEAN_APPS,
            true,
        );
        if action.failed || action.busy() {
            c.text(
                287.,
                475.,
                518.,
                15.,
                true,
                INK,
                if action.failed {
                    "清理任务启动失败或中断"
                } else {
                    "正在处理所选范围…"
                },
                0,
            );
            c.label(
                287.,
                509.,
                642.,
                13.,
                MUTE,
                "清理结束后会记录即时读数，并在约 5 秒后复测。",
            );
        } else if let Some(last) = action.history.front() {
            draw_result(c, last, 475.);
        } else {
            c.text(
                287.,
                475.,
                490.,
                15.,
                true,
                INK,
                "先看是哪个程序占用内存",
                0,
            );
            c.label(
                287.,
                503.,
                640.,
                13.,
                MUTE,
                "可按程序查看内存占用，单独回收，或将常用程序加入保护名单。",
            );
            c.label(
                287.,
                528.,
                640.,
                12.,
                MUTE,
                "待机页已计入可用内存。清理后会复测，显示即时变化和约 5 秒后的结果。",
            );
        }
    }
    fn draw_clean_history(&self, c: &Canvas) {
        let a = &self.cleaner;
        c.text(272., 115., 330., 26., true, INK, "清理记录", 0);
        c.label(
            273.,
            150.,
            683.,
            12.,
            MUTE,
            "本次运行最近 100 条  ·  可用量变化包含其他程序活动，复测时间以实际采样为准",
        );
        pill(
            c,
            [652., 96., 129., 41.],
            "返回管理",
            false,
            self.hover == CLEAN_HISTORY,
            true,
        );
        pill(
            c,
            [793., 96., 163., 41.],
            "导出清理 CSV",
            true,
            self.hover == HISTORY_SAVE,
            !a.history.is_empty(),
        );
        if a.history.is_empty() {
            c.center(
                271.,
                344.,
                687.,
                16.,
                MUTE,
                "暂无清理记录。手动和自动操作都会显示在这里。",
            );
            return;
        }
        c.clip(268., 169., 693., 368.);
        for (j, r) in a
            .history
            .iter()
            .enumerate()
            .skip((a.scroll.pos / 92.) as usize)
            .take(5)
        {
            let y = 169. + 92. * j as f32 - a.scroll.pos;
            card(c, 271., y, 687., 86.);
            draw_result(c, r, y + 19.);
            c.right(815., y + 19., 126., 12., MUTE, &r.time[11..]);
        }
        c.unclip();
        a.scroll.draw(c, self.hover == crate::view::BAR);
    }

    fn sensor_group(&self, group: usize, s: &Sample) -> Vec<(&'static str, String)> {
        let advanced = s.advanced;
        let sensor = |value: f64, unit: &str, precision: usize| {
            if value.is_finite() {
                label_measure(value, precision, unit)
            } else if self.sensor_source.is_some() {
                "未提供".into()
            } else {
                "需接入 LHM".into()
            }
        };
        match group {
            0 => vec![
                ("总负载", compact(0, s.value(0))),
                ("最忙逻辑处理器", compact(0, s.native.busiest())),
                if s.measured_mhz().is_finite() {
                    ("最高频率", ghz(s.measured_mhz()))
                } else if let Some(watts) = s.channels.as_ref().ok().and_then(|r| r.power) {
                    ("CPU 功耗", label_measure(watts as f64, 1, "W"))
                } else if advanced.cpu_volts.is_finite() {
                    ("核心电压", sensor(advanced.cpu_volts, "V", 2))
                } else {
                    (
                        "逻辑处理器",
                        if s.native.rows.is_empty() {
                            "—".into()
                        } else {
                            format!("{} 个", s.native.rows.len())
                        },
                    )
                },
                if s.measured_core_temp().is_finite() {
                    ("最高核温", label_measure(s.measured_core_temp(), 1, "°C"))
                } else if advanced.cpu_temp.is_finite() {
                    ("封装温度", sensor(advanced.cpu_temp, "°C", 1))
                } else {
                    ("核心温度", "未提供".into())
                },
            ],
            1 => vec![
                ("使用率", compact(1, s.value(1))),
                ("已用", label_measure(s.used / GIB, 2, "GiB")),
                ("可用", label_measure((s.total - s.used) / GIB, 2, "GiB")),
                if advanced.ram_read_bps.is_finite() || advanced.ram_write_bps.is_finite() {
                    (
                        "读 / 写带宽",
                        format!(
                            "{} / {}",
                            compact(2, advanced.ram_read_bps),
                            compact(2, advanced.ram_write_bps)
                        ),
                    )
                } else {
                    ("传输速率", self.ram.rate())
                },
            ],
            2 if !self.monitor.enabled() => vec![("监控未开启", "返回主窗开启".into())],
            2 if s.reading(4).value.is_none() => vec![
                ("显卡负载", "—".into()),
                (
                    "采样状态",
                    if self.paused {
                        "已暂停"
                    } else if s.reading(4).status == crate::monitor::Status::Loading {
                        "等待首组读数"
                    } else {
                        "将自动重试"
                    }
                    .into(),
                ),
            ],
            2 if s.gpu_windows => vec![
                ("引擎负载", compact(4, s.value(4))),
                (
                    "专用显存",
                    crate::view::gpu_memory(s.windows_memory.dedicated),
                ),
                ("共享显存", crate::view::gpu_memory(s.windows_memory.shared)),
            ],
            2 => vec![
                (
                    "核心 / 显存",
                    if s.gpu_mhz.is_finite() || s.gpu_mem_mhz.is_finite() {
                        format!("{:.0} / {:.0} MHz", s.gpu_mhz, s.gpu_mem_mhz).replace("NaN", "—")
                    } else {
                        "—".into()
                    },
                ),
                (
                    "负载 / 温度",
                    if s.gpu.is_finite() || s.temp.is_finite() {
                        format!(
                            "{} / {}",
                            compact(4, s.value(4)),
                            label_measure(s.temp, 1, "°C")
                        )
                    } else {
                        "—".into()
                    },
                ),
                if s.gpu_voltage().is_finite() {
                    ("核心电压", label_measure(s.gpu_voltage(), 2, "V"))
                } else {
                    ("显存占用", label_measure(s.vram / GIB, 2, "GiB"))
                },
                ("功耗", label_measure(s.gpu_watts, 1, "W")),
            ],
            3 => vec![("读取", compact(2, s.read)), ("写入", compact(2, s.write))],
            4 => vec![("接收", compact(3, s.down)), ("发送", compact(3, s.up))],
            _ => vec![
                ("读入页 / 秒", label_measure(s.pages_in, 0, "")),
                ("写出页 / 秒", label_measure(s.pages_out, 0, "")),
                ("页文件占用", label_measure(s.pagefile_pct, 1, "%")),
                ("物理内存", label_measure(s.value(1), 1, "%")),
            ],
        }
    }

    pub fn layout_channels(&mut self) {
        let s = self.current_sample();
        let count = s
            .channels
            .as_ref()
            .ok()
            .filter(|_| self.hardware_detail)
            .map_or(s.native.rows.len(), |r| r.rows.len());
        self.cpu_scroll
            .layout(172., 376., count.div_ceil(4) as f32 * 94.);
    }
    fn draw_native_cpu(&self, c: &Canvas, s: &Sample) {
        let native = &s.native;
        let zone =
            if s.advanced.cpu_core_max_c.is_finite() || s.advanced.cpu_core_max_mhz.is_finite() {
                let mut detail = String::from("    ·    LibreHardwareMonitor");
                if s.advanced.cpu_core_max_c.is_finite() {
                    detail.push_str(&format!("    最高核温 {:.1} °C", s.advanced.cpu_core_max_c));
                }
                if s.advanced.cpu_core_max_mhz.is_finite() {
                    detail.push_str(&format!(
                        "    最高频率 {}",
                        ghz(s.advanced.cpu_core_max_mhz)
                    ));
                }
                detail
            } else {
                native
                    .hottest_zone
                    .map(|v| format!("    ·    系统热区最高 {v:.1} °C（非核心温度）"))
                    .unwrap_or_else(|| "    ·    系统未提供核心温度".into())
            };
        c.label(
            273.,
            151.,
            684.,
            13.,
            MUTE,
            &format!("Windows    ·    {} 个逻辑处理器{zone}", native.rows.len()),
        );
        if native.rows.is_empty() {
            card(c, 272., 184., 684., 126.);
            c.text(
                296.,
                221.,
                630.,
                18.,
                true,
                INK,
                if s.reading(0).status == Status::Loading {
                    "正在采集处理器数据…"
                } else {
                    "Windows 暂无分项读数"
                },
                0,
            );
            c.label(
                296.,
                264.,
                630.,
                14.,
                MUTE,
                &format!(
                    "CPU 总负载    {}    ·    {}",
                    compact(0, s.value(0)),
                    if self.paused {
                        "采样已暂停，继续后重试"
                    } else {
                        "将自动重试读取分项负载"
                    }
                ),
            );
            return;
        }
        let peak = native.busiest();
        c.clip(269., 172., 692., 376.);
        for (j, r) in native.rows.iter().enumerate() {
            let x = 271. + (j % 4) as f32 * 174.;
            let y = 172. + (j / 4) as f32 * 94. - self.cpu_scroll.pos;
            if y + 85. < 172. || y > 548. {
                continue;
            }
            let load = r.load.unwrap_or(f64::NAN);
            let highlight = load == peak && peak > 0.;
            let name = if r.id.0 == 0 {
                format!("CPU {:02}", r.id.1)
            } else {
                format!("{} · {}", r.id.0, r.id.1)
            };
            if highlight {
                c.rect(x, y + 1., 164., 83., 12., 0xe9f4f1);
            } else if j >= 4 {
                c.rect(x + 8., y - 4., 148., 1., 0., LINE);
            }
            c.text(
                x + 13.,
                y + 19.,
                70.,
                13.,
                true,
                if highlight { BLUE } else { MUTE },
                &name,
                0,
            );
            c.right(
                x + 75.,
                y + 19.,
                76.,
                12.,
                MUTE,
                &format!(
                    "性能 {}",
                    label_measure(r.performance.unwrap_or(f64::NAN), 0, "%")
                ),
            );
            c.text(
                x + 13.,
                y + 47.,
                140.,
                19.,
                true,
                if highlight { BLUE } else { INK },
                &compact(0, load),
                0,
            );
            if let Some(mhz) = r.reported_mhz {
                c.right(x + 82., y + 48., 70., 11.5, MUTE, &format!("{mhz:.0} MHz"));
            }
            c.rect(x + 13., y + 68., 138., 4., 2., LINE);
            if load > 0. {
                let width = (138. * load / 100.) as f32;
                c.rect(
                    x + 13.,
                    y + 68.,
                    width,
                    4.,
                    2f32.min(width / 2.),
                    if highlight { BLUE } else { 0x58a89f },
                );
            }
        }
        c.unclip();
        self.cpu_scroll.draw(c, self.hover == crate::view::BAR);
        c.label(
            273.,
            555.,
            684.,
            12.5,
            MUTE,
            &format!("平均相对性能 {}（可超过 100%）    ·    横条表示负载。Windows 报告的 MHz 可能是标称值，不能据此判断降频。", label_measure(native.mean_performance(),0,"%")) ,
        );
    }
    fn draw_channels(&self, c: &Canvas) {
        let s = self.current_sample();
        let hardware = self.hardware_detail && s.channels.is_ok();
        c.text(
            272.,
            115.,
            320.,
            26.,
            true,
            INK,
            if hardware {
                "CPU 频率与温度"
            } else {
                "CPU 逻辑处理器"
            },
            0,
        );
        if s.channels.is_ok() {
            pill(
                c,
                [601., 101., 199., 36.],
                if hardware {
                    "查看 Windows 负载"
                } else {
                    "查看硬件频率与温度"
                },
                false,
                self.hover == CPU_VIEW,
                true,
            );
        }
        if s.channels.is_err() {
            pill(
                c,
                [601., 101., 199., 36.],
                "温度与频率来源",
                false,
                self.hover == crate::view::READ_SOURCES,
                true,
            );
        }
        pill(
            c,
            [813., 95., 143., 41.],
            "返回传感器",
            false,
            self.hover == CPU_DETAIL,
            true,
        );
        let Some(frame) = s.channels.as_ref().ok().filter(|_| hardware) else {
            return self.draw_native_cpu(c, &s);
        };
        let peak = frame.max_clock();
        let power = frame
            .power
            .map(|w| format!("    ·    {:.1} W", w))
            .unwrap_or_default();
        let volts = if s.advanced.cpu_volts.is_finite() {
            format!("    ·    {:.3} V", s.advanced.cpu_volts)
        } else {
            String::new()
        };
        c.label(
            273.,
            151.,
            684.,
            13.,
            MUTE,
            &format!(
                "MSI Afterburner    ·    {} 个监控通道    ·    本次最高 {}{power}{volts}",
                frame.rows.len(),
                mhz(peak)
            ),
        );
        c.clip(269., 172., 692., 376.);
        for (j, row) in frame.rows.iter().enumerate() {
            let x = 271. + (j % 4) as f32 * 174.;
            let y = 172. + (j / 4) as f32 * 94. - self.cpu_scroll.pos;
            if y + 85. < 172. || y > 548. {
                continue;
            }
            let hot = row.temperature.map_or(f64::NAN, f64::from);
            let clock = row.clock.map_or(f64::NAN, f64::from);
            let highlight = clock == peak && clock.is_finite();
            card(c, x, y, 164., 84.);
            c.text(
                x + 13.,
                y + 19.,
                79.,
                13.,
                true,
                MUTE,
                &format!("CPU {:02}", row.id),
                0,
            );
            c.right(
                x + 84.,
                y + 19.,
                66.,
                13.,
                if hot >= 90. { 0xa73c31 } else { MUTE },
                &label_measure(hot, 0, "°C"),
            );
            c.text(
                x + 13.,
                y + 47.,
                140.,
                19.,
                true,
                if highlight { BLUE } else { INK },
                &label_measure(clock, 1, "MHz"),
                0,
            );
            c.rect(x + 13., y + 68., 138., 4., 2., LINE);
            if clock.is_finite() && peak > 0. {
                let w = (138. * clock / peak) as f32;
                c.rect(
                    x + 13.,
                    y + 68.,
                    w,
                    4.,
                    2f32.min(w / 2.),
                    if highlight { BLUE } else { 0x58a89f },
                );
            }
        }
        c.unclip();
        self.cpu_scroll.draw(c, self.hover == crate::view::BAR);
        c.label(
            273.,
            555.,
            684.,
            11.5,
            MUTE,
            "编号与数据源一致，非物理核心计数。横条相对本次最高频率，刷新取决于数据源。",
        );
    }
    pub fn draw_extensions(&self, c: &Canvas) {
        c.rect(156., 68., 688., 504., 20., WHITE);
        c.text(190., 114., 430., 24., true, INK, "扩展读数", 0);
        pill(
            c,
            [698., 95., 114., 40.],
            "返回",
            false,
            self.hover == 71,
            true,
        );
        c.label(
            190.,
            153.,
            620.,
            14.,
            MUTE,
            "日常监控无需额外软件。如果电脑上已有以下工具，可以在这里读取更多数据。",
        );
        let sample = self.current_sample();
        let ab = self.monitor.channels_enabled();
        let lhm = self.sensor_source.as_ref();
        let ab_status = if !ab {
            "未启用"
        } else if self.paused {
            "已启用，采样已暂停"
        } else {
            match &sample.channels {
                Ok(_) => "已连接",
                Err(e) => *e,
            }
        };
        let lhm_status = lhm.map_or("未启用", |s| s.status.as_str());
        for (y, name, what, source, on, status) in [
            (
                185.,
                "MSI Afterburner",
                "读取监控中已启用的 CPU 核心温度、频率和功耗。",
                CHANNEL_SOURCE,
                ab,
                ab_status,
            ),
            (
                318.,
                "LibreHardwareMonitor",
                "读取核心温度、封装温度、电压和内存带宽等。",
                SENSOR_SOURCE,
                lhm.is_some(),
                lhm_status,
            ),
        ] {
            card(c, 190., y, 620., 119.);
            c.text(210., y + 26., 435., 17., true, INK, name, 0);
            c.label(210., y + 57., 443., 13., MUTE, what);
            c.dot(215., y + 89., 3.5, if on { BLUE } else { 0xa5b7b5 });
            c.label(
                228.,
                y + 89.,
                552.,
                12.5,
                if on { BLUE } else { MUTE },
                status,
            );
            pill(
                c,
                [663., y + 41., 132., 38.],
                if on { "停止读取" } else { "启用读取" },
                on,
                self.hover == source,
                true,
            );
        }
        c.label(
            190.,
            476.,
            620.,
            13.,
            MUTE,
            "LibreHardwareMonitor 需在本机启用 Web 服务，地址为 127.0.0.1:8085。",
        );
        c.label(
            190.,
            507.,
            620.,
            13.,
            MUTE,
            "可用项目取决于硬件和数据源。未报告的读数会留空。",
        );
        c.label(
            190.,
            538.,
            620.,
            13.,
            MUTE,
            "停止读取只会断开 StillMeter 与数据源的连接。",
        );
    }
    pub fn draw_sensor_page(&self, c: &Canvas) {
        if self.cpu_detail {
            return self.draw_channels(c);
        }
        let sample = self.current_sample();
        let active = self.monitor.channels_enabled() || self.sensor_source.is_some();
        c.text(272., 115., 325., 26., true, INK, "传感器", 0);
        pill(
            c,
            [660., 101., 140., 36.],
            if active {
                "扩展读数 · 已开启"
            } else {
                "扩展读数  ›"
            },
            false,
            self.hover == EXTENSIONS,
            true,
        );
        let status = if self.paused {
            "采样已暂停，当前显示暂停前的读数。"
        } else if active {
            "已开启扩展读取。点击「扩展读数」查看各项连接状态。"
        } else {
            "基础读数来自 Windows 和硬件驱动，无需安装其他软件。"
        };
        c.label(273., 151., 680., 13., MUTE, status);
        pill(
            c,
            [812., 101., 142., 36.],
            "打开侧窗",
            true,
            self.hover == DOCK,
            true,
        );
        for (i, name) in GROUPS.iter().chain(["内存分页"].iter()).enumerate() {
            let x = 271. + 231. * (i % 3) as f32;
            let y = 173. + 147. * (i / 3) as f32;
            card(c, x, y, 220., 131.);
            c.text(x + 13., y + 20., 192., 14., true, BLUE, name, 0);
            if i == 0 {
                pill(
                    c,
                    [x + 118., y + 7., 89., 25.],
                    "查看详情  ›",
                    false,
                    self.hover == CPU_DETAIL,
                    true,
                );
            }
            let mut rows = self.sensor_group(i, &sample);
            if i == 3 {
                rows.push(("合计", compact(2, sample.read + sample.write)));
                rows.push((
                    "读取峰值",
                    label_measure(
                        self.data.iter().map(|v| v.read).fold(f64::NAN, f64::max) / MIB,
                        1,
                        "MiB/s",
                    ),
                ));
            } else if i == 4 {
                rows.push((
                    "接收峰值",
                    compact(3, self.data.iter().map(|v| v.down).fold(f64::NAN, f64::max)),
                ));
                rows.push((
                    "发送峰值",
                    compact(3, self.data.iter().map(|v| v.up).fold(f64::NAN, f64::max)),
                ));
            }
            pair_rows(c, x + 13., y + 47., 194., 21., &rows, false);
            if i == 2 && self.monitor.enabled() {
                let fan = label_measure(sample.fan_pct, 0, "%");
                let note = if sample.reading(4).value.is_none() {
                    "暂无读数".into()
                } else if sample.gpu_windows {
                    "Windows GPU 引擎".into()
                } else if sample.fan_pct.is_finite() {
                    format!("风扇目标 {fan}")
                } else if sample.vram_total.is_finite() {
                    format!("显存 {:.1} GiB", sample.vram_total / GIB)
                } else {
                    "驱动未提供风扇".into()
                };
                c.right(x + 68., y + 20., 138., 11.5, MUTE, &note);
                if sample.vram_total.is_finite() && sample.vram_total > 0. {
                    let width = (194. * (sample.vram / sample.vram_total).clamp(0., 1.)) as f32;
                    c.rect(x + 13., y + 122., 194., 3., 1.5, LINE);
                    if width > 0. {
                        c.rect(x + 13., y + 122., width, 3., width.min(3.) / 2., BLUE);
                    }
                }
            }
            if i == 2 && !self.monitor.enabled() {
                c.rect(x + 8., y + 32., 204., 89., 8., WHITE);
                c.label(x + 13., y + 61., 194., 12., MUTE, "实时读数按需开启。");
                pill(
                    c,
                    [x + 13., y + 77., 135., 29.],
                    "开启 GPU 监控",
                    false,
                    self.hover == crate::view::GPU,
                    true,
                );
            }
        }
        c.text(274., 468., 156., 15., true, INK, "侧窗设置", 0);
        c.label(
            366.,
            468.,
            556.,
            12.,
            MUTE,
            "选择停靠位置和需要常驻显示的指标",
        );
        let screen = if self.dock_config.display == 0 {
            "当前屏幕".into()
        } else {
            format!("屏幕 {}", self.dock_config.display)
        };
        for (x, name, id) in [
            (
                274.,
                if self.dock_config.right {
                    "停靠右侧".into()
                } else {
                    "停靠左侧".into()
                },
                DOCK_SIDE,
            ),
            (419., screen, DOCK_SCREEN),
            (
                564.,
                if self.dock_config.top {
                    "置顶 · 开启".into()
                } else {
                    "置顶 · 关闭".into()
                },
                DOCK_TOP,
            ),
        ] {
            pill(
                c,
                [x, 487., 139., 32.],
                &name,
                false,
                self.hover == id,
                true,
            );
        }
        c.right(
            716.,
            503.,
            234.,
            12.,
            MUTE,
            &format!("显示 {} / 5 项", self.dock_config.groups.count_ones()),
        );
        for (i, name) in GROUPS.iter().enumerate() {
            let x = 274. + 92. * i as f32;
            if self.hover == GROUP + i {
                c.rect(x, 526., 89., 29., 7., SOFT);
            }
            checkbox(c, x + 8., 540., self.dock_config.groups & (1 << i) != 0);
            c.label(x + 30., 540., 58., 12., INK, name);
        }
    }

    pub fn draw_dock(&self, c: &Canvas) {
        let sample = self.current_sample();
        let bg = 0xeff4f5;
        let bottom = self.dock_config.height() as f32;
        c.rect(0., 0., DOCK_WIDTH as f32, bottom, 0., bg);
        c.logo(15., 12., 32.);
        c.text(55., 28., 118., 17., true, INK, "StillMeter", 0);
        c.rect(
            174.,
            12.,
            91.,
            32.,
            10.,
            crate::view::tint(0xddece8, 0xc4e0d9, self.heat(DOCK)),
        );
        c.center(174., 28., 91., 13., BLUE, "返回主窗  ↗");
        c.center(
            267.,
            28.,
            37.,
            19.,
            crate::view::tint(MUTE, 0xb63c30, self.heat(CLOSE)),
            "×",
        );
        let mut y = 57.;
        for (i, name) in GROUPS.iter().enumerate() {
            if self.dock_config.groups & (1 << i) == 0 {
                continue;
            }
            let rows = self.sensor_group(i, &sample);
            let enabled = i != 2 || self.monitor.enabled();
            let height = if i < 3 { 120. } else { 76. };
            let metric = [0, 1, 4, 2, 3][i];
            let color = if enabled { PALETTE[metric] } else { MUTE };
            c.rect(12., y, 282., height, 12., WHITE);
            c.dot(28., y + 18., 3.2, color);
            c.text(39., y + 18., 107., 14., true, INK, name, 0);
            if enabled {
                let mut path = [(0., 0.); 45];
                let mut len = 0;
                let mut peak = if matches!(metric, 2 | 3) { 1f64 } else { 100. };
                for item in self.data.iter().rev().take(45) {
                    let v = item.value(metric);
                    if item.gap || !v.is_finite() || (metric == 4 && !item.same_gpu_source(&sample))
                    {
                        break;
                    }
                    peak = peak.max(v);
                    path[len] = (277. - len as f32 * 2.4, v as f32);
                    len += 1;
                }
                for p in &mut path[..len] {
                    p.1 = y + 26. - p.1 / peak as f32 * 16.;
                }
                c.plot(&path[..len], 1.55, color, None);
            }
            pair_rows(c, 26., y + 41., 251., 22., &rows, false);
            y += height + 6.;
        }
        pill(
            c,
            [15., bottom - 61., 275., 31.],
            "打开内存管理",
            false,
            self.hover == DOCK_MEMORY,
            true,
        );
        c.dot(
            23.,
            bottom - 15.,
            3.6,
            if self.paused { 0xc37a2b } else { BLUE },
        );
        c.label(
            34.,
            bottom - 15.,
            135.,
            12.,
            MUTE,
            if self.paused {
                "已暂停"
            } else {
                "监控中"
            },
        );
        c.right(
            170.,
            bottom - 15.,
            112.,
            12.,
            MUTE,
            &crate::sampling::display(self.interval),
        );
    }
}

#[test]
fn cpu_card_never_labels_a_thermal_zone_as_core_temperature() {
    let a = App::new();
    let mut s = a.current_sample();
    s.native.hottest_zone = Some(91.);
    assert_eq!(a.sensor_group(0, &s)[3], ("核心温度", "未提供".into()));
    s.advanced.cpu_temp = 68.;
    assert_eq!(a.sensor_group(0, &s)[3], ("封装温度", "68.0 °C".into()));
    s.advanced.cpu_core_max_c = 73.;
    assert_eq!(a.sensor_group(0, &s)[3], ("最高核温", "73.0 °C".into()));
}

#[derive(Debug, Clone, Copy)]
pub struct Dock {
    pub display: usize,
    pub right: bool,
    pub top: bool,
    pub groups: u8,
}
impl Default for Dock {
    fn default() -> Self {
        Self {
            display: 0,
            right: true,
            top: true,
            groups: 0b1_1111,
        }
    }
}

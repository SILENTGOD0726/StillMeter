use crate::{
    canvas::*,
    identity,
    processes::{Closed, Row},
};
pub enum Dialog {
    Notice(String),
    Close(Row),
    Reopen(Closed, usize),
    About,
    Frames,
    FramePicker { page: usize, all: bool },
    Sources,
    Extensions,
    Breakdown(usize),
    MemoryClean(u8),
    Trim(Row),
}
impl Dialog {
    pub fn hit(&self, x: i32, y: i32) -> usize {
        if matches!(self, Self::FramePicker { .. }) {
            return crate::frames::picker_hit(x, y);
        }
        if matches!(self, Self::Frames) {
            return crate::frames::hit(x, y);
        }
        if matches!(self, Self::Breakdown(_))
            && (190..=807).contains(&x)
            && (176..=215).contains(&y)
        {
            return 160 + (x - 190) as usize / 206;
        }
        if matches!(self, Self::Extensions) {
            match (x, y) {
                (663..=795, 226..=264) => return crate::tools_view::CHANNEL_SOURCE,
                (663..=795, 359..=397) => return crate::tools_view::SENSOR_SOURCE,
                _ => {}
            }
        }
        if matches!(self, Self::Sources | Self::Breakdown(_) | Self::Extensions) {
            return match (x, y) {
                (698..=812, 95..=135) => 71,
                (156..=844, 68..=572) => NONE_ID,
                _ => 71,
            };
        }
        if matches!(self, Self::About) {
            return match (x, y) {
                (300..=493, 223..=267) => 73,
                (507..=700, 223..=267) => 78,
                (300..=700, 288..=336) => 79,
                (300..=700, 338..=386) => 76,
                (300..=493, 421..=465) => 74,
                (507..=700, 421..=465) => 75,
                (258..=742, 68..=572) => NONE_ID,
                _ => 71,
            };
        }
        match (x, y) {
            (524..=687, 362..=410) => 72,
            (353..=512, 362..=410) => 71,
            (281..=719, 212..=438) => NONE_ID,
            _ => 71,
        }
    }
    pub fn draw(&self, c: &Canvas, app: &crate::App) {
        let (hover, animation, enabled, updates) =
            (app.hover, app.animation, app.animate, &app.updates);
        c.shade();
        if let Self::FramePicker { page, all } = self {
            return crate::frames::draw_picker(c, app, *page, *all);
        }
        if matches!(self, Self::Frames) {
            return crate::frames::draw(c, app);
        }
        if matches!(self, Self::Extensions) {
            return app.draw_extensions(c);
        }
        if let Self::Breakdown(metric) = self {
            c.rect(156., 68., 688., 504., 20., WHITE);
            c.text(190., 114., 350., 24., true, INK, "当时的程序", 0);
            c.rect(
                698.,
                95.,
                114.,
                40.,
                10.,
                if hover == 71 { 0xd6eae5 } else { 0xeaf4f1 },
            );
            c.center(698., 115., 114., 14., BLUE, "返回曲线");
            let data = app.ranked();
            if let Some(s) = app.review_sample() {
                let t = s.time;
                let window = data
                    .map(|d| {
                        format!(
                            "    ·    统计区间 {:.2} 秒",
                            d.end.duration_since(d.start).as_secs_f64()
                        )
                    })
                    .unwrap_or_default();
                c.label(
                    190.,
                    151.,
                    622.,
                    13.,
                    MUTE,
                    &format!(
                        "选中 {:02}:{:02}:{:02}.{:03}{window}    ·    当前会话",
                        t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
                    ),
                );
            }
            c.rect(190., 176., 618., 39., 11., 0xecf2f2);
            for (i, title) in ["CPU 占用", "内存工作集", "进程 I/O"].iter().enumerate() {
                let x = 190. + i as f32 * 206.;
                if *metric == i {
                    c.rect(x + 3., 179., 200., 33., 9., WHITE);
                }
                c.center(
                    x,
                    195.,
                    206.,
                    14.,
                    if *metric == i || hover == 160 + i {
                        BLUE
                    } else {
                        MUTE
                    },
                    title,
                );
            }
            if let Some(d) = data.filter(|d| !d.groups[*metric].is_empty()) {
                let rows = &d.groups[*metric];
                for (j, (name, value)) in rows.iter().enumerate() {
                    let y = 249. + j as f32 * 51.;
                    c.label(194., y, 27., 13., MUTE, &format!("{:02}", j + 1));
                    c.text(230., y, 246., 15., true, INK, name, 0);
                    let w = 186. * (value / rows[0].1) as f32;
                    c.rect(482., y - 3., 186., 6., 3., 0xe8efef);
                    if w > 0. {
                        c.rect(
                            482.,
                            y - 3.,
                            w,
                            6.,
                            (w / 2.).min(3.),
                            [0x19786c, 0x7461ab, 0xb66527][*metric],
                        );
                    }
                    let text = match *metric {
                        0 if *value < 0.05 => "<0.1%".into(),
                        0 => format!("{value:.1}%"),
                        1 => format!("{:.1} MiB", value / crate::monitor::MIB),
                        _ => crate::view::compact(2, *value),
                    };
                    c.right(672., y, 135., 15., INK, &text);
                    c.rect(190., y + 25., 618., 1., 0., LINE);
                }
            } else {
                c.center(
                    190.,
                    326.,
                    618.,
                    19.,
                    INK,
                    if app.pin.is_none() {
                        "这条历史记录已被覆盖"
                    } else if data.is_some() {
                        "此区间没有可比较的活动"
                    } else {
                        "此刻没有完整的进程记录"
                    },
                );
                c.center(
                    190.,
                    368.,
                    618.,
                    14.,
                    MUTE,
                    "首条采样、暂停和休眠之间的空白不会用当前进程补齐。",
                );
            }
            c.label(
                190.,
                507.,
                620.,
                13.,
                INK,
                [
                    "按统计区间内的整机 CPU 占用排序。仅含前后两次都能识别的进程。",
                    "按区间结束时的常驻内存排序。多个进程的工作集可能包含共享内存。",
                    "进程 I/O 包括文件、设备等读写，不等同于物理磁盘吞吐量。",
                ][*metric],
            );
            c.label(
                190.,
                535.,
                621.,
                13.,
                MUTE,
                "仅保留各项前五名。历史进程名不会写入 CSV，也不会上传。",
            );
            return;
        }
        if matches!(self, Self::Sources) {
            let live = app.current_sample();
            let pin = app.review_sample();
            let s = pin.unwrap_or(&live);
            c.rect(156., 68., 688., 504., 20., WHITE);
            c.text(190., 114., 390., 24., true, INK, "读数来源", 0);
            c.rect(
                698.,
                95.,
                114.,
                40.,
                10.,
                if hover == 71 { 0xd6eae5 } else { 0xeaf4f1 },
            );
            c.center(698., 115., 114., 14., BLUE, "返回");
            let t = s.time;
            let mode = s.mode_label(app.paused, pin.is_some());
            c.label(
                190.,
                153.,
                620.,
                14.,
                MUTE,
                &format!(
                    "{mode}    ·    {:02}:{:02}:{:02}.{:03}    ·    间隔 {} ms",
                    t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, s.period_ms
                ),
            );
            c.rect(184., 181., 632., 36., 7., 0xf0f5f5);
            for (x, label) in [
                (194., "指标"),
                (273., "读数"),
                (419., "来源"),
                (628., "状态"),
            ] {
                c.label(x, 199., 155., 13., MUTE, label);
            }
            for (i, name) in crate::view::NAMES.iter().enumerate() {
                let r = s.reading(i);
                let y = 241. + i as f32 * 46.;
                let ok = r.value.is_some();
                c.dot(195., y, 3.3, crate::canvas::PALETTE[i]);
                c.label(206., y, 65., 14., INK, name);
                c.text(
                    273.,
                    y,
                    141.,
                    15.,
                    true,
                    INK,
                    &if let Some(value) = r.value {
                        crate::view::compact(i, value)
                    } else {
                        format!("—  {}", r.unit)
                    },
                    0,
                );
                let source = match r.source {
                    "GetSystemTimes" => "Windows 处理器时间",
                    "GlobalMemoryStatusEx" => "Windows 物理内存",
                    "PDH PhysicalDisk" => "Windows 物理磁盘",
                    "GetIfTable2Ex" => "Windows 网络接口",
                    "Windows GPU Engine" => "Windows GPU 引擎",
                    _ => r.source,
                };
                c.label(419., y, 207., 13., MUTE, source);
                c.label(
                    628.,
                    y,
                    188.,
                    12.5,
                    if ok { BLUE } else { 0x915120 },
                    if i == 4 && !ok {
                        match r.status {
                            crate::monitor::Status::Disabled if pin.is_some() => "当时未开启",
                            crate::monitor::Status::Disabled => "监控已关闭",
                            _ if pin.is_some() => "所选时刻无读数",
                            _ if app.paused => "已暂停，继续后再读取",
                            crate::monitor::Status::Loading => "等待首组读数",
                            crate::monitor::Status::Stale => "读数已过期，等待刷新",
                            _ => "暂未收到读数，将自动重试",
                        }
                    } else {
                        r.status.reason()
                    },
                );
                c.rect(190., y + 23., 620., 1., 0., LINE);
            }
            c.label(
                190.,
                477.,
                622.,
                13.,
                MUTE,
                "磁盘为读写合计，网络为收发合计。短横线表示缺少读数，零表示实测为零。",
            );
            let detail = s.cpu_sources();
            c.label(190., 507., 622., 13., INK, &detail);
            c.label(
                190.,
                535.,
                622.,
                13.,
                MUTE,
                if pin.is_some() && s.reading(4).value.is_none() {
                    "所选时刻没有显卡读数。切换到其他时刻，或返回实时监控查看当前状态。"
                } else if s.reading(4).status == crate::monitor::Status::Disabled {
                    "GPU 监控已关闭。需要查看显卡负载时，点左侧 GPU 再开启。"
                } else if app.paused && s.reading(4).value.is_none() {
                    "采样已暂停。点击底栏的「继续」后，系统会重新读取显卡数据。"
                } else if s.gpu_windows {
                    "专用显存和共享显存按同一张卡匹配。共享显存来自系统内存，缺少计数器时留空。"
                } else if s.gpu_enabled {
                    "显卡温度、功耗和显存由 NVIDIA 驱动提供，未报告的指标留空。"
                } else {
                    "若长时间没有显卡读数，请检查系统性能计数器和显卡驱动。其他监控项目仍可使用。"
                },
            );
            return;
        }
        if matches!(self, Self::About) {
            c.rect(258., 68., 484., 504., 21., WHITE);
            identity::mark(c, 300., 105., 1.12, BLUE);
            c.text(356., 122., 225., 26., true, INK, "StillMeter", 0);
            c.right(
                555.,
                123.,
                143.,
                15.,
                MUTE,
                concat!("v", env!("CARGO_PKG_VERSION")),
            );
            c.rect(300., 161., 400., 1., 0., LINE);
            let available = updates.available.is_some();
            c.label(
                300.,
                194.,
                400.,
                15.,
                if available { BLUE } else { INK },
                &updates.status(),
            );
            let check = if updates.ready.is_some() {
                "退出并安装"
            } else if updates.downloading() {
                "正在下载…"
            } else if updates.checking() {
                "检查中…"
            } else if available && updates.problem.is_some() {
                "重新下载"
            } else if available {
                "下载更新包"
            } else if updates.failed {
                "重新检查"
            } else {
                "检查更新"
            };
            for (x, y, id, title) in [
                (300., 223., 73, check),
                (507., 223., 78, "GitHub 项目主页  ↗"),
                (300., 421., 74, "使用说明"),
                (507., 421., 75, "退出 StillMeter"),
            ] {
                let hot = hover == id;
                let (bg, fg) = match id {
                    73 => (if hot { 0x104e46 } else { BLUE }, WHITE),
                    75 => (if hot { 0xffe7e2 } else { 0xf9f2ee }, 0x9b4539),
                    _ => (if hot { 0xd1e9df } else { 0xe8f2ec }, BLUE),
                };
                c.rect(x, y, 193., 44., 11., bg);
                c.center(x, y + 22., 193., 14., fg, title);
            }
            if updates.downloading() {
                c.rect(300., 274., 400., 3., 1.5, LINE);
                let width = 4. * updates.progress as f32;
                if width > 0. {
                    c.rect(300., 274., width, 3., 1.5, BLUE);
                }
            }
            let label = match animation {
                Some(true) => "始终开启",
                Some(false) => "关闭",
                None if enabled => "跟随系统（开）",
                None => "跟随系统（关）",
            };
            c.rect(300., 288., 400., 98., 12., 0xf3f7f5);
            for (id, y, title, value) in [
                (
                    79,
                    312.,
                    "自动检查更新",
                    if updates.automatic {
                        "开启"
                    } else {
                        "关闭"
                    },
                ),
                (76, 362., "界面动画", label),
            ] {
                if hover == id {
                    c.rect(300., y - 24., 400., 48., 11., 0xe2eee9);
                }
                c.label(316., y, 180., 14., INK, title);
                c.right(488., y, 195., 14., BLUE, &format!("{value}   ›"));
            }
            c.rect(316., 336., 368., 1., 0., LINE);
            c.center(
                278.,
                504.,
                444.,
                13.,
                MUTE,
                "下载后校验 SHA-256，经你确认后启动安装向导。",
            );
            c.center(278., 536., 444., 12., MUTE, "按 Esc 或点击外部返回");
            return;
        }
        let (title, body, sub, action) = match self {
            Self::Notice(s) => ("StillMeter", s.clone(), "", "知道了"),
            Self::Trim(row) => (
                "回收这个进程的工作集？",
                format!("PID {}  ·  {}", row.pid, row.name),
                "工作集可能回涨，重新访问时可能短暂变慢。",
                "仅回收此进程",
            ),
            Self::MemoryClean(_) => (
                "回收本会话工作集？",
                "仅处理本会话中可访问的程序，跳过保护名单和关键进程。".into(),
                "工作集可能回涨，重新读盘可能引起短暂卡顿。",
                "确认回收",
            ),
            Self::Close(r) => (
                "请求关闭窗口？",
                format!("{}   ·   PID {}", r.name, r.pid),
                "请先保存工作。应用可能继续在后台运行。",
                "请求关闭",
            ),
            Self::Reopen(item, _) => (
                "重新打开程序？",
                item.row.name.clone(),
                "将启动原始可执行文件，不恢复此前的参数和文档。",
                "重新打开",
            ),
            _ => unreachable!(),
        };
        c.rect(281., 210., 438., 228., 20., WHITE);
        c.text(313., 252., 382., 21., true, INK, title, 0);
        c.label(313., 295., 380., 14., INK, &body);
        c.label(313., 327., 380., 13., MUTE, sub);
        if !matches!(self, Self::Notice(_)) {
            c.center(
                355.,
                386.,
                155.,
                14.,
                if hover == 71 { BLUE } else { MUTE },
                "取消",
            );
        }
        c.rect(
            524.,
            363.,
            163.,
            45.,
            11.,
            if matches!(self, Self::Close(_)) {
                0xa73c31
            } else if hover == 72 {
                0x105746
            } else {
                BLUE
            },
        );
        c.center(524., 385., 163., 14., WHITE, action);
    }
}
const NONE_ID: usize = 99;

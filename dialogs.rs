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
    MemoryClean(u8),
    Trim(Row),
}
impl Dialog {
    pub fn hit(&self, x: i32, y: i32) -> usize {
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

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
                (311..=494, 365..=409) => 73,
                (507..=690, 365..=409) => 74,
                (308..=693, 425..=470) => 75,
                (258..=741, 123..=511) => NONE_ID,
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
    pub fn draw(&self, c: &Canvas, hover: usize) {
        c.shade();
        if matches!(self, Self::About) {
            c.rect(258., 123., 484., 388., 21., WHITE);
            identity::mark(c, 311., 177., 1.2, BLUE);
            c.text(367., 190., 287., 27., true, INK, "StillMeter", 0);
            c.right(554., 191., 133., 15., MUTE, env!("CARGO_PKG_VERSION"));
            c.label(
                311.,
                251.,
                391.,
                15.,
                INK,
                "本地采样，不上传监控记录。关闭窗口即退出。",
            );
            c.label(
                311.,
                290.,
                390.,
                14.,
                MUTE,
                "P  程序占用      H  硬件信息      M  迷你窗",
            );
            c.label(
                311.,
                318.,
                390.,
                14.,
                MUTE,
                "空格  暂停或继续      Ctrl + S  导出日志",
            );
            for (x, id, title) in [(311., 73, "查看 GitHub 更新"), (507., 74, "使用说明")] {
                c.rect(
                    x,
                    365.,
                    183.,
                    44.,
                    10.,
                    if hover == id { 0xd1e9df } else { 0xe8f2ec },
                );
                c.center(x, 387., 183., 14., BLUE, title);
            }
            c.rect(
                311.,
                425.,
                379.,
                43.,
                10.,
                if hover == 75 { 0xffe7e2 } else { 0xf9f2ee },
            );
            c.center(311., 446., 379., 14., 0x9b4539, "退出 StillMeter");
            c.center(258., 489., 484., 12., MUTE, "按 Esc 或点击外部返回");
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

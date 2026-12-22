use crate::{canvas::*, App};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
pub const DEFAULT: u32 = 1000;
const PRESETS: [u32; 4] = [100, 250, 500, 2000];
pub const APPLY: usize = 25;
pub const CANCEL: usize = 26;
pub fn display(ms: u32) -> String {
    if ms % 1000 == 0 {
        format!("{} 秒", ms / 1000)
    } else {
        format!("{ms} ms")
    }
}
pub struct Settings {
    pub custom: bool,
    pub text: String,
    replace: bool,
}
impl Settings {
    pub fn new(custom: bool, last: u32) -> Self {
        Self {
            custom,
            text: last.to_string(),
            replace: true,
        }
    }
    pub fn interval(&self) -> Option<u32> {
        if !self.custom {
            return Some(DEFAULT);
        }
        self.text
            .parse::<u32>()
            .ok()
            .filter(|x| (100..=60000).contains(x))
    }
    pub fn hit(&self, x: i32, y: i32) -> usize {
        match (x, y) {
            (263..=588, 153..=200) => 20,
            (263..=588, 212..=254) => 27,
            (263..=586, 264..=298) => 21 + ((x - 263) / 81) as usize,
            (390..=473, 339..=377) => CANCEL,
            (482..=587, 339..=377) => APPLY,
            (236..=614, 111..=399) => 28,
            _ => CANCEL,
        }
    }
    pub fn click(&mut self, id: usize) {
        match id {
            20 => {
                self.custom = !self.custom;
                self.replace = true
            }
            21..=24 => {
                self.custom = true;
                self.text = PRESETS[id - 21].to_string();
                self.replace = true
            }
            27 => {
                self.custom = true;
                self.replace = true
            }
            _ => {}
        }
    }
    pub fn key(&mut self, k: u16) -> usize {
        match k {
            VK_RETURN => return APPLY,
            VK_ESCAPE => return CANCEL,
            VK_SPACE => self.click(20),
            VK_BACK => {
                self.custom = true;
                self.replace = false;
                self.text.pop();
            }
            0x30..=0x39 | 0x60..=0x69 => {
                if self.replace {
                    self.text.clear();
                    self.replace = false;
                }
                self.custom = true;
                if self.text.len() < 5 {
                    self.text.push((b'0' + (k & 15) as u8) as char);
                }
            }
            _ => {}
        }
        28
    }
    pub fn draw(&self, c: &Canvas) {
        c.shade();
        c.rect(236., 111., 378., 288., 18., WHITE);
        c.text(262., 141., 265., 18., true, INK, "采样设置", 0);
        c.label(263., 180., 210., 14., INK, "自定义采样间隔");
        c.rect(
            546.,
            168.,
            40.,
            23.,
            11.5,
            if self.custom { BLUE } else { 0xcad0d9 },
        );
        c.dot(if self.custom { 574.5 } else { 557.5 }, 179.5, 9., WHITE);
        c.rect(
            262.,
            211.,
            325.,
            42.,
            9.,
            if self.custom { BLUE } else { LINE },
        );
        c.rect(263.5, 212.5, 322., 39., 8., WHITE);
        let input = if self.custom {
            self.text.as_str()
        } else {
            "1000"
        };
        if self.custom && self.replace {
            c.rect(275., 219., input.len() as f32 * 10. + 4., 25., 3., 0xd5e7ff);
        }
        c.text(278., 231., 121., 17., true, INK, input, 0);
        let hz = match self.interval() {
            Some(v) => format!("毫秒    ·    {:.2} Hz", 1000. / v as f64),
            None => "毫秒".into(),
        };
        c.right(388., 232., 184., 13., MUTE, &hz);
        for (j, &ms) in PRESETS.iter().enumerate() {
            let x = 263. + 81. * j as f32;
            c.rect(
                x,
                264.,
                77.,
                31.,
                7.,
                if self.interval() == Some(ms) {
                    0xe0edff
                } else {
                    0xf0f3f7
                },
            );
            c.center(x, 279., 77., 13., INK, &display(ms));
        }
        let invalid = self.interval().is_none();
        c.label(
            263.,
            316.,
            337.,
            12.,
            if invalid { 0xca3646 } else { MUTE },
            if invalid {
                "请输入 100 到 60000 之间的整数。"
            } else if self.custom {
                "直接输入毫秒数。间隔越短，耗电越多。"
            } else {
                "默认每秒采集一次。开启后可输入毫秒数。"
            },
        );
        c.center(390., 358., 83., 14., MUTE, "取消");
        c.rect(
            482.,
            339.,
            105.,
            38.,
            10.,
            if invalid { 0xbfc8d3 } else { BLUE },
        );
        c.center(482., 358., 105., 14., WHITE, "应用");
    }
}
impl App {
    pub fn apply_rate(&mut self) -> bool {
        let Some(ref settings) = self.settings else {
            return false;
        };
        let Some(ms) = settings.interval() else {
            return false;
        };
        self.custom = settings.custom;
        if self.custom {
            self.last_custom = ms;
        }
        self.interval = ms;
        self.settings = None;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate_validation() {
        let mut d = Settings::new(false, 250);
        assert_eq!(d.interval(), Some(1000));
        for k in b"99" {
            d.key(*k as u16);
        }
        assert_eq!(d.interval(), None);
        d.key(0x30);
        assert_eq!(d.interval(), Some(990));
        d.click(20);
        assert_eq!(d.interval(), Some(1000));
        d.click(21);
        assert_eq!(d.interval(), Some(100));
        d.text = "60001".into();
        assert_eq!(d.interval(), None);
        d.text = "60000".into();
        assert_eq!(d.interval(), Some(60000));
    }
}

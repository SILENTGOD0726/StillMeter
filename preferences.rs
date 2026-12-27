use crate::App;
use std::{io, path::PathBuf};
#[derive(Debug)]
pub struct Prefs {
    pub animation: Option<bool>,
    pub auto_update: bool,
    pub extent: (f32, f32),
    pub location: Option<(i32, i32)>,
    pub zoom: f32,
    pub mini: bool,
    pub gpu: bool,
    pub custom: bool,
    pub ms: u32,
    pub selected: usize,
    pub range: usize,
    pub advanced: bool,
    pub channels: bool,
    pub excluded: Vec<String>,
    pub cleaner: crate::memory_tools::Options,
    pub dock: crate::tools_view::Dock,
}
fn location() -> io::Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(root)
        .join("StillMeter-3")
        .join("settings.ini"))
}
impl Prefs {
    pub(crate) fn parse(text: &str) -> Self {
        let value = |k: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(key, _)| *key == k)
                .map(|(_, v)| v)
        };
        let num = |k: &str| value(k).and_then(|v| v.parse::<i32>().ok());
        let yes = |k: &str| value(k) == Some("true");
        Self {
            extent: (
                num("drawer_width")
                    .unwrap_or(crate::view::W)
                    .clamp(crate::view::DRAWER_W, 16384) as f32,
                num("drawer_height")
                    .unwrap_or(crate::view::H)
                    .clamp(crate::view::DRAWER_H, 16384) as f32,
            ),
            auto_update: value("check_updates") != Some("false"),
            animation: match value("animation") {
                None | Some("true") => Some(true),
                Some("false") => Some(false),
                _ => None,
            },
            location: num("x")
                .zip(num("y"))
                .filter(|(x, y)| x.unsigned_abs() < 100000 && y.unsigned_abs() < 100000),
            zoom: num("scale").unwrap_or(100).clamp(85, 180) as f32 / 100.,
            mini: yes("mini"),
            gpu: value("gpu") != Some("false"),
            custom: yes("custom"),
            ms: num("interval")
                .filter(|x| (100..=60000).contains(x))
                .unwrap_or(250) as u32,
            selected: num("metric").unwrap_or(0).clamp(0, 4) as usize,
            range: num("range").unwrap_or(0).clamp(0, 2) as usize,
            advanced: yes("advanced_sensors"),
            channels: yes("mahm_channels"),
            excluded: text
                .lines()
                .filter_map(|s| s.strip_prefix("protect="))
                .filter(|s| !s.is_empty() && s.len() <= 1024)
                .take(256)
                .map(str::to_lowercase)
                .collect(),
            cleaner: crate::memory_tools::Options {
                targets: crate::memory_tools::target_mask(
                    value("clean_targets").map_or(1, |v| v.parse::<u8>().unwrap_or(0)),
                ),
                threshold_on: yes("clean_threshold_on"),
                percent: num("clean_percent").unwrap_or(80).clamp(50, 95) as u8,
                timer_on: yes("clean_timer_on"),
                minutes: num("clean_minutes").unwrap_or(30).clamp(5, 180) as u16,
            },
            dock: crate::tools_view::Dock {
                display: num("dock_display").unwrap_or(0).clamp(0, 128) as usize,
                right: value("dock_right") != Some("false"),
                top: value("dock_top") != Some("false"),
                groups: num("dock_groups").unwrap_or(31).clamp(1, 31) as u8,
            },
        }
    }
    pub fn read() -> Self {
        Self::parse(
            &location()
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .unwrap_or_default(),
        )
    }
    pub fn store(a: &App) -> io::Result<()> {
        let file = location()?;
        std::fs::create_dir_all(file.parent().unwrap())?;
        let mut text=format!("welcomed=true\nx={}\ny={}\nscale={}\nmini={}\ngpu={}\ncustom={}\ninterval={}\nmetric={}\nrange={}\n",
            a.position.0,a.position.1,(a.zoom*100.).round(),a.mini,a.monitor.gpu_requested(),a.custom,a.last_custom,a.selected,a.range);
        use std::fmt::Write;
        writeln!(text, "mahm_channels={}", a.monitor.channels_enabled()).unwrap();
        writeln!(
            text,
            "drawer_width={}\ndrawer_height={}",
            a.extent.0.round(),
            a.extent.1.round()
        )
        .unwrap();
        if let Some(enabled) = a.animation {
            writeln!(text, "animation={enabled}").unwrap();
        } else {
            writeln!(text, "animation=system").unwrap();
        }
        writeln!(text, "check_updates={}", a.updates.automatic).unwrap();
        let cfg = a.cleaner.options;
        let d = a.dock_config;
        write!(text, "advanced_sensors={}\nclean_targets={}\nclean_threshold_on={}\nclean_percent={}\nclean_timer_on={}\nclean_minutes={}\ndock_display={}\ndock_right={}\ndock_top={}\ndock_groups={}\n",
            a.sensor_source.is_some(), cfg.targets, cfg.threshold_on, cfg.percent, cfg.timer_on, cfg.minutes, d.display, d.right, d.top, d.groups).unwrap();
        for name in &a.cleaner.excluded {
            writeln!(text, "protect={name}").unwrap();
        }
        let temp = file.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temp, text)?;
        std::fs::rename(temp, file)
    }
}
#[test]
fn corrupt_settings() {
    let p =
        Prefs::parse("x=123\ny=-200\ninterval=999999\nscale=-5\nmetric=-1\nrange=100\ncustom=true");
    assert_eq!(p.location, Some((123, -200)));
    assert_eq!(p.ms, 250);
    assert_eq!(p.zoom, 0.85);
    assert_eq!((p.selected, p.range), (0, 2));
    assert_eq!(
        Prefs::parse("drawer_width=1350\ndrawer_height=720").extent,
        (1350., 720.)
    );
    let defaults = Prefs::parse("");
    assert_eq!(defaults.animation, Some(true));
    assert_eq!(Prefs::parse("animation=system").animation, None);
    assert_eq!(Prefs::parse("welcomed=true").animation, Some(true));
    assert!(defaults.auto_update);
    assert!(!Prefs::parse("check_updates=false").auto_update);
    assert_eq!(Prefs::parse("animation=true").animation, Some(true));
    assert_eq!(Prefs::parse("animation=false").animation, Some(false));
    assert_eq!(Prefs::parse("animation=other").animation, None);
    assert!(!defaults.channels && !defaults.advanced && defaults.gpu);
    assert!(!Prefs::parse("gpu=false").gpu);
    assert!(Prefs::parse("welcomed=false").gpu);
    assert!(Prefs::parse("mahm_channels=true").channels);
    assert_eq!(
        Prefs::parse("protect=Browser.EXE\nprotect=\nprotect=test.exe").excluded,
        ["browser.exe", "test.exe"]
    );
    for v in ["2", "3", "-1", "257", "999999999999999", "bogus"] {
        assert_eq!(
            Prefs::parse(&format!("clean_targets={v}")).cleaner.targets,
            0
        );
    }
    assert!(!defaults.cleaner.threshold_on && !defaults.cleaner.timer_on);
    let p = Prefs::parse("clean_percent=1000\nclean_minutes=-2\nclean_threshold_on=true\ndock_right=false\ndock_groups=0\n");
    assert_eq!(
        (p.cleaner.percent, p.cleaner.minutes, p.dock.groups),
        (95, 5, 1)
    );
    assert!(p.cleaner.threshold_on && !p.dock.right);
}

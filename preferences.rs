use crate::App;
use std::{io, path::PathBuf};
#[derive(Debug, Default)]
pub struct Prefs {
    pub location: Option<(i32, i32)>,
    pub zoom: f32,
    pub seen: bool,
    pub mini: bool,
    pub gpu: bool,
    pub custom: bool,
    pub ms: u32,
    pub selected: usize,
    pub range: usize,
}
fn location() -> io::Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(root).join("StillMeter").join("settings.ini"))
}
impl Prefs {
    fn parse(text: &str) -> Self {
        let value = |k: &str| {
            text.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(key, _)| *key == k)
                .map(|(_, v)| v)
        };
        let num = |k: &str| value(k).and_then(|v| v.parse::<i32>().ok());
        let yes = |k: &str| value(k) == Some("true");
        Self {
            location: num("x")
                .zip(num("y"))
                .filter(|(x, y)| x.unsigned_abs() < 100000 && y.unsigned_abs() < 100000),
            zoom: num("scale").unwrap_or(100).clamp(85, 180) as f32 / 100.,
            seen: yes("welcomed"),
            mini: yes("mini"),
            gpu: yes("gpu"),
            custom: yes("custom"),
            ms: num("interval")
                .filter(|x| (100..=60000).contains(x))
                .unwrap_or(250) as u32,
            selected: num("metric").unwrap_or(0).clamp(0, 4) as usize,
            range: num("range").unwrap_or(0).clamp(0, 2) as usize,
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
        let text=format!("welcomed={}\nx={}\ny={}\nscale={}\nmini={}\ngpu={}\ncustom={}\ninterval={}\nmetric={}\nrange={}\n",
            a.welcome.is_none(),a.position.0,a.position.1,(a.zoom*100.).round(),a.mini,a.monitor.enabled(),a.custom,a.last_custom,a.selected,a.range);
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
    assert!(!Prefs::parse("").seen);
}

//! Read published releases in the background. Only the user's click opens a browser.
use crate::http::Endpoint;
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub const HOME: &str = "https://github.com/SILENTGOD0726/StillMeter";
type Version = [u32; 3];
fn version(s: &str) -> Option<Version> {
    let mut parts = s.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if n.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

#[derive(Debug)]
pub struct Release {
    number: Version,
    pub label: String,
    pub url: String,
}

fn installer(item: &Value) -> Option<Release> {
    if item["draft"] != false || !item["published_at"].is_string() {
        return None;
    }
    let tag = item["tag_name"].as_str()?.strip_prefix('v')?;
    let number = version(tag)?;
    let name = format!("StillMeter-{tag}-Setup.exe");
    // Never pass an API-provided URL or command to ShellExecute.
    let url = format!("{HOME}/releases/download/v{tag}/{name}");
    item["assets"].as_array()?.iter().find(|a| {
        a["name"] == name
            && a["state"] == "uploaded"
            && a["size"].as_u64().is_some_and(|s| s > 0)
            && a["browser_download_url"] == url
    })?;
    let channel = if item["prerelease"].as_bool()? {
        " 预览版"
    } else {
        ""
    };
    Some(Release {
        number,
        label: format!("v{tag}{channel}"),
        url,
    })
}

fn latest(feed: &Value) -> Option<Release> {
    feed.as_array()?
        .iter()
        .filter_map(installer)
        .max_by_key(|r| r.number)
}

#[derive(Default)]
pub struct Checker {
    pub automatic: bool,
    pub available: Option<Release>,
    pending: Option<Receiver<Option<Release>>>,
    pub failed: bool,
    checked: bool,
}
impl Checker {
    pub fn checking(&self) -> bool {
        self.pending.is_some()
    }
    pub fn status(&self) -> String {
        if self.checking() {
            "正在检查 GitHub 更新…".into()
        } else if self.failed {
            "暂时无法检查更新，请重试或访问 GitHub。".into()
        } else if let Some(r) = &self.available {
            format!("发现新版本  {}", r.label)
        } else if self.checked {
            "已是最新版本".into()
        } else {
            "从 GitHub 获取版本信息，不上传监控记录。".into()
        }
    }
    pub fn start(&mut self) {
        if self.checking() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let _ = tx.send(Endpoint::Releases.get().ok().and_then(|v| latest(&v)));
            })
            .is_ok()
        {
            self.pending = Some(rx);
        } else {
            self.failed = true;
        }
    }
    pub fn finished(&mut self) -> bool {
        let Some(rx) = &self.pending else { return true };
        let received = match rx.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => None,
        };
        self.pending = None;
        self.apply(received);
        true
    }
    fn apply(&mut self, result: Option<Release>) {
        self.failed = result.is_none();
        if let Some(r) = result {
            self.checked = true;
            self.available = version(env!("CARGO_PKG_VERSION"))
                .filter(|v| r.number > *v)
                .map(|_| r);
        }
    }
}

#[cfg(test)]
pub fn example() -> Release {
    installer(&tests::fixture("3.1.0")).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    pub fn fixture(tag: &str) -> Value {
        let name = format!("StillMeter-{tag}-Setup.exe");
        json!({"draft":false,"published_at":"2026-01-01","prerelease":true,"tag_name":format!("v{tag}"),
            "assets":[{"name":name,"state":"uploaded","size":10,
            "browser_download_url":format!("{HOME}/releases/download/v{tag}/{name}")}]})
    }
    #[test]
    fn release_order_and_status() {
        let mut c = Checker::default();
        let mut draft = fixture("9.0.0");
        draft["draft"] = json!(true);
        let data = json!([fixture("3.0.9"), draft, fixture("3.0.10"), fixture("3.0.2")]);
        let r = latest(&data).unwrap();
        assert_eq!(r.number, [3, 0, 10]);
        assert_eq!(r.label, "v3.0.10 预览版");
        c.apply(installer(&fixture("99.0.1")));
        assert!(c.status().contains("发现新版本"));
        c.apply(None);
        assert!(c.available.is_some() && c.failed);
        c.apply(installer(&fixture(env!("CARGO_PKG_VERSION"))));
        assert!(c.available.is_none() && c.status().contains("已是最新"));
        c.apply(installer(&fixture("1.0.0")));
        assert!(c.available.is_none());
    }
    #[test]
    fn reject_invalid_or_unpublished() {
        for tag in [
            "3.0",
            "3.0.2.0",
            "3.0.-2",
            "3.0.2/../other",
            "3.0.02",
            "3.0.2-beta",
            "3.0.2?x",
        ] {
            assert!(installer(&fixture(tag)).is_none());
        }
        for (key, value) in [
            (
                "browser_download_url",
                json!("https://example.org/evil.exe"),
            ),
            ("name", json!("Other.exe")),
            ("size", json!(0)),
            ("state", json!("open")),
        ] {
            let mut r = fixture("3.1.0");
            r["assets"][0][key] = value;
            assert!(installer(&r).is_none());
        }
        let mut r = fixture("3.1.0");
        r["published_at"] = Value::Null;
        assert!(installer(&r).is_none());
        assert!(latest(&json!({"message":"rate limited"})).is_none());
    }
    #[test]
    #[ignore = "explicit live check against the public GitHub feed"]
    fn github_live() {
        let feed = Endpoint::Releases.get().unwrap();
        let r = latest(&feed).unwrap();
        println!("{} {}", r.label, r.url);
    }
}

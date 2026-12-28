//! Check metadata in the background. Downloads and installation each require a click.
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

#[derive(Clone, Debug)]
pub struct Release {
    number: Version,
    pub label: String,
    pub url: String,
    size: usize,
    digest: String,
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
    let asset = item["assets"].as_array()?.iter().find(|a| {
        a["name"] == name
            && a["state"] == "uploaded"
            && a["size"].as_u64().is_some_and(|s| s > 0)
            && a["browser_download_url"] == url
    })?;
    let size = usize::try_from(asset["size"].as_u64()?).ok()?;
    let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    if size > 32 * 1024 * 1024
        || digest.len() != 64
        || !digest.bytes().all(|x| x.is_ascii_hexdigit())
    {
        return None;
    }
    let channel = if item["prerelease"].as_bool()? {
        " 预览版"
    } else {
        ""
    };
    Some(Release {
        number,
        size,
        digest: digest.to_ascii_lowercase(),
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
    transfer: Option<Receiver<Download>>,
    pub ready: Option<Verified>,
    pub problem: Option<&'static str>,
    pub progress: usize,
}
impl Checker {
    pub fn checking(&self) -> bool {
        self.pending.is_some()
    }
    pub fn status(&self) -> String {
        if self.transfer.is_some() {
            return format!("正在下载更新包   {}%", self.progress);
        }
        if self.ready.is_some() {
            return "SHA-256 校验通过，请先导出需要保留的记录。".into();
        }
        if let Some(error) = self.problem {
            return error.into();
        }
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
        if self.checking() || self.transfer.is_some() || self.ready.is_some() {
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
        self.problem = None;
        self.available = None;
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
    installer(&tests::fixture("3.1.1")).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    pub fn fixture(tag: &str) -> Value {
        let name = format!("StillMeter-{tag}-Setup.exe");
        json!({"draft":false,"published_at":"2026-01-01","prerelease":true,"tag_name":format!("v{tag}"),
            "assets":[{"name":name,"state":"uploaded","size":10,"digest":format!("sha256:{}","0".repeat(64)),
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
        let mut stable = fixture("3.1.0");
        stable["prerelease"] = json!(false);
        let release = latest(&json!([fixture("3.0.3"), stable])).unwrap();
        assert_eq!(release.label, "v3.1.0");
        assert_eq!(
            release.url,
            format!("{HOME}/releases/download/v3.1.0/StillMeter-3.1.0-Setup.exe")
        );
        c.apply(installer(&fixture("99.0.1")));
        assert!(c.status().contains("发现新版本"));
        c.apply(None);
        assert!(c.available.is_none() && c.failed);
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
            ("digest", json!("sha256:foo")),
            ("size", json!(999999999)),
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

fn sha256(data: &[u8]) -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::*;
    let mut provider = std::ptr::null_mut();
    let mut hash = [0u8; 32];
    let len = u32::try_from(data.len()).ok()?;
    unsafe {
        if BCryptOpenAlgorithmProvider(&mut provider, BCRYPT_SHA256_ALGORITHM, std::ptr::null(), 0)
            < 0
        {
            return None;
        }
        let code = BCryptHash(
            provider,
            std::ptr::null(),
            0,
            data.as_ptr(),
            len,
            hash.as_mut_ptr(),
            32,
        );
        BCryptCloseAlgorithmProvider(provider, 0);
        if code < 0 {
            return None;
        }
    }
    Some(hash.iter().map(|b| format!("{b:02x}")).collect())
}
pub struct Verified {
    pub path: std::path::PathBuf,
    // Deny modification or replacement until Windows has opened the image.
    _lock: std::fs::File,
}
enum Download {
    Progress(usize),
    Done(Result<Verified, &'static str>),
}
impl Release {
    fn verify(&self, data: &[u8]) -> bool {
        data.len() == self.size
            && data.starts_with(b"MZ")
            && sha256(data).as_deref() == Some(&self.digest)
    }
    fn download(&self, tx: &mpsc::Sender<Download>) -> Result<Verified, &'static str> {
        use std::{
            fs,
            io::{Read, Write},
            os::windows::fs::OpenOptionsExt,
        };
        let mut last = 0;
        let data = crate::http::package(self.number, self.size, |count| {
            let pct = count * 100 / self.size;
            if pct > last {
                let _ = tx.send(Download::Progress(pct));
                last = pct;
            }
        })
        .map_err(|_| "下载失败，请重试或前往 GitHub 项目主页。")?;
        if !self.verify(&data) {
            return Err("安装包校验失败，已阻止安装。请重试或访问 GitHub。");
        }
        let io_error = "无法保存安装包，请检查磁盘空间或目录权限。";
        let root = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(io_error)?)
            .join("StillMeter-3")
            .join("Updates");
        fs::create_dir_all(&root).map_err(|_| io_error)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| io_error)?
            .as_nanos();
        let [a, b, c] = self.number;
        let path = root.join(format!("StillMeter-{a}.{b}.{c}-{stamp}-Setup.exe"));
        {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .share_mode(0)
                .open(&path)
                .map_err(|_| io_error)?;
            f.write_all(&data)
                .and_then(|_| f.sync_all())
                .map_err(|_| io_error)?;
        }
        // Preserve the Internet zone for Windows' own launch checks.
        let mut zone = path.as_os_str().to_owned();
        zone.push(":Zone.Identifier");
        fs::write(
            zone,
            format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={}\r\n", self.url),
        )
        .map_err(|_| io_error)?;
        let mut lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .map_err(|_| io_error)?;
        let mut disk = Vec::new();
        (&mut lock)
            .take(self.size as u64 + 1)
            .read_to_end(&mut disk)
            .map_err(|_| io_error)?;
        if !self.verify(&disk) {
            return Err("磁盘文件校验失败，已阻止安装。");
        }
        Ok(Verified { path, _lock: lock })
    }
}
impl Checker {
    pub fn downloading(&self) -> bool {
        self.transfer.is_some()
    }
    pub fn download(&mut self) {
        if self.checking() || self.downloading() || self.ready.is_some() {
            return;
        }
        let Some(r) = self.available.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.problem = None;
        self.progress = 0;
        if std::thread::Builder::new()
            .name("release-download".into())
            .spawn(move || {
                let value = r.download(&tx);
                let _ = tx.send(Download::Done(value));
            })
            .is_ok()
        {
            self.transfer = Some(rx);
        } else {
            self.problem = Some("无法开始下载，请重试。");
        }
    }
    pub fn poll_download(&mut self) -> bool {
        let Some(rx) = &self.transfer else {
            return true;
        };
        loop {
            match rx.try_recv() {
                Ok(Download::Progress(p)) => self.progress = p,
                Err(TryRecvError::Empty) => return false,
                Ok(Download::Done(Ok(v))) => {
                    self.ready = Some(v);
                    break;
                }
                Ok(Download::Done(Err(e))) => {
                    self.problem = Some(e);
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.problem = Some("下载中断，请重试。");
                    break;
                }
            }
        }
        self.transfer = None;
        true
    }
}
#[test]
fn verify_before_launch() {
    let mut r = example();
    assert_eq!(
        sha256(b"abc").unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    r.size = 6;
    r.digest = sha256(b"MZtest").unwrap();
    assert!(r.verify(b"MZtest"));
    assert!(!r.verify(b"MZfake"));
    assert!(!r.verify(b"MZtes"));
}
#[test]
#[ignore = "download the public installer to memory only, never execute"]
fn live_download() {
    let feed = Endpoint::Releases.get().unwrap();
    let r = latest(&feed).unwrap();
    let data = crate::http::package(r.number, r.size, |_| {}).unwrap();
    assert!(r.verify(&data));
    println!("{} {} bytes verified", r.label, data.len());
}

#[test]
#[ignore = "opt-in staging check, requires an isolated LOCALAPPDATA below build"]
fn stage_public_installer_without_launching() {
    let root = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .canonicalize()
        .unwrap();
    assert!(root.starts_with(std::path::Path::new("build").canonicalize().unwrap()));
    let feed = Endpoint::Releases.get().unwrap();
    let mut check = Checker {
        available: latest(&feed),
        ..Default::default()
    };
    check.download();
    let begin = std::time::Instant::now();
    while !check.poll_download() {
        assert!(begin.elapsed().as_secs() < 120);
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    assert!(check.problem.is_none(), "{:?}", check.problem);
    let verified = check.ready.unwrap();
    assert_eq!(check.progress, 100);
    assert!(verified.path.canonicalize().unwrap().starts_with(root));
    assert!(std::fs::OpenOptions::new()
        .write(true)
        .open(&verified.path)
        .is_err());
    let mut zone = verified.path.as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    assert!(std::fs::read_to_string(zone).unwrap().contains("ZoneId=3"));
    println!(
        "verified {} bytes, zone and file lock OK",
        verified.path.metadata().unwrap().len()
    );
}

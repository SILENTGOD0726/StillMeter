//! Bounded WinHTTP transport. Only the installer follows a validated CDN redirect.
use serde_json::Value;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{Foundation::GetLastError, Networking::WinHttp::*},
};
struct Http(*mut c_void);
impl Http {
    fn checked(handle: *mut c_void) -> Result<Self, String> {
        if handle.is_null() {
            Err(last_error())
        } else {
            Ok(Self(handle))
        }
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn last_error() -> String {
    format!("Windows 错误 {}", unsafe { GetLastError() })
}

pub enum Endpoint {
    Loopback(u16),
    Releases,
}
impl Endpoint {
    pub fn get(self) -> Result<Value, String> {
        // No caller-supplied hosts or paths. Sensor requests never leave loopback.
        let (host, port, path, flags, access, timeout) = match self {
            Self::Loopback(port) => (
                w!("127.0.0.1"),
                port,
                w!("/data.json"),
                0,
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                1000,
            ),
            Self::Releases => (
                w!("api.github.com"),
                443,
                w!("/repos/SILENTGOD0726/StillMeter/releases?per_page=20"),
                WINHTTP_FLAG_SECURE,
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                4000,
            ),
        };
        let body = read(
            host,
            port,
            path,
            flags,
            access,
            timeout,
            1024 * 1024,
            false,
            &mut |_| {},
        )?;
        serde_json::from_slice(&body).map_err(|_| "无法解析响应数据".into())
    }
}
pub fn package(
    version: [u32; 3],
    size: usize,
    mut progress: impl FnMut(usize),
) -> Result<Vec<u8>, String> {
    let [a, b, c] = version;
    let path = crate::wide(&format!(
        "/SILENTGOD0726/StillMeter/releases/download/v{a}.{b}.{c}/StillMeter-{a}.{b}.{c}-Setup.exe"
    ));
    read(
        w!("github.com"),
        443,
        path.as_ptr(),
        WINHTTP_FLAG_SECURE,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        10000,
        size,
        true,
        &mut progress,
    )
}
fn cdn_path(url: &str) -> Option<&str> {
    let path = url.strip_prefix("https://release-assets.githubusercontent.com")?;
    (path.starts_with("/github-production-release-asset/") && !path.chars().any(char::is_control))
        .then_some(path)
}
#[allow(clippy::too_many_arguments)]
fn read(
    host: *const u16,
    port: u16,
    path: *const u16,
    flags: u32,
    access: u32,
    timeout: i32,
    limit: usize,
    redirect: bool,
    progress: &mut dyn FnMut(usize),
) -> Result<Vec<u8>, String> {
    unsafe {
        let session = Http::checked(WinHttpOpen(w!("StillMeter"), access, null(), null(), 0))?;
        if WinHttpSetTimeouts(session.0, timeout, timeout, timeout, timeout + 200) == 0 {
            return Err(last_error());
        }
        let server = Http::checked(WinHttpConnect(session.0, host, port, 0))?;
        let request = Http::checked(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            path,
            null(),
            null(),
            null(),
            flags,
        ))?;
        let features =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        if WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&features as *const u32).cast(),
            4,
        ) == 0
        {
            return Err(last_error());
        }
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, null_mut()) == 0
        {
            return Err(last_error());
        }
        let mut code = 0u32;
        let mut len = 4;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut code as *mut u32).cast(),
            &mut len,
            null_mut(),
        ) == 0
        {
            return Err(last_error());
        }
        if redirect && matches!(code, 301 | 302 | 303 | 307 | 308) {
            let mut dest = vec![0u16; 8192];
            let mut bytes = (dest.len() * 2) as u32;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                dest.as_mut_ptr().cast(),
                &mut bytes,
                null_mut(),
            ) == 0
                || bytes as usize > dest.len() * 2
            {
                return Err(last_error());
            }
            let location = String::from_utf16_lossy(&dest[..bytes as usize / 2]);
            let relative = crate::wide(cdn_path(&location).ok_or("非预期下载地址")?);
            return read(
                w!("release-assets.githubusercontent.com"),
                443,
                relative.as_ptr(),
                flags,
                access,
                timeout,
                limit,
                false,
                progress,
            );
        }
        if code != 200 {
            return Err(format!("HTTP {code}"));
        }
        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        let start = Instant::now();
        loop {
            let mut count = 0;
            if WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut count,
            ) == 0
            {
                return Err(last_error());
            }
            if count == 0 {
                break;
            }
            if body.len() + count as usize > limit
                || start.elapsed() > Duration::from_secs(if timeout >= 10000 { 120 } else { 4 })
            {
                return Err("响应超限".into());
            }
            body.extend_from_slice(&chunk[..count as usize]);
            progress(body.len());
        }
        Ok(body)
    }
}
#[test]
fn reject_cross_host_redirects() {
    assert!(cdn_path(
        "https://release-assets.githubusercontent.com/github-production-release-asset/1/a?x=1"
    )
    .is_some());
    for url in ["http://release-assets.githubusercontent.com/github-production-release-asset/x","https://release-assets.githubusercontent.com.example.org/github-production-release-asset/x","https://example.org/"] {assert!(cdn_path(url).is_none());}
}

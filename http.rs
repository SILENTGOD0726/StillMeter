//! Bounded JSON transport shared by the two read-only data sources.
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
        const MAX_BODY: usize = 1024 * 1024;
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
            let features = WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_AUTHENTICATION;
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
                if body.len() + count as usize > MAX_BODY
                    || start.elapsed() > Duration::from_secs(4)
                {
                    return Err("响应超限".into());
                }
                body.extend_from_slice(&chunk[..count as usize]);
            }
            serde_json::from_slice(&body).map_err(|_| "无法解析响应数据".into())
        }
    }
}

//! Single writer per interactive session and settings directory.
use super::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
pub const ACTIVATE: u32 = WM_APP + 94;
pub struct Guard(HANDLE, Vec<u16>);
impl Guard {
    pub unsafe fn register(&self, hwnd: HWND) {
        SetPropW(hwnd, self.1.as_ptr(), self.0);
    }
    pub unsafe fn acquire() -> Result<Self, ()> {
        let root = std::env::var("LOCALAPPDATA")
            .unwrap_or_default()
            .to_lowercase();
        // A deterministic namespace for separate portable/test profiles. Not a secret.
        let id = root.bytes().fold(14695981039346656037u64, |x, b| {
            (x ^ u64::from(b)).wrapping_mul(1099511628211)
        });
        let key = wide(&format!("Local\\StillMeter.V3.{id:016x}"));
        let h = CreateMutexW(null(), 0, key.as_ptr());
        let err = GetLastError();
        if h.is_null() {
            return Err(());
        }
        let guard = Self(h, key);
        if err != ERROR_ALREADY_EXISTS {
            return Ok(guard);
        }
        for _ in 0..60 {
            let mut target = null_mut();
            loop {
                target = FindWindowExW(null_mut(), target, w!("StillMeterV3"), null());
                if target.is_null() {
                    break;
                }
                if !GetPropW(target, guard.1.as_ptr()).is_null() {
                    let mut pid = 0;
                    GetWindowThreadProcessId(target, &mut pid);
                    AllowSetForegroundWindow(pid);
                    PostMessageW(target, ACTIVATE, 0, 0);
                    return Err(());
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Err(())
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

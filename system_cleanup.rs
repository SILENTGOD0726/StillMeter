//! One-shot system cleanup. The normal monitor keeps its existing access token.
use std::{
    mem::{size_of, zeroed},
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Security::*,
        System::{
            Com::{
                CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            },
            LibraryLoader::{GetModuleHandleW, GetProcAddress},
            Memory::SetSystemFileCacheSize,
            Threading::*,
        },
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
};

pub const FILE_CACHE: u8 = 2;
pub const STANDBY_LOW: u8 = 4;
pub const WORKING_SETS: u8 = 8;
pub const STANDBY_ALL: u8 = 16;
pub const MODIFIED: u8 = 32;
pub const SYSTEM_MASK: u8 = FILE_CACHE | STANDBY_LOW | WORKING_SETS | STANDBY_ALL | MODIFIED;

const SWITCH: &str = "--system-memory-cleanup=";
const EXIT_MAGIC: u32 = 0x534d_0000;

const OPERATIONS: [(u8, &str); 5] = [
    (WORKING_SETS, "系统工作集"),
    (FILE_CACHE, "文件缓存"),
    (MODIFIED, "修改页"),
    (STANDBY_ALL, "完整待机页"),
    (STANDBY_LOW, "低优先级待机页"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Status {
    Unselected = 0,
    Done = 1,
    Privilege = 2,
    Unsupported = 3,
    SystemRejected = 4,
    TokenError = 5,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Unselected => "",
            Self::Done => "成功",
            Self::Privilege => "权限不足",
            Self::Unsupported => "系统不支持",
            Self::SystemRejected => "系统拒绝",
            Self::TokenError => "令牌错误",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report([Status; OPERATIONS.len()]);
impl Report {
    fn encode(self) -> u32 {
        self.0
            .iter()
            .enumerate()
            .fold(EXIT_MAGIC, |code, (n, status)| {
                code | ((*status as u32) << (n * 3))
            })
    }

    fn decode(code: u32, targets: u8) -> Option<Self> {
        if code & 0xffff_8000 != EXIT_MAGIC {
            return None;
        }
        let mut output = [Status::Unselected; OPERATIONS.len()];
        for (i, (bit, _)) in OPERATIONS.iter().enumerate() {
            let status = match (code >> (i * 3)) & 7 {
                0 => Status::Unselected,
                1 => Status::Done,
                2 => Status::Privilege,
                3 => Status::Unsupported,
                4 => Status::SystemRejected,
                5 => Status::TokenError,
                _ => return None,
            };
            if (*bit & targets != 0) == (status == Status::Unselected) {
                return None;
            }
            output[i] = status;
        }
        Some(Self(output))
    }

    pub fn summary(self) -> String {
        OPERATIONS
            .iter()
            .zip(self.0)
            .filter(|(_, s)| *s != Status::Unselected)
            .map(|((_, name), status)| format!("{name} {}", status.label()))
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn has_failure(self) -> bool {
        self.0
            .iter()
            .any(|s| !matches!(s, Status::Unselected | Status::Done))
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = Handle(token);
        let mut state: TOKEN_ELEVATION = zeroed();
        let mut len = 0;
        GetTokenInformation(
            token.0,
            TokenElevation,
            (&mut state as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        ) != 0
            && state.TokenIsElevated != 0
    }
}

// Enable an existing privilege during one operation, then restore its previous state.
unsafe fn with_privilege(name: *const u16, task: impl FnOnce() -> Status) -> Status {
    let mut token = null_mut();
    if OpenProcessToken(
        GetCurrentProcess(),
        TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES,
        &mut token,
    ) == 0
    {
        return Status::TokenError;
    }
    let token = Handle(token);
    let mut luid = zeroed();
    if LookupPrivilegeValueW(null(), name, &mut luid) == 0 {
        return Status::TokenError;
    }
    let new = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    let mut old: TOKEN_PRIVILEGES = zeroed();
    let mut size = 0;
    if AdjustTokenPrivileges(
        token.0,
        0,
        &new,
        size_of::<TOKEN_PRIVILEGES>() as u32,
        &mut old,
        &mut size,
    ) == 0
    {
        return Status::TokenError;
    }
    if GetLastError() == ERROR_NOT_ALL_ASSIGNED {
        return Status::Privilege;
    }
    let result = task();
    if old.PrivilegeCount != 0
        && AdjustTokenPrivileges(token.0, 0, &old, 0, null_mut(), null_mut()) == 0
    {
        return Status::TokenError;
    }
    result
}

fn flush_file_cache() -> Status {
    unsafe {
        with_privilege(w!("SeIncreaseQuotaPrivilege"), || {
            if SetSystemFileCacheSize(usize::MAX, usize::MAX, 0) != 0 {
                Status::Done
            } else if matches!(
                GetLastError(),
                ERROR_PRIVILEGE_NOT_HELD | ERROR_ACCESS_DENIED
            ) {
                Status::Privilege
            } else {
                Status::SystemRejected
            }
        })
    }
}

fn memory_list_command(command: u32) -> Status {
    // The native information class is optional and Windows may reject it.
    const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
    unsafe {
        let module = GetModuleHandleW(w!("ntdll.dll"));
        if module.is_null() {
            return Status::Unsupported;
        }
        let Some(proc) = GetProcAddress(module, c"NtSetSystemInformation".as_ptr().cast()) else {
            return Status::Unsupported;
        };
        let set: unsafe extern "system" fn(u32, *const u32, u32) -> i32 = std::mem::transmute(proc);
        with_privilege(w!("SeProfileSingleProcessPrivilege"), || {
            const STATUS_INVALID_INFO_CLASS: u32 = 0xc0000003;
            const STATUS_NOT_IMPLEMENTED: u32 = 0xc0000002;
            const STATUS_ACCESS_DENIED: u32 = 0xc0000022;
            const STATUS_PRIVILEGE_NOT_HELD: u32 = 0xc0000061;
            let status = set(
                SYSTEM_MEMORY_LIST_INFORMATION,
                &command,
                size_of::<u32>() as u32,
            );
            match status as u32 {
                STATUS_INVALID_INFO_CLASS | STATUS_NOT_IMPLEMENTED => Status::Unsupported,
                STATUS_PRIVILEGE_NOT_HELD | STATUS_ACCESS_DENIED => Status::Privilege,
                _ if status >= 0 => Status::Done,
                _ => Status::SystemRejected,
            }
        })
    }
}

pub fn run_as_admin(targets: u8) -> Report {
    const EMPTY_WORKING_SETS: u32 = 2;
    const FLUSH_MODIFIED_LIST: u32 = 3;
    const PURGE_STANDBY_LIST: u32 = 4;
    const PURGE_LOW_PRIORITY_STANDBY_LIST: u32 = 5;
    let elevated = is_elevated();
    let mut outcomes = [Status::Unselected; OPERATIONS.len()];
    // Release working sets and finish page writeback before purging standby data.
    for (i, (bit, _)) in OPERATIONS.iter().enumerate() {
        if targets & bit == 0 {
            continue;
        }
        outcomes[i] = if elevated {
            match *bit {
                WORKING_SETS => memory_list_command(EMPTY_WORKING_SETS),
                FILE_CACHE => flush_file_cache(),
                MODIFIED => memory_list_command(FLUSH_MODIFIED_LIST),
                STANDBY_ALL => memory_list_command(PURGE_STANDBY_LIST),
                STANDBY_LOW => memory_list_command(PURGE_LOW_PRIORITY_STANDBY_LIST),
                _ => unreachable!(),
            }
        } else {
            Status::Privilege
        };
    }
    Report(outcomes)
}

fn request_mask(arg: &str) -> Option<u8> {
    let bits = arg.strip_prefix(SWITCH)?.parse::<u8>().ok()?;
    let duplicate_standby = bits & STANDBY_ALL != 0 && bits & STANDBY_LOW != 0;
    (bits != 0 && bits & !SYSTEM_MASK == 0 && !duplicate_standby).then_some(bits)
}

/// Returns a process result only in worker mode. This method never requests elevation.
pub fn worker_exit_code() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    let arg = first.to_str()?;
    if !arg.starts_with(SWITCH) {
        return None;
    }
    let validated = request_mask(arg).filter(|_| args.next().is_none());
    Some(validated.map_or(87, |bits| run_as_admin(bits).encode() as i32))
}

pub fn prompt_and_run(targets: u8, owner: usize) -> Result<Report, String> {
    let parameters = format!("{SWITCH}{targets}");
    if request_mask(&parameters).is_none() {
        return Err("清理范围无效".into());
    }
    let args: Vec<u16> = parameters.encode_utf16().chain([0]).collect();
    let executable: Vec<u16> = std::env::current_exe()
        .map_err(|_| "无法定位 StillMeter")?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    unsafe {
        let hr = CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        if hr < 0 {
            return Err(format!("无法打开授权提示（0x{:08X}）", hr as u32));
        }
        let mut info: SHELLEXECUTEINFOW = zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.hwnd = owner as HWND;
        info.lpVerb = w!("runas");
        info.lpFile = executable.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_HIDE;
        let launched = ShellExecuteExW(&mut info);
        let error = GetLastError();
        CoUninitialize();
        if launched == 0 {
            return Err(if error == ERROR_CANCELLED {
                "已取消 Windows 授权，清理未执行。".into()
            } else {
                format!("无法启动管理员清理（Windows 错误 {error}）")
            });
        }
        if info.hProcess.is_null() {
            return Err("Windows 未返回清理进程句柄".into());
        }
        let child = Handle(info.hProcess);
        let mut code = 0;
        if WaitForSingleObject(child.0, INFINITE) != WAIT_OBJECT_0
            || GetExitCodeProcess(child.0, &mut code) == 0
        {
            return Err("无法读取系统清理结果".into());
        }
        Report::decode(code, targets).ok_or_else(|| format!("系统清理进程异常退出（0x{code:08X}）"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_worker_arguments_and_results() {
        assert_eq!(request_mask("--system-memory-cleanup=46"), Some(46));
        for invalid in ["1", "0", "128", "20", "46 --other", "2 & notepad"] {
            assert_eq!(request_mask(&format!("{SWITCH}{invalid}")), None);
        }
        let done = Report([
            Status::Done,
            Status::Privilege,
            Status::Unselected,
            Status::Unselected,
            Status::Done,
        ]);
        assert_eq!(
            Report::decode(done.encode(), WORKING_SETS | FILE_CACHE | STANDBY_LOW),
            Some(done)
        );
        assert_eq!(Report::decode(done.encode(), FILE_CACHE), None);
        assert_eq!(Report::decode(0, FILE_CACHE), None);
    }

    #[test]
    #[ignore]
    fn limited_token_reports_privilege_failure() {
        assert!(!is_elevated(), "Run this check from a standard token");
        let report = run_as_admin(SYSTEM_MASK & !STANDBY_LOW);
        assert!(report.has_failure());
        assert!(report
            .0
            .iter()
            .all(|s| matches!(s, Status::Unselected | Status::Privilege)));
        println!("{}", report.summary());
    }
}

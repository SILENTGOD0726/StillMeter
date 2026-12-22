//! Static, local hardware inventory. Call once from a worker, never on the sample timer.
//! Only model strings and capacity counters are read. No device IDs or serial numbers
//! are needed; the display-class device set is restricted to devices actually present.
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*,
    Foundation::{
        GetLastError, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, INVALID_HANDLE_VALUE,
    },
    System::{Registry::*, SystemInformation::*, Threading::GetActiveProcessorCount},
};

const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
const CPU: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
const VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const GIB: f64 = 1_073_741_824.0;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn decode(s: &[u16]) -> String {
    let len = s.iter().position(|&ch| ch == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..len])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn string_at(key: &str, field: &str) -> Result<String, u32> {
    let mut text = [0u16; 512];
    let mut bytes = size_of_val(&text) as u32;
    let err = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(field).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if err != 0 {
        return Err(err);
    }
    let value = decode(&text);
    match value.to_ascii_lowercase().as_str() {
        ""
        | "default string"
        | "system manufacturer"
        | "system product name"
        | "base board product name"
        | "to be filled by o.e.m."
        | "not specified"
        | "unknown"
        | "none"
        | "n/a" => Err(13), // ERROR_INVALID_DATA
        _ => Ok(value),
    }
}
fn manufacturer_and_model(manufacturer: &str, model: &str) -> String {
    let maker = string_at(BIOS, manufacturer);
    let model = string_at(BIOS, model);
    match (maker, model) {
        (Ok(m), Ok(v)) if v.to_lowercase().starts_with(&m.to_lowercase()) => v,
        (Ok(m), Ok(v)) => format!("{m} · {v}"),
        (Err(_), Ok(v)) => format!("{v} · 固件未提供厂商"),
        (Ok(m), Err(code)) => format!("{m} · 固件型号不可用 ({code})，请查 BIOS"),
        (Err(_), Err(code)) => format!("固件信息不可用 ({code})，请查 BIOS 或机身标签"),
    }
}

// GetLogicalProcessorInformationEx returns a variable-size record for each physical
// core. Counting affinity bits or dividing the SMT count by two fails on hybrid CPUs.
fn count_cores(mut bytes: &[u8]) -> Option<u32> {
    let mut total = 0;
    while !bytes.is_empty() {
        let tag = i32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?);
        let size = u32::from_ne_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
        if size < 8 || size > bytes.len() {
            return None;
        }
        if tag == RelationProcessorCore {
            total += 1;
        }
        bytes = &bytes[size..];
    }
    (total > 0).then_some(total)
}
fn topology() -> String {
    let logical = unsafe { GetActiveProcessorCount(u16::MAX) };
    let threads = if logical > 0 {
        format!("{logical} 线程")
    } else {
        format!("线程数读取失败 ({})，请查任务管理器", unsafe {
            GetLastError()
        })
    };
    let result = (|| -> Result<u32, u32> {
        unsafe {
            let mut size = 0u32;
            GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut size);
            let err = GetLastError();
            if err != ERROR_INSUFFICIENT_BUFFER || size == 0 {
                return Err(err);
            }
            // Keep the Windows buffer pointer naturally aligned on x64.
            let mut aligned = vec![0u64; (size as usize).div_ceil(8)];
            if GetLogicalProcessorInformationEx(
                RelationProcessorCore,
                aligned.as_mut_ptr().cast(),
                &mut size,
            ) == 0
            {
                return Err(GetLastError());
            }
            let bytes = std::slice::from_raw_parts(aligned.as_ptr().cast::<u8>(), size as usize);
            count_cores(bytes).ok_or(13)
        }
    })();
    match result {
        Ok(n) => format!("{n} 核心 · {threads}"),
        Err(code) => format!("{threads} · 核心拓扑不可用 ({code})，请查任务管理器"),
    }
}

fn capacity(bytes: u64) -> String {
    if bytes == 0 {
        return "无专用显存".into();
    }
    if bytes < (1 << 30) {
        return format!("{} MiB", bytes / (1 << 20));
    }
    let g = bytes as f64 / GIB;
    if g.fract() == 0. {
        format!("{g:.0} GiB")
    } else {
        format!("{g:.2} GiB")
    }
}
fn memory() -> String {
    unsafe {
        let mut kib = 0u64;
        let installed = if GetPhysicallyInstalledSystemMemory(&mut kib) != 0 && kib != 0 {
            format!("已安装 {}", capacity(kib.saturating_mul(1024)))
        } else {
            format!("固件容量不可用 ({})", GetLastError())
        };
        let mut mem: MEMORYSTATUSEX = zeroed();
        mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut mem) != 0 {
            format!("{installed} · 系统可用总量 {}", capacity(mem.ullTotalPhys))
        } else {
            format!(
                "{installed} · 系统读数失败 ({}), 请查任务管理器",
                GetLastError()
            )
        }
    }
}

fn device_name(set: HDEVINFO, d: &SP_DEVINFO_DATA) -> Result<String, u32> {
    let mut text = [0u16; 512];
    for key in [SPDRP_FRIENDLYNAME, SPDRP_DEVICEDESC] {
        if unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                set,
                d,
                key,
                null_mut(),
                text.as_mut_ptr().cast(),
                size_of_val(&text) as u32,
                null_mut(),
            )
        } != 0
        {
            let name = decode(&text);
            if !name.is_empty() {
                return Ok(name);
            }
        }
    }
    Err(unsafe { GetLastError() })
}

fn video_memory(set: HDEVINFO, d: &SP_DEVINFO_DATA) -> Result<u64, u32> {
    unsafe {
        let key = SetupDiOpenDevRegKey(set, d, DICS_FLAG_GLOBAL, 0, DIREG_DRV, KEY_QUERY_VALUE);
        if key == INVALID_HANDLE_VALUE {
            return Err(GetLastError());
        }
        // Win32_VideoController.AdapterRAM is a 32-bit field and can silently report
        // less than 4 GiB on an 8/16 GiB device. Never use it as a fallback.
        let mut bytes = 0u64;
        let mut n = size_of::<u64>() as u32;
        let err = RegGetValueW(
            key,
            null(),
            wide("HardwareInformation.qwMemorySize").as_ptr(),
            RRF_RT_REG_QWORD,
            null_mut(),
            (&mut bytes as *mut u64).cast(),
            &mut n,
        );
        RegCloseKey(key);
        if err == 0 {
            Ok(bytes)
        } else {
            Err(err)
        }
    }
}
fn adapters() -> Vec<(String, String)> {
    unsafe {
        let set = SetupDiGetClassDevsW(&GUID_DEVCLASS_DISPLAY, null(), null_mut(), DIGCF_PRESENT);
        let mut list = Vec::new();
        let mut failure = None;
        if set == INVALID_HANDLE_VALUE as isize {
            failure = Some(GetLastError());
        } else {
            for i in 0u32.. {
                let mut d: SP_DEVINFO_DATA = zeroed();
                d.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
                if SetupDiEnumDeviceInfo(set, i, &mut d) == 0 {
                    let code = GetLastError();
                    if code != ERROR_NO_MORE_ITEMS {
                        failure = Some(code)
                    }
                    break;
                }
                let name = device_name(set, &d)
                    .unwrap_or_else(|code| format!("设备名称不可读 ({code})，请查设备管理器"));
                let mem = video_memory(set, &d);
                let value = match mem {
                    Ok(0) => format!("{name} · 无专用显存"),
                    Ok(b) => format!("{name} · {} 专用显存", capacity(b)),
                    Err(2 | 13 | 1630) => format!("{name} · 驱动未报显存，请查任务管理器"),
                    Err(code) => format!("{name} · 显存不可读 ({code})，请查任务管理器"),
                };
                list.push((mem.unwrap_or(0), value));
            }
            SetupDiDestroyDeviceInfoList(set);
        }
        list.sort_by_key(|x| std::cmp::Reverse(x.0));
        let mut out: Vec<_> = list
            .into_iter()
            .enumerate()
            .map(|(i, (_, v))| (format!("显卡 {}", i + 1), v))
            .collect();
        if let Some(code) = failure {
            out.push((
                "显卡".into(),
                format!("枚举显示设备失败 ({code})，请查设备管理器"),
            ))
        } else if out.is_empty() {
            out.push((
                "显卡".into(),
                "系统未列出显示设备，请检查驱动或远程会话".into(),
            ))
        }
        out
    }
}

fn os_name(mut product: String, build: u32) -> String {
    // Older Windows 11 builds still write "Windows 10" to ProductName.
    // Preserve the edition and do not rewrite Windows Server names.
    if build >= 22000 && product.starts_with("Windows 10") {
        product = product.replacen("Windows 10", "Windows 11", 1);
    }
    product
}
fn operating_system() -> String {
    unsafe {
        let build = string_at(VERSION, "CurrentBuildNumber")
            .ok()
            .and_then(|s| s.parse::<u32>().ok());
        let mut rev = 0u32;
        let mut len = size_of::<u32>() as u32;
        let got_rev = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(VERSION).as_ptr(),
            wide("UBR").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut rev as *mut u32).cast(),
            &mut len,
        ) == 0;
        let name = string_at(VERSION, "ProductName")
            .map(|v| os_name(v, build.unwrap_or(0)))
            .unwrap_or_else(|code| format!("Windows · 版本名不可读 ({code})"));
        let version = string_at(VERSION, "DisplayVersion")
            .or_else(|_| string_at(VERSION, "ReleaseId"))
            .unwrap_or_else(|_| "发布号未提供".into());
        let mut native: SYSTEM_INFO = zeroed();
        GetNativeSystemInfo(&mut native);
        let arch = match native.Anonymous.Anonymous.wProcessorArchitecture {
            PROCESSOR_ARCHITECTURE_AMD64 => "x64",
            PROCESSOR_ARCHITECTURE_ARM64 => "ARM64",
            PROCESSOR_ARCHITECTURE_INTEL => "x86",
            _ => "请用 msinfo32 核对架构",
        };
        let ver = match build {
            Some(n) if got_rev => format!("{n}.{rev}"),
            Some(n) => format!("{n} · 补丁号未提供"),
            None => "内部版本不可读，请运行 winver".into(),
        };
        format!("{name} {version} · {arch} · {ver}")
    }
}

pub fn identify() -> Vec<(String, String)> {
    let mut rows = vec![
        (
            "设备".into(),
            manufacturer_and_model("SystemManufacturer", "SystemProductName"),
        ),
        (
            "主板".into(),
            manufacturer_and_model("BaseBoardManufacturer", "BaseBoardProduct"),
        ),
        (
            "处理器".into(),
            string_at(CPU, "ProcessorNameString")
                .unwrap_or_else(|code| format!("处理器注册信息不可读 ({code})，请查任务管理器")),
        ),
        ("核心与线程".into(), topology()),
    ];
    rows.extend(adapters());
    rows.push(("内存".into(), memory()));
    rows.push(("操作系统".into(), operating_system()));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn core_records_are_variable_length() {
        let mut bytes = vec![0u8; 48];
        bytes[4..8].copy_from_slice(&16u32.to_ne_bytes());
        bytes[20..24].copy_from_slice(&32u32.to_ne_bytes());
        assert_eq!(count_cores(&bytes), Some(2));
        assert_eq!(count_cores(&bytes[..47]), None);
        bytes[4] = 0;
        assert_eq!(count_cores(&bytes), None);
    }
    #[test]
    fn capacity_and_version() {
        assert_eq!(capacity(8u64 << 30), "8 GiB");
        assert_eq!(capacity(512u64 << 20), "512 MiB");
        assert_eq!(os_name("Windows 10 Pro".into(), 26300), "Windows 11 Pro");
        assert_eq!(os_name("Windows 10 Pro".into(), 19045), "Windows 10 Pro");
        assert_eq!(
            os_name("Windows Server 2025".into(), 26100),
            "Windows Server 2025"
        );
    }
}

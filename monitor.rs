use std::{
    collections::VecDeque,
    ffi::c_void,
    io::{self, Write},
    mem::zeroed,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        NetworkManagement::IpHelper::*,
        System::{
            LibraryLoader::*, Performance::*, SystemInformation::*, Threading::GetSystemTimes,
        },
    },
};

pub const LIMIT: usize = 3600;
pub const MIB: f64 = 1048576.;
pub const GIB: f64 = MIB * 1024.;
pub type History = VecDeque<Sample>;
#[derive(Clone)]
pub struct Sample {
    pub time: SYSTEMTIME,
    pub top: Option<std::sync::Arc<crate::processes::Top>>,
    pub tick: Instant,
    pub gap: bool,
    pub offset_minutes: Option<i32>,
    pub period_ms: u32,
    expired: bool,
    warming: bool,
    pub gpu_enabled: bool,
    gpu_pending: bool,
    gpu_requested: bool,
    pub gpu_windows: bool,
    unique_nvml: bool,
    pub gpu_name: Option<std::sync::Arc<str>>,
    pub gpu_key: Option<crate::adapters::Key>,
    pub windows_memory: crate::windows_cpu::GpuMemory,
    network_status: Status,
    disk_status: Status,
    pub cpu: f64,
    pub used: f64,
    pub total: f64,
    pub read: f64,
    pub write: f64,
    pub down: f64,
    pub up: f64,
    pub gpu: f64,
    pub temp: f64,
    pub vram: f64,
    pub native: crate::windows_cpu::Frame,
    pub cpu_mhz: f64,
    pub channels: crate::cpu_channels::Reading,
    pub gpu_mhz: f64,
    pub gpu_mem_mhz: f64,
    pub gpu_watts: f64,
    pub fan_pct: f64,
    pub vram_total: f64,
    pub pages_in: f64,
    pub pages_out: f64,
    pub pagefile_pct: f64,
    pub ram_configured_mt: f64,
    pub advanced: crate::sensors::Sensors,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Loading,
    Disabled,
    Unsupported,
    Denied,
    Stale,
    Disconnected,
    Reset,
    Error,
}
impl Status {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Loading => "loading",
            Self::Disabled => "disabled",
            Self::Unsupported => "unsupported",
            Self::Denied => "permission_denied",
            Self::Stale => "stale",
            Self::Disconnected => "disconnected",
            Self::Reset => "reset",
            Self::Error => "error",
        }
    }
    pub fn reason(self) -> &'static str {
        match self {
            Self::Ok => "有效",
            Self::Loading => "等待下一次采样",
            Self::Disabled => "未开启，按需启用",
            Self::Unsupported => "当前设备或系统不提供",
            Self::Denied => "没有读取权限，请检查来源设置",
            Self::Stale => "读数已过期，等待刷新",
            Self::Disconnected => "来源断开，请检查设备或程序",
            Self::Reset => "计数已重置，等待下一帧",
            Self::Error => "读取失败，请检查计数器",
        }
    }
}

pub struct Reading {
    pub value: Option<f64>,
    pub status: Status,
    pub source: &'static str,
    pub unit: &'static str,
    pub observed: Instant,
    pub valid_ms: u64,
}
impl Reading {
    pub fn at(mut self, now: Instant) -> Self {
        if self.value.is_some()
            && now.saturating_duration_since(self.observed).as_millis() > self.valid_ms as u128
        {
            self.value = None;
            self.status = Status::Stale;
        }
        self
    }
}
fn valid_rate(n: f64) -> f64 {
    if (0.0..=1.0e15).contains(&n) {
        n
    } else {
        f64::NAN
    }
}
fn percentage(n: f64) -> f64 {
    if (0.0..=100.).contains(&n) {
        n
    } else {
        f64::NAN
    }
}
fn observed_time() -> (SYSTEMTIME, Option<i32>) {
    use windows_sys::Win32::System::Time::{SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    unsafe {
        let (mut utc, mut local) = (zeroed(), zeroed());
        GetSystemTime(&mut utc);
        if SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) == 0 {
            GetLocalTime(&mut local);
            return (local, None);
        }
        let ticks = |t: &SYSTEMTIME| {
            let mut ft: FILETIME = zeroed();
            (SystemTimeToFileTime(t, &mut ft) != 0)
                .then_some(((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64)
        };
        let offset = ticks(&local)
            .zip(ticks(&utc))
            .map(|(l, u)| ((l - u) / 600_000_000) as i32);
        (local, offset)
    }
}
impl Sample {
    pub fn warming_up(&self) -> bool {
        self.warming
    }
    pub fn same_gpu_source(&self, other: &Self) -> bool {
        self.gpu_windows == other.gpu_windows
            && self.gpu_key == other.gpu_key
            && self.gpu_name == other.gpu_name
    }
    pub fn gpu_voltage(&self) -> f64 {
        if self.gpu_enabled && !self.gpu_windows && self.unique_nvml && self.gpu.is_finite() {
            self.advanced.gpu_volts
        } else {
            f64::NAN
        }
    }
    pub fn gpu_label(&self) -> &str {
        if !self.gpu_enabled {
            return "GPU";
        }
        self.gpu_name.as_deref().unwrap_or(if self.gpu_windows {
            "Windows GPU 引擎"
        } else {
            "NVIDIA NVML"
        })
    }
    pub fn measured_mhz(&self) -> f64 {
        if self.cpu_mhz.is_finite() {
            self.cpu_mhz
        } else {
            self.advanced.cpu_core_max_mhz
        }
    }
    pub fn measured_core_temp(&self) -> f64 {
        self.channels
            .as_ref()
            .ok()
            .map(|c| c.hottest())
            .filter(|v| v.is_finite())
            .unwrap_or(self.advanced.cpu_core_max_c)
    }
    pub fn cpu_sources(&self) -> String {
        let mhz = if self.cpu_mhz.is_finite() {
            "Afterburner"
        } else if self.advanced.cpu_core_max_mhz.is_finite() {
            "LHM"
        } else {
            "未提供"
        };
        let temp = if self
            .channels
            .as_ref()
            .is_ok_and(|c| c.hottest().is_finite())
        {
            "Afterburner"
        } else if self.advanced.cpu_core_max_c.is_finite() {
            "LHM"
        } else {
            "未提供"
        };
        if !self.measured_mhz().is_finite() && !self.measured_core_temp().is_finite() {
            "此时没有核心温度或实测频率。Windows 报告的频率可能是标称值，系统热区也可能属于主板。"
                .into()
        } else {
            format!("最高核温  ·  {temp}          核心频率  ·  {mhz}")
        }
    }

    pub fn reading(&self, i: usize) -> Reading {
        let (v, source, unit, missing) = match i {
            0 => (percentage(self.cpu), "GetSystemTimes", "%", Status::Error),
            1 => (
                percentage(self.used / self.total * 100.),
                "GlobalMemoryStatusEx",
                "%",
                Status::Error,
            ),
            2 => (
                valid_rate(self.read) + valid_rate(self.write),
                "PDH PhysicalDisk",
                "B/s",
                self.disk_status,
            ),
            3 => (
                valid_rate(self.down) + valid_rate(self.up),
                "GetIfTable2Ex",
                "B/s",
                self.network_status,
            ),
            4 if self.gpu_pending => (f64::NAN, "GPU", "%", Status::Loading),
            4 if self.gpu_enabled && self.gpu_windows => (
                percentage(self.gpu),
                "Windows GPU Engine",
                "%",
                Status::Unsupported,
            ),
            4 if self.gpu_enabled => (percentage(self.gpu), "NVIDIA NVML", "%", Status::Error),
            4 if self.gpu_requested => (f64::NAN, "Windows GPU Engine", "%", Status::Unsupported),
            4 => (f64::NAN, "GPU", "%", Status::Disabled),
            _ => (f64::NAN, "unknown", "", Status::Unsupported),
        };
        let expired = self.expired && i < 5 && !(i == 4 && !self.gpu_enabled);
        let pending = self.warming && matches!(i, 0 | 2 | 3);
        let value = (!pending && !expired && v.is_finite()).then_some(v);
        let status = if value.is_some() {
            Status::Ok
        } else if expired {
            Status::Stale
        } else if pending {
            Status::Loading
        } else {
            missing
        };
        Reading {
            value,
            status,
            source,
            unit,
            observed: self.tick,
            valid_ms: u64::from(self.period_ms) * 3 + 1000,
        }
    }
    pub fn value(&self, i: usize) -> f64 {
        self.reading(i).value.unwrap_or(f64::NAN)
    }
    pub fn channel_status(&self) -> Status {
        match &self.channels {
            Ok(_) => Status::Ok,
            Err("Afterburner 未授予读取权限") => Status::Denied,
            Err("Afterburner 读数已过期") => Status::Stale,
            Err("未连接 MSI Afterburner" | "CPU 通道已断开") => Status::Disconnected,
            Err("Afterburner 未启用逐核监控") => Status::Unsupported,
            Err("正在读取 CPU 通道…" | "Afterburner 正在更新") => Status::Loading,
            Err("CPU 通道未开启") => Status::Disabled,
            Err(_) => Status::Error,
        }
    }
    pub fn mode_label(&self, paused: bool, reviewing: bool) -> &'static str {
        if reviewing {
            "历史回看"
        } else if paused {
            "已暂停"
        } else if self.warming {
            "正在采样"
        } else {
            "实时采样"
        }
    }
}
pub fn push(h: &mut History, x: Sample) {
    if h.len() == LIMIT {
        h.pop_front();
    }
    h.push_back(x);
}
pub fn csv(h: &History, mut out: impl Write) -> io::Result<()> {
    out.write_all(b"\xEF\xBB\xBFlocal_time,cpu_percent,memory_percent,used_bytes,total_bytes,disk_read_Bps,disk_write_Bps,net_recv_Bps,net_send_Bps,gpu_percent,gpu_temp_C,vram_used_bytes,cpu_max_channel_mhz,gpu_core_mhz,gpu_memory_mhz,gpu_power_W,pagefile_percent,ram_configured_MT_s,cpu_temp_C,cpu_core_V,gpu_core_V,ram_read_Bps,ram_write_Bps,gpu_fan_target_percent,vram_total_bytes,pages_in_per_sec,pages_out_per_sec,mahm_unix_s,cpu_max_channel_C,cpu_power_W")?;
    let count = h
        .iter()
        .filter_map(|s| s.channels.as_ref().ok()?.rows.last().map(|r| r.id))
        .max()
        .unwrap_or(0);
    for n in 1..=count {
        write!(out, ",cpu{n}_mhz,cpu{n}_C")?;
    }
    out.write_all(b",schema_version,utc_offset_min,sample_interval_ms,gap,cpu_status,memory_status,disk_status,network_status,gpu_status,mahm_status,win_zone_max_C")?;
    let ids: std::collections::BTreeSet<_> = h
        .iter()
        .flat_map(|s| s.native.rows.iter().map(|r| r.id))
        .collect();
    for (group, index) in &ids {
        write!(
            out,
            ",win_cpu_{group}_{index}_load_pct,win_cpu_{group}_{index}_performance_pct"
        )?;
    }
    out.write_all(b",gpu_source")?;
    for (g, n) in &ids {
        write!(out, ",win_cpu_{g}_{n}_reported_mhz")?;
    }
    out.write_all(b",lhm_cpu_core_max_C,lhm_cpu_core_max_mhz,win_gpu_dedicated_bytes,win_gpu_shared_bytes\r\n")?;
    for s in h {
        let t = s.time;
        write!(
            out,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
        )?;
        for (i, v) in [
            s.value(0),
            s.value(1),
            s.used,
            s.total,
            s.read,
            s.write,
            s.down,
            s.up,
            s.value(4),
            s.temp,
            s.vram,
            s.cpu_mhz,
            s.gpu_mhz,
            s.gpu_mem_mhz,
            s.gpu_watts,
            s.pagefile_pct,
            s.ram_configured_mt,
            s.advanced.cpu_temp,
            s.advanced.cpu_volts,
            s.gpu_voltage(),
            s.advanced.ram_read_bps,
            s.advanced.ram_write_bps,
            s.fan_pct,
            s.vram_total,
            s.pages_in,
            s.pages_out,
            s.channels.as_ref().map_or(f64::NAN, |r| r.stamp as f64),
            s.channels.as_ref().map_or(f64::NAN, |r| r.hottest()),
            s.channels
                .as_ref()
                .ok()
                .and_then(|r| r.power)
                .map_or(f64::NAN, f64::from),
        ]
        .iter()
        .enumerate()
        {
            out.write_all(b",")?;
            if v.is_finite() {
                if i < 2 || matches!(i, 11 | 14 | 15 | 17..=19 | 27..=28) {
                    write!(out, "{v:.2}")?
                } else {
                    write!(out, "{v:.0}")?
                }
            }
        }
        let mut channels = s
            .channels
            .as_ref()
            .ok()
            .map(|p| p.rows.as_slice())
            .unwrap_or_default()
            .iter()
            .peekable();
        for n in 1..=count {
            let row = channels.next_if(|r| r.id == n);
            for v in [row.and_then(|r| r.clock), row.and_then(|r| r.temperature)] {
                out.write_all(b",")?;
                if let Some(value) = v {
                    write!(out, "{value}")?;
                }
            }
        }
        write!(out, ",2,")?;
        if let Some(offset) = s.offset_minutes {
            write!(out, "{offset}")?;
        }
        write!(out, ",{},{}", s.period_ms, u8::from(s.gap))?;
        for i in 0..5 {
            write!(out, ",{}", s.reading(i).status.code())?;
        }
        write!(out, ",{},", s.channel_status().code())?;
        if let Some(t) = s.native.hottest_zone {
            write!(out, "{t:.2}")?;
        }
        let mut native = s.native.rows.iter().peekable();
        for key in &ids {
            let row = native.next_if(|r| r.id == *key);
            for v in [row.and_then(|r| r.load), row.and_then(|r| r.performance)] {
                out.write_all(b",")?;
                if let Some(v) = v {
                    write!(out, "{v:.3}")?;
                }
            }
        }
        write!(
            out,
            ",{}",
            if !s.gpu_enabled && s.gpu_requested {
                "unavailable"
            } else if !s.gpu_enabled {
                "off"
            } else if s.gpu_windows {
                "wddm"
            } else {
                "nvml"
            }
        )?;
        let mut rows = s.native.rows.iter().peekable();
        for key in &ids {
            out.write_all(b",")?;
            if let Some(v) = rows.next_if(|r| r.id == *key).and_then(|r| r.reported_mhz) {
                write!(out, "{v:.0}")?;
            }
        }
        for v in [s.advanced.cpu_core_max_c, s.advanced.cpu_core_max_mhz] {
            out.write_all(b",")?;
            if v.is_finite() {
                write!(out, "{v:.2}")?;
            }
        }
        for value in [s.windows_memory.dedicated, s.windows_memory.shared] {
            out.write_all(b",")?;
            if let Some(v) = value.filter(|_| s.gpu_windows) {
                write!(out, "{v:.0}")?;
            }
        }
        out.write_all(b"\r\n")?;
    }
    out.flush()
}
type Cpu = (u64, u64);
fn cpu_times() -> Option<Cpu> {
    unsafe {
        let (mut i, mut k, mut u) = (zeroed(), zeroed(), zeroed());
        if GetSystemTimes(&mut i, &mut k, &mut u) == 0 {
            return None;
        }
        let ticks = |v: FILETIME| (v.dwHighDateTime as u64) << 32 | v.dwLowDateTime as u64;
        Some((ticks(i), ticks(k) + ticks(u)))
    }
}
fn busy((a, b): Cpu, (c, d): Cpu) -> Option<f64> {
    let total = d.checked_sub(b)?;
    let active = total.checked_sub(c.checked_sub(a)?)?;
    (total > 0).then(|| 100. * active as f64 / total as f64)
}
type Link = (u64, u64, u64);
fn links() -> Option<Vec<Link>> {
    unsafe {
        let mut p = null_mut();
        if GetIfTable2Ex(MibIfTableNormal, &mut p) != 0 || p.is_null() {
            return None;
        }
        let rows = std::slice::from_raw_parts((*p).Table.as_ptr(), (*p).NumEntries as usize);
        let result = rows
            .iter()
            .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.OperStatus == 1)
            .map(|r| (r.InterfaceLuid.Value, r.InOctets, r.OutOctets))
            .collect();
        FreeMibTable(p.cast());
        Some(result)
    }
}
fn traffic(old: &[Link], new: &[Link], dt: f64) -> (f64, f64) {
    let missing = (f64::NAN, f64::NAN);
    if !dt.is_finite() || dt <= 0. || old.len() != new.len() || new.is_empty() {
        return missing;
    }
    let (mut rx, mut tx) = (0., 0.);
    for &(id, a, b) in new {
        let Some(&(_, x, y)) = old.iter().find(|v| v.0 == id) else {
            return missing;
        };
        let (Some(r), Some(t)) = (a.checked_sub(x), b.checked_sub(y)) else {
            return missing;
        };
        rx += r as f64;
        tx += t as f64;
    }
    (valid_rate(rx / dt), valid_rate(tx / dt))
}
// pdh.h: keep percentages above 100% when the processor boosts.
pub(crate) const PDH_FMT_NOCAP100: u32 = 0x0000_8000;
#[derive(Default)]
struct Counters {
    query: isize,
    read: isize,
    write: isize,
    pagefile: isize,
    pages_in: isize,
    pages_out: isize,
}
impl Counters {
    fn new() -> Self {
        unsafe {
            let mut d = Self::default();
            if PdhOpenQueryW(null(), 0, &mut d.query) == 0 {
                PdhAddEnglishCounterW(
                    d.query,
                    w!("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec"),
                    0,
                    &mut d.read,
                );
                PdhAddEnglishCounterW(
                    d.query,
                    w!("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"),
                    0,
                    &mut d.write,
                );

                for (path, counter) in [
                    (w!("\\Memory\\Pages Input/sec"), &mut d.pages_in),
                    (w!("\\Memory\\Pages Output/sec"), &mut d.pages_out),
                    (w!("\\Paging File(_Total)\\% Usage"), &mut d.pagefile),
                ] {
                    PdhAddEnglishCounterW(d.query, path, 0, counter);
                }
                PdhCollectQueryData(d.query);
            }
            d
        }
    }
    fn get(&self) -> (f64, f64, f64, f64, f64) {
        unsafe {
            if self.query == 0 || PdhCollectQueryData(self.query) != 0 {
                return (f64::NAN, f64::NAN, f64::NAN, f64::NAN, f64::NAN);
            }
            let value = |c| {
                let mut v: PDH_FMT_COUNTERVALUE = zeroed();
                if c != 0
                    && PdhGetFormattedCounterValue(
                        c,
                        PDH_FMT_DOUBLE | PDH_FMT_NOCAP100,
                        null_mut(),
                        &mut v,
                    ) == 0
                    && v.CStatus <= 1
                {
                    v.Anonymous.doubleValue
                } else {
                    f64::NAN
                }
            };
            (
                value(self.read),
                value(self.write),
                value(self.pagefile),
                value(self.pages_in),
                value(self.pages_out),
            )
        }
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

// NVML is optional. Resolve only the stable v1 structure layouts from System32.
type Device = *mut c_void;
type Shutdown = unsafe extern "C" fn() -> i32;
type Clock = unsafe extern "C" fn(Device, u32, *mut u32) -> i32;
type DeviceValue = unsafe extern "C" fn(Device, *mut u32) -> i32;
struct Gpu {
    module: HMODULE,
    name: Option<std::sync::Arc<str>>,
    count: Option<u32>,
    device: Device,
    shutdown: Shutdown,
    util: unsafe extern "C" fn(Device, *mut [u32; 2]) -> i32,
    temp: unsafe extern "C" fn(Device, u32, *mut u32) -> i32,
    memory: unsafe extern "C" fn(Device, *mut [u64; 3]) -> i32,
    clock: Option<Clock>,
    power: Option<DeviceValue>,
    fan: Option<DeviceValue>,
}
impl Gpu {
    fn open() -> Option<Self> {
        unsafe {
            let m = LoadLibraryExW(w!("nvml.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if m.is_null() {
                return None;
            }
            macro_rules! proc {
                ($name:literal,$ty:ty) => {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(
                        GetProcAddress(m, concat!($name, "\0").as_ptr())?,
                    )
                };
            }
            let result = (|| {
                let init = proc!("nvmlInit_v2", Shutdown);
                let handle = proc!(
                    "nvmlDeviceGetHandleByIndex_v2",
                    unsafe extern "C" fn(u32, *mut Device) -> i32
                );
                let clock = GetProcAddress(m, c"nvmlDeviceGetClockInfo".as_ptr().cast())
                    .map(|f| std::mem::transmute::<_, Clock>(f));
                let power = GetProcAddress(m, c"nvmlDeviceGetPowerUsage".as_ptr().cast())
                    .map(|f| std::mem::transmute::<_, DeviceValue>(f));
                let mut gpu = std::mem::ManuallyDrop::new(Self {
                    module: m,
                    name: None,
                    count: None,
                    clock,
                    power,
                    fan: GetProcAddress(m, c"nvmlDeviceGetFanSpeed".as_ptr().cast())
                        .map(|f| std::mem::transmute::<_, DeviceValue>(f)),
                    device: null_mut(),
                    shutdown: proc!("nvmlShutdown", Shutdown),
                    util: proc!(
                        "nvmlDeviceGetUtilizationRates",
                        unsafe extern "C" fn(Device, *mut [u32; 2]) -> i32
                    ),
                    temp: proc!(
                        "nvmlDeviceGetTemperature",
                        unsafe extern "C" fn(Device, u32, *mut u32) -> i32
                    ),
                    memory: proc!(
                        "nvmlDeviceGetMemoryInfo",
                        unsafe extern "C" fn(Device, *mut [u64; 3]) -> i32
                    ),
                });
                if init() != 0 {
                    return None;
                }
                if handle(0, &mut gpu.device) != 0 {
                    (gpu.shutdown)();
                    return None;
                }
                if let Some(f) = GetProcAddress(m, c"nvmlDeviceGetCount_v2".as_ptr().cast()) {
                    let count: unsafe extern "C" fn(*mut u32) -> i32 = std::mem::transmute(f);
                    let mut n = 0;
                    if count(&mut n) == 0 {
                        gpu.count = Some(n);
                    }
                }
                if let Some(f) = GetProcAddress(m, c"nvmlDeviceGetName".as_ptr().cast()) {
                    let get: unsafe extern "C" fn(Device, *mut u8, u32) -> i32 =
                        std::mem::transmute(f);
                    let mut buf = [0u8; 128];
                    if get(gpu.device, buf.as_mut_ptr(), buf.len() as u32) == 0 {
                        let name = String::from_utf8_lossy(
                            buf.split(|b| *b == 0).next().unwrap_or_default(),
                        );
                        if !name.trim().is_empty() {
                            gpu.name = Some(name.trim().into());
                        }
                    }
                }
                Some(std::mem::ManuallyDrop::into_inner(gpu))
            })();
            if result.is_none() {
                FreeLibrary(m);
            }
            result
        }
    }
    fn read(&self) -> [f64; 8] {
        unsafe {
            let (mut u, mut t, mut m) = ([0; 2], 0, [0; 3]);
            let a = if (self.util)(self.device, &mut u) == 0 {
                u[0] as f64
            } else {
                f64::NAN
            };
            let b = if (self.temp)(self.device, 0, &mut t) == 0 {
                t as f64
            } else {
                f64::NAN
            };
            let c = if (self.memory)(self.device, &mut m) == 0 {
                m[2] as f64
            } else {
                f64::NAN
            };
            let clock = |kind| {
                let mut mhz = 0;
                self.clock
                    .filter(|get| get(self.device, kind, &mut mhz) == 0 && mhz > 0)
                    .map_or(f64::NAN, |_| f64::from(mhz))
            };
            let mut mw = 0;
            let watts = self
                .power
                .filter(|get| get(self.device, &mut mw) == 0)
                .map_or(f64::NAN, |_| f64::from(mw) / 1000.);
            let mut speed = 0;
            let fan = self
                .fan
                .filter(|get| get(self.device, &mut speed) == 0)
                .map_or(f64::NAN, |_| f64::from(speed));
            let capacity = if c.is_finite() && m[0] > 0 {
                m[0] as f64
            } else {
                f64::NAN
            };
            [a, b, c, clock(0), clock(2), watts, fan, capacity]
        }
    }
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            FreeLibrary(self.module);
        }
    }
}
// An opened GPU query can be empty while the driver initializes. Always read the
// next interval before deciding to replace it, even with 60 s sampling.
#[derive(Default)]
struct EngineHealth {
    missing_since: Option<Instant>,
    fallback: bool,
}
impl EngineHealth {
    fn observe(&mut self, load: f64, now: Instant) -> bool {
        if load.is_finite() {
            *self = Self::default();
            return false;
        }
        let Some(since) = self.missing_since else {
            self.missing_since = Some(now);
            return false;
        };
        self.fallback = true;
        if now.saturating_duration_since(since).as_secs() >= 30 {
            self.missing_since = Some(now);
            return true;
        }
        false
    }
    fn allow_vendor(&self, matched: bool, count: Option<u32>, named: bool) -> bool {
        matched || (self.fallback && count == Some(1) && named)
    }
}
pub struct Monitor {
    channels: Option<crate::cpu_channels::Source>,
    primed: bool,
    cpu: Option<Cpu>,
    last: Instant,
    net: Option<Vec<Link>>,
    counters: Counters,
    native: Option<crate::windows_cpu::Source>,
    pub background: Option<crate::workers::Sampler>,
    gpu_requested: bool,
    gpu_since: Option<Instant>,
    gpu: Option<Gpu>,
    retry_gpu: Option<Instant>,
    adapters: crate::adapters::Inventory,
    use_windows: bool,
    engines: EngineHealth,
    retry_vendor: Option<Instant>,
    win_gpu: Option<crate::windows_cpu::GpuCounters>,
}
impl Monitor {
    // The UI needs a timestamp and physical memory before the first worker
    // result. Leave PDH and adapter enumeration entirely to the sampler.
    pub fn placeholder() -> (Self, Sample) {
        let mut monitor = Self::deferred();
        let first = monitor.snapshot(crate::sampling::DEFAULT);
        (monitor, first)
    }
    pub fn new() -> Self {
        let mut monitor = Self::deferred();
        monitor.open_counters();
        monitor
    }
    fn open_counters(&mut self) {
        self.counters = Counters::new();
        self.native = Some(crate::windows_cpu::Source::new());
    }
    fn deferred() -> Self {
        Self {
            counters: Counters::default(),
            channels: None,
            primed: false,
            cpu: None,
            net: None,
            last: Instant::now(),
            native: None,
            background: None,
            gpu_requested: false,
            gpu_since: None,
            gpu: None,
            retry_gpu: None,
            adapters: Default::default(),
            use_windows: false,
            engines: EngineHealth::default(),
            retry_vendor: None,
            win_gpu: None,
        }
    }
    // UI and preferences reflect user intent, even when all drivers are missing.
    pub fn enabled(&self) -> bool {
        self.gpu_requested
    }
    fn gpu_available(&self) -> bool {
        self.gpu.is_some() || self.win_gpu.is_some()
    }
    #[cfg(test)]
    pub fn simulate_missing_gpu(&mut self) {
        self.set_gpu(false);
        self.gpu_requested = true;
        self.retry_gpu = Some(Instant::now());
    }
    pub fn toggle_gpu(&mut self) -> bool {
        self.set_gpu(!self.enabled())
    }
    #[cfg(test)]
    pub fn windows_only_gpu(&mut self) {
        assert!(self.gpu.is_none());
        self.gpu_requested = true;
        self.adapters = crate::adapters::Inventory::read();
        self.use_windows = true;
        self.win_gpu = Some(crate::windows_cpu::GpuCounters::open().expect("WDDM counters"));
    }
    pub fn set_gpu(&mut self, requested: bool) -> bool {
        if self.gpu_requested != requested {
            self.gpu_since = requested.then(Instant::now);
        }
        self.gpu_requested = requested;
        self.retry_gpu = None;
        if let Some(worker) = &mut self.background {
            worker.devices_changed();
            return true;
        }
        self.gpu = None;
        self.win_gpu = None;
        self.engines = EngineHealth::default();
        self.retry_vendor = None;
        self.adapters = Default::default();
        if !requested {
            return true;
        }
        self.adapters = crate::adapters::Inventory::read();
        if self.adapters.has_nvidia() {
            self.gpu = Gpu::open();
        }
        if self.gpu.is_none() && self.adapters.known_nvidia() {
            self.retry_vendor = Some(Instant::now());
        }
        self.use_windows =
            self.adapters.needs_windows() || self.gpu.as_ref().is_none_or(|g| g.count != Some(1));
        if self.use_windows {
            self.win_gpu = crate::windows_cpu::GpuCounters::open();
        }
        if !self.gpu_available() || (self.use_windows && self.win_gpu.is_none()) {
            self.retry_gpu = Some(Instant::now());
        }
        self.gpu_available()
    }
    fn gpu_values(&mut self) -> ([f64; 8], Option<crate::windows_cpu::GpuMemory>) {
        if !self.gpu_requested {
            return ([f64::NAN; 8], None);
        }
        // Rebuild broken device handles too, even when a fallback query still works.
        if self
            .retry_gpu
            .is_some_and(|since| since.elapsed().as_secs() >= 30)
        {
            self.set_gpu(true);
        }
        // NVML may load late after wake. Keep a healthy PDH baseline while retrying it.
        if self
            .retry_vendor
            .is_some_and(|t| t.elapsed().as_secs() >= 30)
        {
            self.gpu = None;
            self.gpu = Gpu::open();
            self.retry_vendor = self.gpu.is_none().then(Instant::now);
            self.use_windows = self.adapters.needs_windows()
                || self.gpu.as_ref().is_none_or(|g| g.count != Some(1));
        }
        if !self.use_windows {
            if let Some(g) = &self.gpu {
                let native = g.read();
                if (0.0..=100.).contains(&native[0]) {
                    self.win_gpu = None;
                    self.engines = EngineHealth::default();
                    self.retry_gpu = None;
                    return (native, None);
                }
                self.gpu = None;
                self.use_windows = true;
                if self.win_gpu.is_none() {
                    self.win_gpu = crate::windows_cpu::GpuCounters::open();
                }
                self.retry_vendor = Some(Instant::now());
                if self.win_gpu.is_none() {
                    self.retry_gpu = Some(Instant::now());
                }
            }
        }
        let mut windows = None;
        let mut key = None;
        if let Some(w) = self.win_gpu.as_mut() {
            let (load, memory) = w.sample();
            key = w.selected;
            windows = Some((load, memory));
            if self.engines.observe(load, Instant::now()) {
                // Open a replacement before dropping the old handle. Do not
                // discard healthy driver sensors or reinitialize the whole GPU.
                if let Some(replacement) = crate::windows_cpu::GpuCounters::open() {
                    self.win_gpu = Some(replacement);
                    self.adapters = crate::adapters::Inventory::read();
                }
            }
        }
        // Never label an iGPU sample with device 0's temperature or memory.
        // If the identity is ambiguous, keep the complete Windows reading.
        if let Some(g) = &self.gpu {
            let unique = g.count == Some(1)
                && g.name
                    .as_deref()
                    .is_some_and(|n| self.adapters.matches_nvidia(key, n));
            if windows.is_none()
                || self.engines.allow_vendor(
                    unique,
                    g.count,
                    g.name.as_deref().is_some_and(|n| !n.is_empty()),
                )
            {
                let native = g.read();
                if (0.0..=100.).contains(&native[0]) {
                    self.retry_vendor = None;
                    return (native, None);
                }
                self.retry_vendor.get_or_insert_with(Instant::now);
            }
        }
        let mut out = [f64::NAN; 8];
        let mem = windows.map(|(load, mem)| {
            out[0] = load;
            mem
        });
        (out, mem)
    }
    // Mask stale data on a display copy only. CSV and chart history keep the original observations.
    pub fn display(&self, sample: &Sample, paused: bool) -> Sample {
        let mut s = sample.clone();
        s.gpu_pending = self.enabled()
            && (!s.gpu_requested || self.gpu_since.is_some_and(|since| sample.tick < since));
        s.expired = !paused && s.tick.elapsed().as_millis() > u128::from(s.period_ms) * 3 + 1000;
        if !self.enabled() || s.expired || s.gpu_pending {
            s.gpu_enabled &= self.enabled() && !s.gpu_pending;
            s.gpu_requested = self.gpu_requested;
            s.gpu = f64::NAN;
            s.temp = f64::NAN;
            s.gpu_mhz = f64::NAN;
            s.gpu_mem_mhz = f64::NAN;
            s.gpu_watts = f64::NAN;
            s.vram = f64::NAN;
            s.windows_memory = Default::default();
            s.gpu_name = None;
            s.gpu_key = None;
            s.fan_pct = f64::NAN;
            s.vram_total = f64::NAN;
        }
        if paused {
            return s;
        }
        if s.expired {
            s.read = f64::NAN;
            s.write = f64::NAN;
            s.down = f64::NAN;
            s.up = f64::NAN;
            s.used = f64::NAN;
            s.total = f64::NAN;
            s.pages_in = f64::NAN;
            s.pages_out = f64::NAN;
            s.pagefile_pct = f64::NAN;
            s.native = Default::default();
        }
        if let Some(source) = &self.channels {
            if let Err(reason) = source.latest() {
                s.channels = Err(reason);
            } else if s.tick.elapsed() > std::time::Duration::from_secs(5) {
                s.channels = Err("Afterburner 读数已过期");
            } else if let Ok(frame) = &s.channels {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                if now.abs_diff(u64::from(frame.stamp)) > 5 || u64::from(frame.stamp) > now + 2 {
                    s.channels = Err("Afterburner 读数已过期");
                }
            }
        } else {
            s.channels = Err("CPU 通道未开启");
        }
        if s.channels.is_err() {
            s.cpu_mhz = f64::NAN;
        }
        s
    }
    pub fn set_channels(&mut self, enabled: bool) {
        if enabled != self.channels.is_some() {
            self.channels = enabled.then(crate::cpu_channels::Source::new);
        }
    }
    pub fn channels_enabled(&self) -> bool {
        self.channels.is_some()
    }
    pub fn devices_changed(&mut self) {
        if let Some(worker) = &mut self.background {
            worker.devices_changed();
        } else if self.gpu_requested {
            self.set_gpu(true);
        }
    }
    pub fn reset(&mut self) {
        if let Some(worker) = &mut self.background {
            worker.reset();
            return;
        }
        self.primed = false;
        self.cpu = None;
        self.net = None;
        self.counters.get();
        self.last = Instant::now();
    }
    pub fn request(&mut self, hwnd: HWND, period: u32) {
        if let Some(w) = &mut self.background {
            w.request(hwnd, period, self.gpu_requested);
        }
    }
    pub fn receive(&mut self) -> Option<Sample> {
        let mut frame = self.background.as_mut()?.take()?;
        if let Some(source) = &self.channels {
            frame.channels = source.latest();
            frame.cpu_mhz = frame.channels.as_ref().map_or(f64::NAN, |r| r.max_clock());
        }
        Some(frame)
    }
    #[cfg(test)]
    pub fn sample(&mut self) -> Sample {
        self.sample_at(crate::sampling::DEFAULT)
    }
    pub fn sample_at(&mut self, period_ms: u32) -> Sample {
        // The window falls back to local sampling if the worker cannot start.
        if self.native.is_none() {
            self.open_counters();
        }
        self.snapshot(period_ms)
    }
    fn snapshot(&mut self, period_ms: u32) -> Sample {
        let tick = Instant::now();
        let elapsed = tick.saturating_duration_since(self.last);
        let dt = elapsed.as_secs_f64();
        let gap = elapsed.as_millis() > u128::from(period_ms) * 3 + 1000;
        let warming = !self.primed || gap;
        self.primed = self.native.is_some();
        self.last = tick;
        let now = self.native.as_ref().and_then(|_| cpu_times());
        let cpu = self
            .cpu
            .zip(now)
            .filter(|_| !warming)
            .and_then(|(a, b)| busy(a, b))
            .unwrap_or(f64::NAN);
        self.cpu = now;
        let next = self.native.as_ref().and_then(|_| links());
        let (down, up) = self
            .net
            .as_ref()
            .zip(next.as_ref())
            .filter(|_| !warming)
            .map(|(a, b)| traffic(a, b, dt))
            .unwrap_or((f64::NAN, f64::NAN));
        let network_status = match (&self.net, &next) {
            (_, None) => Status::Error,
            (_, Some(v)) if v.is_empty() => Status::Disconnected,
            (None, Some(_)) => Status::Loading,
            _ => Status::Reset,
        };
        self.net = next;
        let (read, write, pagefile_pct, pages_in, pages_out) = self.counters.get();
        let disk_status = if self.counters.read == 0 || self.counters.write == 0 {
            Status::Unsupported
        } else {
            Status::Error
        };
        let rate = |v| if warming { f64::NAN } else { valid_rate(v) };
        let (read, write, pages_in, pages_out) =
            (rate(read), rate(write), rate(pages_in), rate(pages_out));
        let pagefile_pct = percentage(pagefile_pct);
        let channels = self
            .channels
            .as_ref()
            .map_or(Err("CPU 通道未开启"), |c| c.latest());
        let cpu_mhz = channels.as_ref().map_or(f64::NAN, |r| r.max_clock());
        let (
            [gpu, temp, vram, gpu_mhz, gpu_mem_mhz, gpu_watts, fan_pct, vram_total],
            windows_memory,
        ) = self.gpu_values();
        unsafe {
            let mut mem: MEMORYSTATUSEX = zeroed();
            mem.dwLength = std::mem::size_of_val(&mem) as u32;
            let (used, total) = if GlobalMemoryStatusEx(&mut mem) != 0
                && mem.ullTotalPhys > 0
                && mem.ullAvailPhys <= mem.ullTotalPhys
            {
                (
                    (mem.ullTotalPhys - mem.ullAvailPhys) as f64,
                    mem.ullTotalPhys as f64,
                )
            } else {
                (f64::NAN, f64::NAN)
            };
            let (time, offset_minutes) = observed_time();
            Sample {
                top: None,
                tick,
                gap,
                offset_minutes,
                period_ms,
                expired: false,
                warming,
                gpu_enabled: self.gpu_available(),
                gpu_pending: false,
                gpu_requested: self.gpu_requested,
                gpu_windows: windows_memory.is_some(),
                unique_nvml: self.gpu.as_ref().is_some_and(|g| g.count == Some(1)),
                gpu_key: self.win_gpu.as_ref().and_then(|w| w.selected),
                gpu_name: if windows_memory.is_some() {
                    self.adapters
                        .name(self.win_gpu.as_ref().and_then(|w| w.selected))
                } else {
                    self.gpu.as_ref().and_then(|g| g.name.clone())
                },
                windows_memory: windows_memory.unwrap_or_default(),
                network_status,
                disk_status,
                time,
                cpu,
                used,
                total,
                read,
                write,
                down,
                up,
                gpu: percentage(gpu),
                temp,
                vram,
                native: self
                    .native
                    .as_mut()
                    .map(|source| source.sample(warming))
                    .unwrap_or_default(),
                cpu_mhz,
                channels,
                gpu_mhz,
                gpu_mem_mhz,
                gpu_watts,
                fan_pct: percentage(fan_pct),
                vram_total,
                pages_in,
                pages_out,
                pagefile_pct,
                ram_configured_mt: f64::NAN,
                advanced: Default::default(),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_snapshot_does_not_prime_or_open_local_samplers() {
        let (mut monitor, first) = Monitor::placeholder();
        assert!(monitor.native.is_none() && monitor.counters.query == 0);
        assert!(monitor.gpu.is_none() && monitor.win_gpu.is_none());
        assert!(monitor.net.is_none() && monitor.cpu.is_none() && !monitor.primed);
        assert!(first.native.rows.is_empty() && first.value(1).is_finite());
        for metric in [0, 2, 3] {
            assert_eq!(first.reading(metric).status, Status::Loading);
        }
        monitor.reset();
        assert!(monitor.native.is_none() && monitor.net.is_none());
        let baseline = monitor.sample_at(60_000);
        assert!(monitor.native.is_some() && baseline.warming_up());
        assert!(!monitor.sample_at(60_000).warming_up());
        monitor.reset();
        assert!(monitor.sample().warming_up());
    }
    #[test]
    fn engine_recovery_keeps_the_next_difference_and_never_overrides_idle() {
        let t = Instant::now();
        let at = |sec| t + std::time::Duration::from_secs(sec);
        let mut health = EngineHealth::default();
        assert!(!health.observe(f64::NAN, at(0)));
        assert!(!health.allow_vendor(false, Some(1), true));
        assert!(!health.observe(42., at(60)));
        assert!(!health.allow_vendor(false, Some(1), true));
        assert!(!health.observe(f64::NAN, at(120)));
        assert!(health.observe(f64::NAN, at(180)));
        assert!(health.allow_vendor(false, Some(1), true));
        assert!(!health.allow_vendor(false, Some(2), true));
        assert!(!health.allow_vendor(false, Some(1), false));
        assert!(!health.observe(f64::NAN, at(181)));
        assert!(health.observe(f64::NAN, at(210)));
        assert!(!health.observe(0., at(270)));
        assert!(!health.allow_vendor(false, Some(1), true));
        assert!(health.allow_vendor(true, Some(1), true));
        assert!(health.missing_since.is_none());
    }
    #[test]
    fn lost_baseline_is_not_silence() {
        let old = [(1, 100, 60)];
        for new in [
            vec![],
            vec![(2, 100, 60)],
            vec![(1, 0, 4)],
            vec![(1, 101, 61), (2, 0, 0)],
        ] {
            let (rx, tx) = traffic(&old, &new, 1.);
            assert!(
                rx.is_nan() && tx.is_nan(),
                "invalid link set {new:?} => {rx}/{tx}"
            );
        }
        assert_eq!(traffic(&old, &old, 1.), (0., 0.));
        for dt in [0., -1., f64::INFINITY, f64::NAN] {
            assert!(traffic(&old, &[(1, 110, 70)], dt).0.is_nan());
        }
    }
    #[test]
    fn first_frame_and_csv_agree() {
        let s = Monitor::new().sample();
        assert!([
            s.cpu,
            s.read,
            s.write,
            s.down,
            s.up,
            s.pages_in,
            s.pages_out
        ]
        .iter()
        .all(|v| v.is_nan()));
        assert!(s.value(99).is_nan());
        let mut out = vec![];
        csv(&History::from([s]), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let mut lines = text.lines();
        let columns: Vec<_> = lines.next().unwrap().split(',').collect();
        let row: Vec<_> = lines.next().unwrap().split(',').collect();
        assert_eq!(columns.len(), row.len());
        for key in [
            "cpu_percent",
            "disk_read_Bps",
            "net_send_Bps",
            "gpu_percent",
        ] {
            assert_eq!(row[columns.iter().position(|&c| c == key).unwrap()], "");
        }
        assert_eq!(
            row[columns.iter().position(|&c| c == "cpu_status").unwrap()],
            "loading"
        );
        assert_eq!(
            row[columns.iter().position(|&c| c == "gpu_status").unwrap()],
            "disabled"
        );
        assert!(
            row[columns.iter().position(|&c| c == "utc_offset_min").unwrap()]
                .parse::<i32>()
                .is_ok()
        );
    }
    #[test]
    fn zero_stays_zero_and_history_does_not_age() {
        let mut s = Monitor::new().sample_at(100);
        s.warming = false;
        s.cpu = 0.;
        s.used = 0.;
        s.total = 4096.;
        s.down = 0.;
        s.up = 0.;
        s.channels = Err("Afterburner 未授予读取权限");
        assert_eq!(s.channel_status(), Status::Denied);
        assert_eq!(
            s.reading(0)
                .at(s.tick + std::time::Duration::from_millis(1300))
                .value,
            Some(0.)
        );
        let stale = s
            .reading(0)
            .at(s.tick + std::time::Duration::from_millis(1301));
        assert_eq!((stale.status, stale.value), (Status::Stale, None));
        assert_eq!(s.value(0), 0.);
        assert_eq!(s.value(1), 0.);
        assert_eq!(s.value(3), 0.);
        let mut out = vec![];
        csv(&History::from([s]), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let mut lines = text.lines();
        let keys: Vec<_> = lines.next().unwrap().split(',').collect();
        let values: Vec<_> = lines.next().unwrap().split(',').collect();
        for key in [
            "cpu_percent",
            "memory_percent",
            "net_recv_Bps",
            "net_send_Bps",
        ] {
            assert_eq!(
                values[keys.iter().position(|&k| k == key).unwrap()].parse::<f64>(),
                Ok(0.)
            );
        }
        assert_eq!(
            values[keys.iter().position(|&k| k == "mahm_status").unwrap()],
            "permission_denied"
        );
    }
    #[test]
    fn resets_and_invalid_values_are_gaps() {
        let mut m = Monitor::new();
        let mut s = m.sample();
        assert_eq!(s.channel_status(), Status::Disabled);
        s.warming = false;
        for bad in [-1., 101., f64::MAX, f64::INFINITY, f64::NAN] {
            s.cpu = bad;
            assert!(s.reading(0).value.is_none());
        }
        for bad in [-1., f64::MAX, f64::INFINITY, f64::NAN] {
            assert!(valid_rate(bad).is_nan());
        }
        s.channels = Err("unrecognized provider response");
        assert_eq!(s.channel_status(), Status::Error);
        m.last = Instant::now() - std::time::Duration::from_secs(8);
        let wake = m.sample_at(100);
        assert!(wake.gap && wake.value(0).is_nan() && wake.value(3).is_nan());
        m.reset();
        let resumed = m.sample_at(100);
        assert_eq!(resumed.reading(2).status, Status::Loading);
        assert_eq!(resumed.mode_label(true, false), "已暂停");
        assert_eq!(resumed.mode_label(true, true), "历史回看");
    }
    #[test]
    fn live_expiry_preserves_paused_and_exported_snapshots() {
        let mut m = Monitor::new();
        let mut sample = m.sample_at(100);
        sample.tick = Instant::now() - std::time::Duration::from_secs(3);
        sample.warming = false;
        sample.cpu = 17.;
        sample.read = 20.;
        sample.native.hottest_zone = Some(62.);
        assert_eq!(m.display(&sample, true).native.hottest_zone, Some(62.));
        assert!(m.display(&sample, false).native.hottest_zone.is_none());
        let live = m.display(&sample, false);
        assert_eq!(live.reading(0).status, Status::Stale);
        assert!(live.value(0).is_nan() && live.read.is_nan());
        assert_eq!(m.display(&sample, true).value(0), 17.);
        assert_eq!(sample.read, 20.);
    }
    #[test]
    fn windows_columns_are_independent_and_follow_instance_ids() {
        use crate::windows_cpu::Row;
        let mut first = Monitor::new().sample();
        let mut next = first.clone();
        first.native.rows = vec![Row {
            id: (1, 0),
            load: Some(0.),
            reported_mhz: Some(2300.),
            performance: Some(157.),
        }]
        .into();
        next.native.rows = vec![Row {
            id: (0, 2),
            load: Some(9.),
            reported_mhz: None,
            performance: None,
        }]
        .into();
        next.native.hottest_zone = Some(75.5);
        next.gpu_enabled = true;
        next.gpu_windows = true;
        next.windows_memory.dedicated = Some(0.);
        next.windows_memory.shared = Some(8192.);
        next.advanced.cpu_core_max_mhz = 4300.;
        assert!(next.measured_core_temp().is_nan());
        assert_eq!(next.measured_mhz(), 4300.);
        assert!(next.cpu_sources().contains("核温  ·  未提供"));
        let mut buf = vec![];
        csv(&History::from([first, next]), &mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        let records: Vec<Vec<&str>> = text.lines().map(|l| l.split(',').collect()).collect();
        let column = |name: &str| records[0].iter().position(|v| *v == name).unwrap();
        assert!(records.iter().all(|r| r.len() == records[0].len()));
        assert_eq!(records[1][column("win_cpu_1_0_load_pct")], "0.000");
        assert_eq!(records[1][column("win_cpu_1_0_performance_pct")], "157.000");
        assert_eq!(records[1][column("win_cpu_0_2_load_pct")], "");
        assert_eq!(records[2][column("win_cpu_1_0_load_pct")], "");
        assert_eq!(records[2][column("win_zone_max_C")], "75.50");
        assert_eq!(records[1][column("win_gpu_dedicated_bytes")], "");
        assert_eq!(records[2][column("win_gpu_dedicated_bytes")], "0");
        assert_eq!(records[2][column("win_gpu_shared_bytes")], "8192");
        assert_eq!(records[2][column("vram_used_bytes")], "");
        assert_eq!(records[2][column("cpu_temp_C")], "");
        assert_eq!(records[2][column("lhm_cpu_core_max_C")], "");
        assert_eq!(records[2][column("lhm_cpu_core_max_mhz")], "4300.00");
        assert_eq!(records[2][column("cpu_max_channel_mhz")], "");
        assert_eq!(records[1][column("cpu_max_channel_mhz")], "");
    }
    #[test]
    fn gpu_voltage_is_never_attached_to_another_card_or_disabled_monitor() {
        let mut s = Monitor::new().sample();
        s.gpu = 41.;
        s.advanced.gpu_volts = 0.95;
        s.gpu_enabled = true;
        s.unique_nvml = true;
        assert_eq!(s.gpu_voltage(), 0.95);
        let mut rows = History::new();
        for (enabled, windows, unique) in [
            (false, false, true),
            (true, true, true),
            (true, false, false),
        ] {
            s.gpu_enabled = enabled;
            s.gpu_windows = windows;
            s.unique_nvml = unique;
            assert!(s.gpu_voltage().is_nan());
            rows.push_back(s.clone());
        }
        let mut buf = vec![];
        csv(&rows, &mut buf).unwrap();
        let text = String::from_utf8(buf).unwrap();
        let col = text
            .lines()
            .next()
            .unwrap()
            .split(',')
            .position(|n| n == "gpu_core_V")
            .unwrap();
        for line in text.lines().skip(1) {
            assert_eq!(line.split(',').nth(col), Some(""));
        }
    }
    #[test]
    #[ignore = "requires NVIDIA with NVML and Windows performance counters"]
    fn vendor_can_recover_while_windows_still_reports_load() {
        let mut m = Monitor::new();
        m.windows_only_gpu();
        assert!(m.adapters.known_nvidia());
        std::thread::sleep(std::time::Duration::from_millis(400));
        m.retry_vendor = Some(Instant::now());
        let s = m.sample();
        assert!(s.gpu_windows && s.gpu.is_finite() && m.retry_vendor.is_some());
        m.retry_vendor = Some(Instant::now() - std::time::Duration::from_secs(31));
        let s = m.sample();
        assert!(m.gpu.is_some() && m.retry_vendor.is_none());
        assert!(s.value(4).is_finite());
        println!("Recovered {} / {}", s.gpu_label(), s.reading(4).source);
    }
    #[test]
    fn gpu_switch_breaks_only_the_gpu_trace_without_exporting_ids() {
        let mut a = Monitor::new().sample();
        a.gpu_windows = true;
        a.gpu_enabled = true;
        a.gpu = 42.;
        a.gpu_key = crate::adapters::Key::parse("0x0_0x52_phys_0");
        a.gpu_name = Some("Example Integrated Graphics".into());
        let mut b = a.clone();
        assert!(b.same_gpu_source(&a));
        b.gpu_key = crate::adapters::Key::parse("0x0_0x52_phys_1");
        assert!(!b.same_gpu_source(&a));
        b.gpu_key = a.gpu_key;
        b.gpu_windows = false;
        assert!(!b.same_gpu_source(&a));
        let mut csv_data = vec![];
        csv(&History::from([a, b]), &mut csv_data).unwrap();
        let text = String::from_utf8(csv_data).unwrap();
        assert!(!text.contains("phys_") && !text.contains("Example Integrated"));
    }
    #[test]
    fn absent_gpu_and_optional_sources_leave_other_readings_usable() {
        let mut m = Monitor::new();
        m.gpu_requested = true;
        m.retry_gpu = Some(Instant::now());
        let s = m.sample();
        assert_eq!(s.reading(4).status, Status::Unsupported);
        assert!(s.value(4).is_nan() && s.temp.is_nan() && s.vram.is_nan());
        assert!(
            s.value(1).is_finite() && s.measured_mhz().is_nan() && s.measured_core_temp().is_nan()
        );
        assert!(s.cpu_sources().contains("没有核心温度"));
        let mut s = s;
        s.gpu_enabled = true;
        s.gpu_windows = true;
        s.gpu = 0.;
        assert_eq!(s.reading(4).source, "Windows GPU Engine");
        assert_eq!(s.reading(4).value, Some(0.));
        assert!(s.temp.is_nan() && s.vram.is_nan());
    }
    #[test]
    fn cpu_math() {
        assert_eq!(busy((10, 50), (40, 90)), Some(25.));
        assert_eq!(busy((10, 50), (40, 50)), None);
        assert_eq!(busy((10, 50), (1, 2)), None);
    }
    #[test]
    fn interfaces_reset_and_hotplug() {
        // A removed adapter and a reset are discontinuities in the total.
        let rates = traffic(
            &[(1, 100, 60), (2, 1, 1)],
            &[(1, 120, 1), (3, 999, 999)],
            2.,
        );
        assert!(rates.0.is_nan() && rates.1.is_nan());
        assert_eq!(
            traffic(&[(1, 100, 60), (2, 1, 1)], &[(2, 5, 2), (1, 120, 61)], 2.),
            (12., 1.)
        );
    }
    #[test]
    fn ring_and_csv() {
        let mut h = History::new();
        let mut sample = Monitor::new().sample();
        for i in 0..=LIMIT {
            sample.cpu = i as f64;
            push(&mut h, sample.clone());
        }
        assert_eq!(h.len(), LIMIT);
        assert_eq!(h[0].cpu, 1.);
        let mut buf = vec![];
        csv(&h, &mut buf).unwrap();
        let s = String::from_utf8(buf).unwrap();
        assert!(s.starts_with('\u{feff}'));
        assert_eq!(s.lines().count(), LIMIT + 1);
        let columns = s.lines().next().unwrap().split(',').count();
        assert!(columns >= 30);
        assert!(s.lines().skip(1).all(|l| l.split(',').count() == columns
            && l.split(',').skip(9).take(3).all(str::is_empty)
            && !l.contains("NaN")));
    }
}

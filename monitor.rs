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
    pub tick: Instant,
    pub gap: bool,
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
}
impl Sample {
    pub fn value(&self, i: usize) -> f64 {
        match i {
            0 => self.cpu,
            1 => self.used / self.total * 100.,
            2 => self.read + self.write,
            3 => self.down + self.up,
            _ => self.gpu,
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
    out.write_all(b"\xEF\xBB\xBFlocal_time,cpu_percent,memory_percent,used_bytes,total_bytes,disk_read_Bps,disk_write_Bps,net_recv_Bps,net_send_Bps,gpu_percent,gpu_temp_C,vram_used_bytes\r\n")?;
    for s in h {
        let t = s.time;
        write!(
            out,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
        )?;
        for (i, v) in [
            s.cpu,
            s.value(1),
            s.used,
            s.total,
            s.read,
            s.write,
            s.down,
            s.up,
            s.gpu,
            s.temp,
            s.vram,
        ]
        .iter()
        .enumerate()
        {
            out.write_all(b",")?;
            if v.is_finite() {
                if i < 2 {
                    write!(out, "{v:.2}")?
                } else {
                    write!(out, "{v:.0}")?
                }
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
    let (mut rx, mut tx) = (0., 0.);
    for &(id, a, b) in new {
        if let Some(&(_, x, y)) = old.iter().find(|v| v.0 == id) {
            rx += a.saturating_sub(x) as f64;
            tx += b.saturating_sub(y) as f64;
        }
    }
    (rx / dt, tx / dt)
}
struct Disk {
    query: isize,
    read: isize,
    write: isize,
}
impl Disk {
    fn new() -> Self {
        unsafe {
            let mut d = Self {
                query: 0,
                read: 0,
                write: 0,
            };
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
                PdhCollectQueryData(d.query);
            }
            d
        }
    }
    fn get(&self) -> (f64, f64) {
        unsafe {
            if self.query == 0 || PdhCollectQueryData(self.query) != 0 {
                return (f64::NAN, f64::NAN);
            }
            let value = |c| {
                let mut v: PDH_FMT_COUNTERVALUE = zeroed();
                if c != 0
                    && PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE, null_mut(), &mut v) == 0
                    && v.CStatus <= 1
                {
                    v.Anonymous.doubleValue
                } else {
                    f64::NAN
                }
            };
            (value(self.read), value(self.write))
        }
    }
}
impl Drop for Disk {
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
struct Gpu {
    module: HMODULE,
    device: Device,
    shutdown: Shutdown,
    util: unsafe extern "C" fn(Device, *mut [u32; 2]) -> i32,
    temp: unsafe extern "C" fn(Device, u32, *mut u32) -> i32,
    memory: unsafe extern "C" fn(Device, *mut [u64; 3]) -> i32,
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
                let mut gpu = std::mem::ManuallyDrop::new(Self {
                    module: m,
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
                Some(std::mem::ManuallyDrop::into_inner(gpu))
            })();
            if result.is_none() {
                FreeLibrary(m);
            }
            result
        }
    }
    fn read(&self) -> (f64, f64, f64) {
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
            (a, b, c)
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
pub struct Monitor {
    cpu: Option<Cpu>,
    last: Instant,
    net: Option<Vec<Link>>,
    disk: Disk,
    gpu: Option<Gpu>,
}
impl Monitor {
    pub fn new() -> Self {
        Self {
            disk: Disk::new(),
            cpu: cpu_times(),
            net: links(),
            last: Instant::now(),
            gpu: None,
        }
    }
    pub fn enabled(&self) -> bool {
        self.gpu.is_some()
    }
    pub fn toggle_gpu(&mut self) -> bool {
        if self.enabled() {
            self.gpu = None;
            true
        } else {
            self.gpu = Gpu::open();
            self.enabled()
        }
    }
    pub fn reset(&mut self) {
        self.cpu = cpu_times();
        self.net = links();
        self.disk.get();
        self.last = Instant::now();
    }
    pub fn sample(&mut self) -> Sample {
        let tick = Instant::now();
        let dt = tick.duration_since(self.last).as_secs_f64().max(0.001);
        self.last = tick;
        let now = cpu_times();
        let cpu = self
            .cpu
            .zip(now)
            .and_then(|(a, b)| busy(a, b))
            .unwrap_or(f64::NAN);
        self.cpu = now;
        let next = links();
        let (down, up) = self
            .net
            .as_ref()
            .zip(next.as_ref())
            .map(|(a, b)| traffic(a, b, dt))
            .unwrap_or((f64::NAN, f64::NAN));
        self.net = next;
        let (read, write) = self.disk.get();
        let (gpu, temp, vram) =
            self.gpu
                .as_ref()
                .map(Gpu::read)
                .unwrap_or((f64::NAN, f64::NAN, f64::NAN));
        unsafe {
            let mut mem: MEMORYSTATUSEX = zeroed();
            mem.dwLength = std::mem::size_of_val(&mem) as u32;
            let (used, total) = if GlobalMemoryStatusEx(&mut mem) != 0 {
                (
                    (mem.ullTotalPhys - mem.ullAvailPhys) as f64,
                    mem.ullTotalPhys as f64,
                )
            } else {
                (f64::NAN, f64::NAN)
            };
            let mut time = zeroed();
            GetLocalTime(&mut time);
            Sample {
                tick,
                gap: false,
                time,
                cpu,
                used,
                total,
                read,
                write,
                down,
                up,
                gpu,
                temp,
                vram,
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_math() {
        assert_eq!(busy((10, 50), (40, 90)), Some(25.));
        assert_eq!(busy((10, 50), (40, 50)), None);
        assert_eq!(busy((10, 50), (1, 2)), None);
    }
    #[test]
    fn interfaces_reset_and_hotplug() {
        assert_eq!(
            traffic(
                &[(1, 100, 60), (2, 1, 1)],
                &[(1, 120, 1), (3, 999, 999)],
                2.
            ),
            (10., 0.)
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
        assert!(s
            .lines()
            .skip(1)
            .all(|l| l.split(',').count() == 12 && l.ends_with(",,,") && !l.contains("NaN")));
    }
}

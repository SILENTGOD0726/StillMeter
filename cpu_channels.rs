//! Read-only MSI Afterburner MAHM v2 telemetry, independent of the optional HTTP source.
//! No driver install, device writes, settings changes or elevated process required.
use std::{
    ptr,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Memory::*,
    },
};

const HEADER: usize = 32;
const SIGNATURE: u32 = 0x4d41484d;
const MAX_CHANNELS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    pub id: u16,
    pub clock: Option<f32>,
    pub temperature: Option<f32>,
}
#[derive(Debug, Default, PartialEq)]
pub struct Frame {
    pub stamp: u32,
    pub rows: Vec<Channel>,
    pub power: Option<f32>,
}
impl Frame {
    pub fn max_clock(&self) -> f64 {
        self.rows
            .iter()
            .filter_map(|r| r.clock)
            .map(f64::from)
            .fold(f64::NAN, f64::max)
    }
    pub fn hottest(&self) -> f64 {
        self.rows
            .iter()
            .filter_map(|r| r.temperature)
            .map(f64::from)
            .fold(f64::NAN, f64::max)
    }
}
pub type Reading = Result<Arc<Frame>, &'static str>;

#[derive(Clone, Copy, PartialEq, Debug)]
struct Header {
    offset: usize,
    count: usize,
    stride: usize,
    stamp: u32,
}
impl Header {
    fn decode(words: [u32; 6], now: u64) -> Result<Self, &'static str> {
        let [signature, version, offset, count, stride, stamp] = words;
        if signature != SIGNATURE
            || version >> 16 != 2
            || !(32..=4096).contains(&offset)
            || count > 2048
            || !(1324..=4096).contains(&stride)
            || (offset | stride) % 4 != 0
        {
            return Err("Afterburner 数据格式不可用");
        }
        if u64::from(stamp) > now + 2 || now.saturating_sub(stamp as u64) > 5 {
            return Err("Afterburner 读数已过期");
        }
        Ok(Self {
            offset: offset as usize,
            count: count as usize,
            stride: stride as usize,
            stamp,
        })
    }
}
struct Mapping(HANDLE);
impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct View(MEMORY_MAPPED_VIEW_ADDRESS, usize);
impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.0);
        }
    }
}
impl Mapping {
    fn view(&self, size: usize) -> Result<View, &'static str> {
        let v = unsafe { MapViewOfFile(self.0, FILE_MAP_READ, 0, 0, size) };
        if v.Value.is_null() {
            Err("无法映射 Afterburner 读数")
        } else {
            Ok(View(v, size))
        }
    }
}
impl View {
    // Fixed-width volatile loads avoid retaining a Rust reference to a mutable shared buffer.
    fn word(&self, index: usize) -> u32 {
        assert!(index % 4 == 0 && index + 4 <= self.1);
        unsafe { ptr::read_volatile(self.0.Value.cast::<u8>().add(index).cast::<u32>()) }
    }
    fn header(&self, now: u64) -> Result<Header, &'static str> {
        Header::decode(std::array::from_fn(|i| self.word(i * 4)), now)
    }
    fn entry(&self, offset: usize, out: &mut Frame) {
        let kind = self.word(offset + 1320);
        if !matches!(kind, 0x80 | 0xa0 | 0x100) {
            return;
        }
        let value = f32::from_bits(self.word(offset + 1300));
        if !value.is_finite() || value == f32::MAX {
            return;
        }
        let mut name = [0u8; 32];
        for (j, bytes) in name.chunks_exact_mut(4).enumerate() {
            bytes.copy_from_slice(&self.word(offset + j * 4).to_le_bytes());
        }
        let Some(text) = name
            .split(|n| *n == 0)
            .next()
            .and_then(|v| std::str::from_utf8(v).ok())
        else {
            return;
        };
        let unit = self.word(offset + 260).to_le_bytes();
        accept(out, kind, text, unit, value);
    }
    fn snapshot(&self, h: Header) -> Frame {
        let mut frame = Frame {
            stamp: h.stamp,
            ..Default::default()
        };
        for i in 0..h.count {
            self.entry(h.offset + i * h.stride, &mut frame);
        }
        frame.rows.sort_unstable_by_key(|r| r.id);
        frame
    }
}
fn accept(out: &mut Frame, kind: u32, text: &str, unit: [u8; 4], value: f32) {
    if !value.is_finite() {
        return;
    }
    if kind == 0x100
        && text == "CPU power"
        && unit.starts_with(b"W\0")
        && (0.0..=2000.).contains(&value)
    {
        out.power = Some(value);
        return;
    }
    let Some((number, field)) = text.strip_prefix("CPU").and_then(|s| s.split_once(' ')) else {
        return;
    };
    let Some(id) = number
        .parse::<u16>()
        .ok()
        .filter(|&n| n > 0 && n as usize <= MAX_CHANNELS)
    else {
        return;
    };
    let clock =
        kind == 0xa0 && field == "clock" && unit == *b"MHz\0" && (1.0..=15000.).contains(&value);
    let temperature = kind == 0x80
        && field == "temperature"
        && (unit.starts_with(b"\xb0C\0")
            || unit.starts_with(b"C\0")
            || unit.starts_with(b"\xc2\xb0C\0"))
        && (-50.0..=150.).contains(&value);
    if !clock && !temperature {
        return;
    }
    let i = out.rows.iter().position(|r| r.id == id).unwrap_or_else(|| {
        out.rows.push(Channel {
            id,
            clock: None,
            temperature: None,
        });
        out.rows.len() - 1
    });
    if clock {
        out.rows[i].clock = Some(value);
    } else {
        out.rows[i].temperature = Some(value);
    }
}

pub fn read() -> Reading {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "系统时间不可用")?
        .as_secs();
    let handle = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, w!("MAHMSharedMemory")) };
    if handle.is_null() {
        return Err(
            if unsafe { windows_sys::Win32::Foundation::GetLastError() } == 5 {
                "Afterburner 未授予读取权限"
            } else {
                "未连接 MSI Afterburner"
            },
        );
    }
    let mapping = Mapping(handle);
    let h = mapping.view(HEADER)?.header(now)?;
    // The first mapping and validated v2 limits determine the size. Never use
    // changed offsets from the publisher until a new, bounded view is created.
    let view = mapping.view(h.offset + h.count * h.stride)?;
    for _ in 0..2 {
        let frame = view.snapshot(h);
        if view.header(now)? != h || frame != view.snapshot(h) {
            continue;
        }
        if frame.rows.is_empty() {
            return Err("Afterburner 未启用逐核监控");
        }
        return Ok(Arc::new(frame));
    }
    Err("Afterburner 正在更新")
}

// MAHM timestamps have one-second resolution. The publisher can advance the
// timestamp before updating every row, so require two matching samples apart
// in time. The UI thread never waits for the producer.
pub struct Source(Arc<Mutex<Reading>>);
impl Source {
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(Err("正在读取 CPU 通道…")));
        let shared = Arc::downgrade(&state);
        let worker = std::thread::Builder::new()
            .name("cpu-monitor".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let mut previous = None;
                loop {
                    let Some(shared) = shared.upgrade() else {
                        break;
                    };
                    let current = read();
                    let mut wait = 140;
                    match &current {
                        Ok(next) => {
                            if previous.as_ref() == Some(next) {
                                if let Ok(mut lock) = shared.lock() {
                                    *lock = Ok(Arc::clone(next));
                                }
                            }
                            previous = Some(Arc::clone(next));
                        }
                        Err(e) => {
                            previous = None;
                            if *e != "Afterburner 正在更新" {
                                if let Ok(mut lock) = shared.lock() {
                                    *lock = Err(e);
                                }
                                wait = 1500;
                            }
                        }
                    }
                    drop(shared);
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                }
            });
        if worker.is_err() {
            *state.lock().unwrap() = Err("无法启动 CPU 传感器线程");
        }
        Self(state)
    }
    pub fn latest(&self) -> Reading {
        let result = self.0.lock().map_err(|_| "CPU 通道已断开")?.clone();
        if let Ok(frame) = &result {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| "系统时间不可用")?
                .as_secs();
            if u64::from(frame.stamp) > now + 2 || now.saturating_sub(frame.stamp as u64) > 5 {
                return Err("Afterburner 读数已过期");
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_stale_or_malformed_sources() {
        let header = [SIGNATURE, 0x20000, 32, 54, 1324, 100];
        assert!(Header::decode(header, 102).is_ok());
        assert!(Header::decode(header, 106).is_err());
        for (i, n) in [
            (0, 0xdead),
            (1, 0x10000),
            (2, 31),
            (3, u32::MAX),
            (4, 1323),
            (4, 1325),
            (5, 111),
        ] {
            let mut bad = header;
            bad[i] = n;
            assert!(Header::decode(bad, 102).is_err());
        }
        let mut f = Frame::default();
        for name in [
            "CPU clock",
            "GPU1 clock",
            "CPU0 clock",
            "CPU1 usage",
            "CPU257 clock",
        ] {
            accept(&mut f, 0xa0, name, *b"MHz\0", 3500.);
        }
        accept(&mut f, 0xa0, "CPU1 clock", *b"MHz\0", f32::MAX);
        accept(&mut f, 0xa0, "CPU1 clock", *b"GHz\0", 3.5);
        assert!(f.rows.is_empty());
        accept(&mut f, 0xa0, "CPU1 clock", *b"MHz\0", 3500.);
        accept(&mut f, 0x80, "CPU1 temperature", *b"\xb0C\0\0", 60.);
        assert_eq!((f.rows.len(), f.max_clock(), f.hottest()), (1, 3500., 60.));
    }
    #[test]
    #[ignore]
    fn live_afterburner() {
        let mut last = 0;
        for _ in 0..12 {
            let Ok(r) = read() else {
                continue;
            };
            if r.stamp != last {
                println!(
                    "MAHM {} {:?} W peak {:.3} MHz, hottest {:.1} C, {:?}",
                    r.stamp,
                    r.power,
                    r.max_clock(),
                    r.hottest(),
                    r.rows
                );
                assert!(r.max_clock().is_finite());
                if last != 0 {
                    return;
                }
                last = r.stamp;
            }
            std::thread::sleep(std::time::Duration::from_millis(280));
        }
        panic!("No second live CPU telemetry frame");
    }
}

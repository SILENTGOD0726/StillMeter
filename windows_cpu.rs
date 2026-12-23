//! Windows PDH instance numbers identify logical processors, not physical cores.
//! Keep relative performance and ACPI zones separate from hardware MHz and CPU °C.
use std::{collections::BTreeMap, mem::size_of, ptr::null, sync::Arc};
use windows_sys::{core::w, Win32::System::Performance::*};

pub type Id = (u16, u16);
#[derive(Clone, Debug)]
pub struct Row {
    pub id: Id,
    pub load: Option<f64>,
    pub performance: Option<f64>,
}
#[derive(Default, Clone)]
pub struct Frame {
    pub rows: Arc<[Row]>,
    pub hottest_zone: Option<f64>,
}
impl Frame {
    pub fn busiest(&self) -> f64 {
        self.rows
            .iter()
            .filter_map(|r| r.load)
            .fold(f64::NAN, f64::max)
    }
    pub fn mean_performance(&self) -> f64 {
        let values = self.rows.iter().filter_map(|r| r.performance);
        let (sum, n) = values.fold((0., 0.), |(s, n), v| (s + v, n + 1.));
        if n > 0. {
            sum / n
        } else {
            f64::NAN
        }
    }
}

fn id(name: &str) -> Option<Id> {
    let (group, index) = name.split_once(',')?;
    Some((group.parse().ok()?, index.parse().ok()?))
}
fn zone(tenths_kelvin: f64) -> Option<f64> {
    let c = tenths_kelvin / 10. - 273.15;
    (-50.0..=150.).contains(&c).then_some(c)
}

#[derive(Default)]
pub struct Source {
    query: isize,
    load: isize,
    performance: isize,
    thermal: isize,
    buffer: Vec<u64>,
    primed: bool,
}
impl Source {
    pub fn new() -> Self {
        let mut s = Self::default();
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut s.query) == 0 {
                for (path, handle) in [
                    (
                        w!("\\Processor Information(*)\\% Processor Time"),
                        &mut s.load,
                    ),
                    (
                        w!("\\Processor Information(*)\\% Processor Performance"),
                        &mut s.performance,
                    ),
                    (
                        w!("\\Thermal Zone Information(*)\\High Precision Temperature"),
                        &mut s.thermal,
                    ),
                ] {
                    if PdhAddEnglishCounterW(s.query, path, 0, handle) != 0 {
                        *handle = 0;
                    }
                }
            }
        }
        s
    }
    // PDH places the items and their UTF-16 names in one caller-owned buffer.
    // Check both ranges before reading and never retain pointers across calls.
    fn each(&mut self, counter: isize, mut accept: impl FnMut(&str, f64)) {
        if counter == 0 {
            return;
        }
        if self.buffer.is_empty() {
            self.buffer.resize(512, 0);
        }
        for _ in 0..2 {
            let bytes = self.buffer.len() * 8;
            let mut size = bytes as u32;
            let mut count = 0;
            let ptr = self
                .buffer
                .as_mut_ptr()
                .cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let result = unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_DOUBLE | crate::monitor::PDH_FMT_NOCAP100,
                    &mut size,
                    &mut count,
                    ptr,
                )
            };
            if result == PDH_MORE_DATA && (size as usize) > bytes && size <= 1024 * 1024 {
                self.buffer.resize((size as usize).div_ceil(8), 0);
                continue;
            }
            if result != 0 || count as usize > bytes / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() {
                return;
            }
            let start = ptr as usize;
            let end = start + bytes;
            for i in 0..count as usize {
                let item = unsafe { ptr.add(i).read() };
                let address = item.szName as usize;
                if item.FmtValue.CStatus > 1
                    || address < start + count as usize * size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
                    || address >= end
                    || address % 2 != 0
                {
                    continue;
                }
                let data = unsafe {
                    std::slice::from_raw_parts(item.szName, ((end - address) / 2).min(256))
                };
                let Some(n) = data.iter().position(|&x| x == 0) else {
                    continue;
                };
                let value = unsafe { item.FmtValue.Anonymous.doubleValue };
                if value.is_finite() {
                    accept(&String::from_utf16_lossy(&data[..n]), value);
                }
            }
            return;
        }
    }
    pub fn sample(&mut self, warming: bool) -> Frame {
        let ready = self.primed && !warming;
        self.primed = self.query != 0 && unsafe { PdhCollectQueryData(self.query) } == 0;
        if !self.primed || !ready {
            return Frame::default();
        }
        let mut rows = BTreeMap::new();
        for (counter, is_load) in [(self.load, true), (self.performance, false)] {
            self.each(counter, |name, v| {
                if let Some(key) = id(name) {
                    let row = rows.entry(key).or_insert(Row {
                        id: key,
                        load: None,
                        performance: None,
                    });
                    if is_load {
                        row.load = (0.0..=100.).contains(&v).then_some(v);
                    } else {
                        row.performance = (v >= 0.).then_some(v);
                    }
                }
            });
        }
        let mut hottest_zone: Option<f64> = None;
        self.each(self.thermal, |_, raw| {
            if let Some(t) = zone(raw) {
                hottest_zone = Some(hottest_zone.map_or(t, |v| v.max(t)));
            }
        });
        Frame {
            rows: rows.into_values().collect(),
            hottest_zone,
        }
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        if self.query != 0 {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_units_and_instances() {
        assert_eq!(id("1,10"), Some((1, 10)));
        for s in ["0,_Total", "_Total", "0,1,2", "0,-1"] {
            assert_eq!(id(s), None);
        }
        assert_eq!(zone(0.), None);
        assert!((zone(3452.).unwrap() - 72.05).abs() < 0.001);
        let frame = Frame {
            rows: Arc::from([
                Row {
                    id: (0, 0),
                    load: Some(0.),
                    performance: Some(175.),
                },
                Row {
                    id: (0, 1),
                    load: None,
                    performance: None,
                },
            ]),
            hottest_zone: None,
        };
        assert_eq!(frame.busiest(), 0.);
        assert_eq!(frame.mean_performance(), 175.);
        assert!(Frame::default().busiest().is_nan());
    }
}

//! Short-lived DXGI inventory. Only the sampler thread enumerates devices.
//! Adapter keys are session-local and never written to logs or preferences.
use std::sync::Arc;
const NVIDIA: u32 = 0x10de;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    hi: u32,
    lo: u32,
    node: u32,
}
impl Key {
    pub fn parse(raw: &str) -> Option<Self> {
        let (id, node) = raw.split_once("_phys_")?;
        let (hi, lo) = id.split_once('_')?;
        let half = |v: &str| {
            u32::from_str_radix(v.strip_prefix("0x").or_else(|| v.strip_prefix("0X"))?, 16).ok()
        };
        Some(Self {
            hi: half(hi)?,
            lo: half(lo)?,
            node: node.parse().ok()?,
        })
    }
}
struct Adapter {
    hi: u32,
    lo: u32,
    vendor: u32,
    name: Arc<str>,
}
#[derive(Default)]
pub struct Inventory(Vec<Adapter>);
impl Inventory {
    pub fn read() -> Self {
        unsafe { enumerate() }
    }
    pub fn index(&self, key: Key) -> Option<usize> {
        self.0.iter().position(|a| a.hi == key.hi && a.lo == key.lo)
    }
    fn lookup(&self, key: Key) -> Option<&Adapter> {
        self.0.get(self.index(key)?)
    }
    // The offline checker exposes descriptions, never raw local identifiers.
    #[allow(dead_code)]
    pub fn models(&self) -> impl Iterator<Item = (&str, u32)> {
        self.0.iter().map(|a| (a.name.as_ref(), a.vendor))
    }
    pub fn name(&self, key: Option<Key>) -> Option<Arc<str>> {
        self.lookup(key?).map(|a| a.name.clone())
    }
    pub fn needs_windows(&self) -> bool {
        self.0.is_empty() || self.0.iter().any(|a| a.vendor != NVIDIA)
    }
    pub fn known_nvidia(&self) -> bool {
        self.0.iter().any(|a| a.vendor == NVIDIA)
    }
    pub fn has_nvidia(&self) -> bool {
        self.0.is_empty() || self.known_nvidia()
    }
    // Only use optional vendor details on a mixed machine when we can
    // unambiguously associate the Windows winner and the sole NVML device.
    pub fn matches_nvidia(&self, key: Option<Key>, name: &str) -> bool {
        let Some(k) = key else { return false };
        k.node == 0
            && self
                .lookup(k)
                .is_some_and(|a| a.vendor == NVIDIA && a.name.eq_ignore_ascii_case(name))
            && self.0.iter().filter(|a| a.vendor == NVIDIA).count() == 1
    }
}
type Obj = *mut *const usize;
#[link(name = "dxgi", kind = "raw-dylib")]
extern "system" {
    fn CreateDXGIFactory1(id: *const windows_sys::core::GUID, factory: *mut Obj) -> i32;
}
#[repr(C)]
struct Desc {
    name: [u16; 128],
    vendor: u32,
    device: u32,
    subsystem: u32,
    revision: u32,
    memory: [usize; 3],
    lo: u32,
    hi: u32,
    flags: u32,
}
unsafe fn release(object: Obj) {
    let f: unsafe extern "system" fn(Obj) -> u32 = std::mem::transmute(*(*object).add(2));
    f(object);
}

struct Owned(Obj);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { release(self.0) }
    }
}
// IDXGIFactory1::EnumAdapters1 and IDXGIAdapter1::GetDesc1 occupy
// slots 12 and 10 in dxgi.h, including inherited IUnknown methods.
unsafe fn enumerate() -> Inventory {
    let mut items = Vec::new();
    let mut factory = std::ptr::null_mut::<*const usize>();
    let id = windows_sys::core::GUID::from_u128(0x770aae78_f26f_4dba_a829_253c83d1b387);
    if CreateDXGIFactory1(&id, &mut factory) < 0 || factory.is_null() {
        return Inventory::default();
    }
    let _factory = Owned(factory);
    let next: unsafe extern "system" fn(Obj, u32, *mut Obj) -> i32 =
        std::mem::transmute(*(*factory).add(12));
    for i in 0..64 {
        let mut adapter = std::ptr::null_mut();
        if next(factory, i, &mut adapter) < 0 || adapter.is_null() {
            break;
        }
        let _adapter = Owned(adapter);
        let describe: unsafe extern "system" fn(Obj, *mut Desc) -> i32 =
            std::mem::transmute(*(*adapter).add(10));
        let mut d: Desc = std::mem::zeroed();
        if describe(adapter, &mut d) < 0 || d.flags & 2 != 0 {
            continue;
        }
        let n = d.name.iter().position(|&c| c == 0).unwrap_or(d.name.len());
        let name = String::from_utf16_lossy(&d.name[..n]);
        items.push(Adapter {
            hi: d.hi,
            lo: d.lo,
            vendor: d.vendor,
            name: name.trim().into(),
        });
    }
    Inventory(items)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn gpu(lo: u32, vendor: u32, name: &str) -> Adapter {
        Adapter {
            hi: 0,
            lo,
            vendor,
            name: name.into(),
        }
    }
    #[test]
    fn integrated_amd_intel_and_hybrid_selection() {
        for vendor in [0x1002, 0x8086] {
            let mut devices = Inventory(vec![gpu(3, vendor, "Integrated")]);
            assert!(devices.needs_windows() && !devices.has_nvidia());
            devices.0.push(gpu(4, NVIDIA, "Discrete"));
            let igpu = Key::parse("0x00000000_0x00000003_phys_0");
            let dgpu = Key::parse("0x0_0x4_phys_0");
            assert!(devices.needs_windows() && devices.has_nvidia());
            assert_eq!(devices.name(igpu).as_deref(), Some("Integrated"));
            assert!(!devices.matches_nvidia(igpu, "Discrete"));
            assert!(devices.matches_nvidia(dgpu, "Discrete"));
            assert!(!devices.matches_nvidia(dgpu, "Other"));
            assert!(!devices.matches_nvidia(Key::parse("0x0_0x4_phys_1"), "Discrete"));
            devices.0.push(gpu(5, NVIDIA, "Discrete"));
            assert!(!devices.matches_nvidia(dgpu, "Discrete"));
        }
    }
    #[test]
    fn malformed_keys_and_unidentified_devices_do_not_guess() {
        for s in ["", "0x1_0x2", "0xg_0x2_phys_1", "0x0_0x2_phys_0_eng_1"] {
            assert_eq!(Key::parse(s), None);
        }
        let devices = Inventory::default();
        assert!(devices.needs_windows());
        assert_eq!(devices.name(Key::parse("0x0_0x3_phys_0")), None);
        assert!(!devices.matches_nvidia(None, ""));
    }
}

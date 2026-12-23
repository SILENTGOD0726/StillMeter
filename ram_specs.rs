//! Firmware-reported DDR configuration (SMBIOS Type 17).
use windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RamSpecs {
    pub installed: usize,
    pub slots: usize,
    pub configured_mt: Vec<u32>,
    pub configured_mv: Vec<u16>,
}

impl RamSpecs {
    pub fn read() -> Self {
        const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
        unsafe {
            let size = GetSystemFirmwareTable(RSMB, 0, core::ptr::null_mut(), 0);
            if !(8..=4 * 1024 * 1024).contains(&size) {
                return Self::default();
            }
            let mut raw = vec![0u8; size as usize];
            if GetSystemFirmwareTable(RSMB, 0, raw.as_mut_ptr(), size) != size {
                return Self::default();
            }
            let length = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
            raw.get(8..)
                .and_then(|b| b.get(..length))
                .map(Self::parse)
                .unwrap_or_default()
        }
    }

    fn parse(mut records: &[u8]) -> Self {
        let mut out = Self::default();
        while records.len() >= 4 {
            let length = records[1] as usize;
            let Some(body) = records.get(..length).filter(|_| length >= 4) else {
                break;
            };
            let Some(end) = records[length..].windows(2).position(|x| x == [0, 0]) else {
                break;
            };
            if body[0] == 127 {
                break;
            }
            if body[0] == 17 && length >= 0x15 {
                let word = |at| {
                    body.get(at..at + 2)
                        .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
                        .unwrap_or(0)
                };
                out.slots += 1;
                if word(0x0c) != 0 {
                    out.installed += 1;
                    // SMBIOS reports the configured transfer rate, not a measured clock.
                    let rate = match word(0x20) {
                        u16::MAX => body
                            .get(0x58..0x5c)
                            .map(|b| u32::from_le_bytes(b.try_into().unwrap()) & 0x7fff_ffff)
                            .unwrap_or(0),
                        n => u32::from(n),
                    };
                    if rate > 0 && !out.configured_mt.contains(&rate) {
                        out.configured_mt.push(rate);
                    }
                    let mv = word(0x26);
                    if (1..=u16::MAX - 1).contains(&mv) && !out.configured_mv.contains(&mv) {
                        out.configured_mv.push(mv);
                    }
                }
            }
            records = &records[length + end + 2..];
        }
        out.configured_mt.sort_unstable();
        out.configured_mv.sort_unstable();
        out
    }

    pub fn rate(&self) -> String {
        match self.configured_mt.as_slice() {
            [] => "固件未报告".into(),
            [only] => format!("{only} MT/s"),
            rates => format!("{}–{} MT/s", rates[0], rates[rates.len() - 1]),
        }
    }

    pub fn voltage(&self) -> String {
        match self.configured_mv.as_slice() {
            [] => "固件未报告".into(),
            [only] => format!("{:.2} V", f64::from(*only) / 1000.),
            values => format!(
                "{:.2}–{:.2} V",
                f64::from(values[0]) / 1000.,
                f64::from(values[values.len() - 1]) / 1000.
            ),
        }
    }
}

#[test]
fn reads_populated_slots_and_extended_rates() {
    let mut a = vec![0u8; 0x5c + 2];
    a[0] = 17;
    a[1] = 0x5c;
    a[0x0c..0x0e].copy_from_slice(&16384u16.to_le_bytes());
    a[0x20..0x22].copy_from_slice(&u16::MAX.to_le_bytes());
    a[0x26..0x28].copy_from_slice(&1200u16.to_le_bytes());
    a[0x58..0x5c].copy_from_slice(&72000u32.to_le_bytes());
    let mut empty = a.clone();
    empty[0x0c] = 0;
    empty[0x0d] = 0;
    a.extend(empty);
    let result = RamSpecs::parse(&a);
    assert_eq!(result.slots, 2);
    assert_eq!(result.installed, 1);
    assert_eq!(result.rate(), "72000 MT/s");
    assert_eq!(result.voltage(), "1.20 V");
    assert_eq!(RamSpecs::parse(&a[..10]), RamSpecs::default());
}

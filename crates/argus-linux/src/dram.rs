use std::{fs, path::Path, process::Command};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrcMismatch {
    pub computed: u16,
    pub stored: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub summary: String,
    pub crc_mismatch: Option<CrcMismatch>,
}

fn format_mhz(mhz: f64) -> String {
    let rounded = (mhz * 10.).round() / 10.;
    if (rounded - rounded.round()).abs() < 1e-6 {
        format!("{:.0} MHz", rounded.round())
    } else {
        format!("{rounded:.1} MHz")
    }
}

fn clock_rate(mts: u32, exact_mts: f64) -> String {
    format!("{mts} MT/s  ·  {}", format_mhz(exact_mts / 2.))
}

pub fn clock(mts: u32) -> String {
    if mts == 0 {
        return "—".into();
    }
    // Recover exact 100/3 MT/s DDR steps (e.g. 2133 -> 1066.7 MHz instead of 1066.5 MHz).
    let step = (mts as f64 * 3. / 100.).round() * 100. / 3.;
    let exact = if (step - mts as f64).abs() <= 0.7 {
        step
    } else {
        mts as f64
    };
    clock_rate(mts, exact)
}

// Corsair CM4X DDR4 module identifiers encode speed and CAS only.
pub fn rated(part: &str) -> Option<String> {
    let (capacity, tail) = part.strip_prefix("CM4X")?.split_once("GC")?;
    capacity.parse::<u16>().ok()?;
    let (speed, rest) = tail.split_once('C')?;
    let speed = speed.parse::<u32>().ok()?;
    let cl = rest
        .split(|ch: char| !ch.is_ascii_digit())
        .next()?
        .parse::<u8>()
        .ok()?;
    ((1200..=6000).contains(&speed) && (7..=52).contains(&cl))
        .then(|| format!("{}  ·  CL{cl}", clock(speed)))
}

fn profile(bytes: &[u8], xmp: bool) -> Option<String> {
    let (cycle, fine, start, adjust, mask) = if xmp {
        (3, 38, 8, 37, 4)
    } else {
        (18, 125, 24, 123, 20)
    };
    let ps = |i: usize, j: usize| bytes[i] as i32 * 125 + bytes[j] as i8 as i32;
    let period = ps(cycle, fine);
    if !(330..=1700).contains(&period) {
        return None;
    }
    let speed = (60_000.0 / period as f64).round() * 100. / 3.;
    let cycles = |n: i32| (n as f64 * speed / 2_000_000. + 0.974).floor() as u32;
    let min_cl = cycles(ps(start, adjust));
    let first = if bytes[mask + 3] & 128 == 0 { 7 } else { 23 };
    let cl = (0..30)
        .find(|i| first + i >= min_cl && bytes[mask + (*i / 8) as usize] & (1 << (*i % 8)) != 0)?
        + first;
    let rcd = cycles(ps(start + 1, adjust - 1));
    let rp = cycles(ps(start + 2, adjust - 2));
    let ras = cycles((((bytes[start + 3] & 15) as i32) * 256 + bytes[start + 4] as i32) * 125);
    if min_cl == 0 || rcd == 0 || rp == 0 || ras == 0 {
        return None;
    }
    let voltage = if xmp {
        let volts = bytes[0] >> 7;
        let hundredths = bytes[0] & 0x7f;
        (volts == 1 && (10..=65).contains(&hundredths))
            .then(|| format!("{volts}.{hundredths:02} V"))
    } else {
        (bytes[11] & 0x03 != 0).then(|| "1.20 V".to_owned())
    };
    let mut summary = format!(
        "{}  ·  {cl}-{rcd}-{rp}-{ras}",
        clock_rate(speed.round() as u32, speed)
    );
    if let Some(v) = voltage {
        summary.push_str("  ·  ");
        summary.push_str(&v);
    }
    Some(summary)
}

fn base_crc_mismatch(bytes: &[u8]) -> Option<CrcMismatch> {
    let mut computed = 0u16;
    for &byte in &bytes[..126] {
        computed ^= u16::from(byte) << 8;
        for _ in 0..8 {
            computed = if computed & 0x8000 != 0 {
                (computed << 1) ^ 0x1021
            } else {
                computed << 1
            };
        }
    }
    let stored = u16::from_le_bytes([bytes[126], bytes[127]]);
    (computed != stored).then_some(CrcMismatch { computed, stored })
}

fn decode(bytes: &[u8]) -> Option<(String, Vec<Profile>)> {
    if bytes.len() < 349 || bytes[2] != 12 || bytes[17] & 15 != 0 {
        return None;
    }
    let part = std::str::from_utf8(&bytes[329..349])
        .ok()?
        .trim_matches([' ', '\0']);
    if part.is_empty() {
        return None;
    }
    let mut profiles = Vec::new();
    if let Some(summary) = profile(bytes, false) {
        profiles.push(Profile {
            name: "SPD · JEDEC".into(),
            summary,
            crc_mismatch: base_crc_mismatch(bytes),
        });
    }
    if bytes.len() >= 487 && bytes[384..386] == [12, 74] && bytes[387] == 0x20 {
        for i in 0..2 {
            if bytes[386] & (1 << i) != 0
                && let Some(summary) = profile(&bytes[393 + i * 47..], true)
            {
                profiles.push(Profile {
                    name: format!("SPD · XMP {}", i + 1),
                    summary,
                    crc_mismatch: None,
                });
            }
        }
    }
    Some((part.into(), profiles))
}

fn authorized() -> bool {
    std::env::var_os("ARGUS_MEMORY_SUDO").as_deref() == Some(std::ffi::OsStr::new("1"))
}

pub fn profiles() -> Vec<(String, Vec<Profile>)> {
    if !crate::settings::kernel_sensors_enabled() {
        return Vec::new();
    }
    let snapshot = fs::read_to_string("/sys/kernel/argus_memory/spd").unwrap_or_default();
    let captured = snapshot.lines().filter_map(|line| {
        if line.len() != 974 || !line.is_ascii() {
            return None;
        }
        let bytes = (0..487)
            .map(|i| u8::from_str_radix(&line[i * 2..i * 2 + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        decode(&bytes)
    });
    // Never probe arbitrary I2C addresses. Use existing kernel-bound DDR4 EEPROMs only.
    fs::read_dir("/sys/bus/i2c/drivers/ee1004")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path().join("eeprom");
            if !path.is_file() {
                return None;
            }
            let bytes = fs::read(&path).ok().or_else(|| {
                if !authorized() {
                    return None;
                }
                let out = Command::new("/usr/bin/sudo")
                    .args(["-n", "--", "/usr/bin/cat"])
                    .arg(&path)
                    .output()
                    .ok()?;
                out.status.success().then_some(out.stdout)
            })?;
            decode(&bytes)
        })
        .chain(captured)
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelTiming {
    pub channel: String,
    pub cl: u32,
    pub rcdrd: u32,
    pub rcdwr: u32,
    pub rp: u32,
    pub ras: u32,
}

impl ChannelTiming {
    pub fn detail(&self) -> String {
        format!(
            "{}-{}-{}-{}  ·  tRCDWR {}",
            self.cl, self.rcdrd, self.rp, self.ras, self.rcdwr
        )
    }

    pub fn primary(&self) -> String {
        if self.rcdrd == self.rcdwr {
            format!("{}-{}-{}-{}", self.cl, self.rcdrd, self.rp, self.ras)
        } else {
            self.detail()
        }
    }

    fn values(&self) -> (u32, u32, u32, u32, u32) {
        (self.cl, self.rcdrd, self.rcdwr, self.rp, self.ras)
    }
}

/// Returns the shared primary timing only when every active UMC channel reports identical timings.
pub fn uniform_timing(timings: &[ChannelTiming]) -> Option<String> {
    let first = timings.first()?;
    timings
        .iter()
        .all(|t| t.values() == first.values())
        .then(|| first.primary())
}

fn timings(channel: u8, reg: u32, rp_reg: u32) -> Option<ChannelTiming> {
    let cl = reg & 63;
    let ras = (reg >> 8) & 127;
    let rcdrd = (reg >> 16) & 63;
    let rcdwr = (reg >> 24) & 63;
    let rp = (rp_reg >> 16) & 63;
    if [cl, rcdrd, rcdwr, rp].iter().any(|n| !(5..63).contains(n)) || !(10..127).contains(&ras) {
        return None;
    }
    Some(ChannelTiming {
        channel: format!("UMC {channel}"),
        cl,
        rcdrd,
        rcdwr,
        rp,
        ras,
    })
}

pub fn current() -> Vec<ChannelTiming> {
    if !crate::settings::kernel_sensors_enabled() {
        return Vec::new();
    }
    if let Ok(snapshot) = fs::read_to_string("/sys/kernel/argus_memory/umc") {
        let rows = parse_umc(&snapshot);
        if !rows.is_empty() {
            return rows;
        }
    }
    let cpu = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let get = |name: &str| {
        cpu.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim() == name)
            .map(|(_, v)| v.trim())
    };
    if get("vendor_id") != Some("AuthenticAMD")
        || get("cpu family") != Some("25")
        || get("model") != Some("33")
        || !Path::new("/sys/kernel/ryzen_smu_drv/smn").is_file()
    {
        return Vec::new();
    }
    let mut command = if authorized() {
        let mut c = Command::new("/usr/bin/sudo");
        c.args(["-n", "--", "/usr/bin/python3"]);
        c
    } else {
        Command::new("/usr/bin/python3")
    };
    let Ok(out) = command
        .args(["-I", "-S", "-c", include_str!("read_umc.py")])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_umc(&String::from_utf8_lossy(&out.stdout))
}
fn parse_umc(snapshot: &str) -> Vec<ChannelTiming> {
    snapshot
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let channel = words.next()?.parse::<u8>().ok()?;
            timings(
                channel,
                words.next()?.parse().ok()?,
                words.next()?.parse().ok()?,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_snapshot() {
        if !Path::new("/sys/kernel/argus_memory/umc").is_file() {
            return;
        }
        let raw = fs::read_to_string("/sys/kernel/argus_memory/umc").unwrap();
        assert_eq!(parse_umc(&raw).len(), raw.lines().count());
        let spd = fs::read_to_string("/sys/kernel/argus_memory/spd").unwrap();
        if !spd.is_empty() {
            let profiles = profiles();
            assert!(profiles.len() >= spd.lines().count());
            assert!(profiles.iter().all(|(_, p)| !p.is_empty()));
        }
    }
    #[test]
    fn rated_values() {
        assert_eq!(
            rated("CM4X32GC3600C18K2D").unwrap(),
            "3600 MT/s  ·  1800 MHz  ·  CL18"
        );
        assert!(rated("CM4X32GC3200C16K2E").unwrap().ends_with("CL16"));
        assert!(rated("OTHER3600C18").is_none());
    }
    #[test]
    fn clock_formats_fractional_ddr_steps() {
        assert_eq!(clock(0), "—");
        assert_eq!(clock(2133), "2133 MT/s  ·  1066.7 MHz");
        assert_eq!(clock(2666), "2666 MT/s  ·  1333.3 MHz");
        assert_eq!(clock(2933), "2933 MT/s  ·  1466.7 MHz");
        assert_eq!(clock(3200), "3200 MT/s  ·  1600 MHz");
        assert_eq!(clock(3600), "3600 MT/s  ·  1800 MHz");
    }
    #[test]
    fn spd_profiles() {
        let mut s = [0u8; 512];
        s[2] = 12;
        s[11] = 0x03;
        s[329..333].copy_from_slice(b"TEST");
        s[18] = 5;
        s[21] = 2;
        s[24..29].copy_from_slice(&[80, 90, 90, 0, 180]);
        s[384..388].copy_from_slice(&[12, 74, 1, 32]);
        s[393] = 0xa3;
        s[396] = 4;
        s[431] = 56;
        s[398] = 8;
        s[401..406].copy_from_slice(&[80, 98, 98, 0, 187]);
        // At 3600 MT/s, 12250 ps rounds up to 23 clocks without the fine correction.
        assert_eq!(
            decode(&s).unwrap().1[1].summary,
            "3600 MT/s  ·  1800 MHz  ·  18-23-23-43  ·  1.35 V"
        );
        s[428] = (-28_i8) as u8;
        s[429] = (-28_i8) as u8;
        let mismatch = base_crc_mismatch(&s).unwrap();
        s[126..128].copy_from_slice(&mismatch.computed.to_le_bytes());
        let (_, v) = decode(&s).unwrap();
        assert_eq!(v[0].name, "SPD · JEDEC");
        assert_eq!(
            v[0].summary,
            "3200 MT/s  ·  1600 MHz  ·  16-18-18-36  ·  1.20 V"
        );
        assert!(v[0].crc_mismatch.is_none());
        assert_eq!(
            v[1].summary,
            "3600 MT/s  ·  1800 MHz  ·  18-22-22-43  ·  1.35 V"
        );
        assert!(v[1].crc_mismatch.is_none());
        // Clearing byte 11 triggers a CRC mismatch and omits nominal voltage.
        s[11] = 0x00;
        let (_, bad) = decode(&s).unwrap();
        assert_eq!(bad[0].summary, "3200 MT/s  ·  1600 MHz  ·  16-18-18-36");
        assert_eq!(
            bad[0].crc_mismatch.as_ref().map(|c| c.stored),
            Some(mismatch.computed)
        );
        assert!(decode(&s[..100]).is_none());
    }
    #[test]
    fn umc_fields() {
        let ch0 = timings(0, 16 | (36 << 8) | (18 << 16) | (17 << 24), 18 << 16).unwrap();
        assert_eq!(ch0.channel, "UMC 0");
        assert_eq!(ch0.detail(), "16-18-18-36  ·  tRCDWR 17");
        assert_eq!(ch0.primary(), "16-18-18-36  ·  tRCDWR 17");
        let sym0 = timings(0, 16 | (38 << 8) | (20 << 16) | (20 << 24), 20 << 16).unwrap();
        let sym1 = timings(1, 16 | (38 << 8) | (20 << 16) | (20 << 24), 20 << 16).unwrap();
        assert_eq!(
            uniform_timing(&[sym0.clone(), sym1]).as_deref(),
            Some("16-20-20-38")
        );
        assert!(uniform_timing(&[sym0, ch0]).is_none());
        assert!(uniform_timing(&[]).is_none());
        assert!(timings(0, 0, 0).is_none());
        assert!(timings(0, u32::MAX, u32::MAX).is_none());
    }
}

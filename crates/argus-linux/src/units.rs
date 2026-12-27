use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

/// Display style for byte-denominated capacities and byte transfer rates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByteUnitStyle {
    /// Binary 1024 base with traditional symbols (1 MB = 1024 KB).
    #[default]
    Traditional,
    /// Binary 1024 base with IEC symbols (1 MiB = 1024 KiB).
    Binary,
    /// Decimal 1000 base with SI symbols (1 MB = 1000 KB).
    Decimal,
}

impl ByteUnitStyle {
    pub const ALL: [Self; 3] = [Self::Traditional, Self::Binary, Self::Decimal];

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Traditional => 0,
            Self::Binary => 1,
            Self::Decimal => 2,
        }
    }

    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::Binary,
            2 => Self::Decimal,
            _ => Self::Traditional,
        }
    }

    pub const fn base(self) -> f64 {
        match self {
            Self::Traditional | Self::Binary => 1024.0,
            Self::Decimal => 1000.0,
        }
    }

    /// Returns the unit symbol for `base^power` bytes (0 = B .. 6 = EB/EiB).
    pub const fn unit_symbol(self, power: usize) -> &'static str {
        match self {
            Self::Binary => match power {
                0 => "B",
                1 => "KiB",
                2 => "MiB",
                3 => "GiB",
                4 => "TiB",
                5 => "PiB",
                _ => "EiB",
            },
            Self::Traditional | Self::Decimal => match power {
                0 => "B",
                1 => "KB",
                2 => "MB",
                3 => "GB",
                4 => "TB",
                5 => "PB",
                _ => "EB",
            },
        }
    }

    /// Returns the rate symbol for `base^power` bytes per second (0 = B/s .. 6 = EB/s).
    pub const fn rate_symbol(self, power: usize) -> &'static str {
        match self {
            Self::Binary => match power {
                0 => "B/s",
                1 => "KiB/s",
                2 => "MiB/s",
                3 => "GiB/s",
                4 => "TiB/s",
                5 => "PiB/s",
                _ => "EiB/s",
            },
            Self::Traditional | Self::Decimal => match power {
                0 => "B/s",
                1 => "KB/s",
                2 => "MB/s",
                3 => "GB/s",
                4 => "TB/s",
                5 => "PB/s",
                _ => "EB/s",
            },
        }
    }

    /// Returns the single-character compact unit suffix used in compact taskbar items.
    pub const fn compact_symbol(self, power: usize) -> &'static str {
        match power {
            0 => "B",
            1 => "K",
            2 => "M",
            3 => "G",
            4 => "T",
            5 => "P",
            _ => "E",
        }
    }

    pub const fn kb_symbol(self) -> &'static str {
        self.unit_symbol(1)
    }

    pub const fn mb_symbol(self) -> &'static str {
        self.unit_symbol(2)
    }

    pub const fn gb_symbol(self) -> &'static str {
        self.unit_symbol(3)
    }
}

/// Primary unit for displaying network throughput rates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkSpeedUnit {
    #[default]
    BytesPerSecond,
    BitsPerSecond,
}

impl NetworkSpeedUnit {
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::BytesPerSecond => 0,
            Self::BitsPerSecond => 1,
        }
    }

    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::BitsPerSecond,
            _ => Self::BytesPerSecond,
        }
    }
}

static BYTE_UNIT: AtomicU8 = AtomicU8::new(ByteUnitStyle::Traditional.as_u8());
static NETWORK_SPEED_UNIT: AtomicU8 = AtomicU8::new(NetworkSpeedUnit::BytesPerSecond.as_u8());

pub fn sync(byte: ByteUnitStyle, network: NetworkSpeedUnit) {
    BYTE_UNIT.store(byte.as_u8(), Ordering::Release);
    NETWORK_SPEED_UNIT.store(network.as_u8(), Ordering::Release);
}

pub fn byte_unit() -> ByteUnitStyle {
    ByteUnitStyle::from_u8(BYTE_UNIT.load(Ordering::Acquire))
}

pub fn network_speed_unit() -> NetworkSpeedUnit {
    NetworkSpeedUnit::from_u8(NETWORK_SPEED_UNIT.load(Ordering::Acquire))
}

/// Formats a byte count using the active byte unit style (e.g. `682 KB`, `5.2 MB`, `2.0 GB`).
pub fn format_bytes(bytes: f64) -> String {
    format_bytes_with(bytes, byte_unit())
}

pub fn format_bytes_with(bytes: f64, style: ByteUnitStyle) -> String {
    if !bytes.is_finite() || bytes <= 0.0 {
        return "0 B".into();
    }
    let base = style.base();
    let k = base;
    let m = base * base;
    let g = m * base;
    let t = g * base;

    if bytes < k {
        let rounded = bytes.round();
        if rounded >= k {
            return format!("1.0 {}", style.unit_symbol(1));
        }
        return format!("{rounded:.0} B");
    }
    if bytes < m {
        let val = bytes / k;
        if val < 10.0 {
            let r = (val * 10.0).round() / 10.0;
            if r < base {
                return format!("{r:.1} {}", style.unit_symbol(1));
            }
        } else {
            let r = val.round();
            if r < base {
                return format!("{r:.0} {}", style.unit_symbol(1));
            }
        }
        return format!("1.0 {}", style.unit_symbol(2));
    }
    if bytes < g {
        let val = bytes / m;
        let r = (val * 10.0).round() / 10.0;
        if r < base {
            return format!("{r:.1} {}", style.unit_symbol(2));
        }
        return format!("1.0 {}", style.unit_symbol(3));
    }
    if bytes < t {
        let val = bytes / g;
        let r = (val * 10.0).round() / 10.0;
        if r < base {
            return format!("{r:.1} {}", style.unit_symbol(3));
        }
        return format!("1.00 {}", style.unit_symbol(4));
    }
    format!("{:.2} {}", bytes / t, style.unit_symbol(4))
}

/// Formats a KiB-based memory capacity using the active byte unit style.
pub fn format_kib(kib: u64) -> String {
    format_kib_with(kib, byte_unit())
}

pub fn format_kib_with(kib: u64, style: ByteUnitStyle) -> String {
    if kib == 0 {
        return format!("0 {}", style.mb_symbol());
    }
    let bytes = kib as f64 * 1024.0;
    let base = style.base();
    let m = base * base;
    let g = m * base;
    if bytes < m {
        let val = (bytes / base).round();
        if val >= base {
            format!("1.0 {}", style.mb_symbol())
        } else {
            format!("{val:.0} {}", style.kb_symbol())
        }
    } else if bytes < g {
        let val = ((bytes / m) * 10.0).round() / 10.0;
        if val >= base {
            format!("1.0 {}", style.gb_symbol())
        } else {
            format!("{val:.1} {}", style.mb_symbol())
        }
    } else {
        format!("{:.1} {}", bytes / g, style.gb_symbol())
    }
}

/// Formats a KiB value in gigabytes (or gibibytes) with 1 decimal place.
pub fn format_kib_gb(kib: u64) -> String {
    format_bytes_gb_with(kib as f64 * 1024.0, byte_unit())
}

pub fn format_bytes_gb_with(bytes: f64, style: ByteUnitStyle) -> String {
    let base = style.base();
    let g = base * base * base;
    format!("{:.1} {}", bytes / g, style.gb_symbol())
}

/// Converts a byte count into gigabytes (or gibibytes) according to the active style.
pub fn bytes_to_gb(bytes: f64) -> f64 {
    let base = byte_unit().base();
    bytes / (base * base * base)
}

/// Formats a byte count as a 1-decimal GB/GiB numeric string (no unit suffix).
pub fn format_bytes_gb_number(bytes: u64) -> String {
    format!("{:.1}", bytes_to_gb(bytes as f64))
}

/// Formats a KiB value in megabytes (or mebibytes) with 1 decimal place.
pub fn format_kib_mb(kib: u64) -> String {
    format_kib_mb_with(kib, byte_unit())
}

pub fn format_kib_mb_with(kib: u64, style: ByteUnitStyle) -> String {
    let bytes = kib as f64 * 1024.0;
    let base = style.base();
    format!("{:.1} {}", bytes / (base * base), style.mb_symbol())
}

/// Formats a KiB memory value with adaptive precision (used in hover cards and summaries).
pub fn format_kib_detailed(kib: u64) -> String {
    format_kib_detailed_with(kib, byte_unit())
}

pub fn format_kib_detailed_with(kib: u64, style: ByteUnitStyle) -> String {
    let bytes = kib as f64 * 1024.0;
    let base = style.base();
    let m = base * base;
    let g = m * base;
    if bytes >= g {
        let gb = bytes / g;
        if gb >= 10.0 {
            format!("{gb:.1} {}", style.gb_symbol())
        } else {
            format!("{gb:.2} {}", style.gb_symbol())
        }
    } else if bytes >= m {
        format!("{:.1} {}", bytes / m, style.mb_symbol())
    } else {
        format!("{:.0} {}", bytes / base, style.kb_symbol())
    }
}

/// Formats a byte transfer rate according to the active byte unit style:
/// e.g. `"0 KB/s"`, `"25 KB/s"`, `"119.2 MB/s"`, `"1.25 GB/s"`.
pub fn format_byte_rate(bytes_per_sec: f64) -> String {
    format_byte_rate_with(bytes_per_sec, byte_unit())
}

pub fn format_byte_rate_with(bytes_per_sec: f64, style: ByteUnitStyle) -> String {
    let base = style.base();
    let k = base;
    let m = k * base;
    let g = m * base;
    let t = g * base;
    if !bytes_per_sec.is_finite() || bytes_per_sec < 1.0 {
        return format!("0 {}", style.rate_symbol(1));
    }
    if bytes_per_sec < m && (bytes_per_sec / k).round() < base {
        format!(
            "{} {}",
            (bytes_per_sec / k).round().max(1.0),
            style.rate_symbol(1)
        )
    } else if bytes_per_sec < g && ((bytes_per_sec / m) * 10.0).round() / 10.0 < base {
        format!("{:.1} {}", bytes_per_sec / m, style.rate_symbol(2))
    } else if bytes_per_sec < t && ((bytes_per_sec / g) * 100.0).round() / 100.0 < base {
        format!("{:.2} {}", bytes_per_sec / g, style.rate_symbol(3))
    } else {
        format!("{:.2} {}", bytes_per_sec / t, style.rate_symbol(4))
    }
}

/// Formats a byte transfer rate for compact/table columns (returns `"0"` for zero, `B/s` below 1 unit).
pub fn format_table_byte_rate(value: Option<f64>) -> String {
    format_table_byte_rate_with(value, byte_unit())
}

pub fn format_table_byte_rate_with(value: Option<f64>, style: ByteUnitStyle) -> String {
    let Some(v) = value else {
        return "—".into();
    };
    if !v.is_finite() || v <= 0.0 {
        return "0".into();
    }
    let base = style.base();
    let m = base * base;
    let g = m * base;
    if v >= g {
        format!("{:.2} {}", v / g, style.rate_symbol(3))
    } else if v >= m {
        format!("{:.1} {}", v / m, style.rate_symbol(2))
    } else if v < base {
        format!("{v:.0} {}", style.rate_symbol(0))
    } else {
        format!("{:.0} {}", v / base, style.rate_symbol(1))
    }
}

/// Formats a decimal bit transfer rate (always base 1000):
/// e.g. `"0 Kbps"`, `"202 Kbps"`, `"4.97 Mbps"`, `"1.25 Gbps"`.
pub fn format_bit_rate(bytes_per_sec: f64) -> String {
    let bits = bytes_per_sec * 8.0;
    if !bits.is_finite() || bits < 1.0 {
        "0 Kbps".into()
    } else if bits < 1e6 {
        format!("{:.*} Kbps", if bits < 1e4 { 1 } else { 0 }, bits / 1e3)
    } else if bits < 1e9 {
        format!("{:.*} Mbps", if bits < 1e7 { 2 } else { 1 }, bits / 1e6)
    } else {
        format!("{:.2} Gbps", bits / 1e9)
    }
}

/// Formats a network rate in the currently active primary network speed unit.
pub fn format_network_rate(bytes_per_sec: f64) -> String {
    format_network_rate_with(bytes_per_sec, byte_unit(), network_speed_unit())
}

pub fn format_network_rate_with(
    bytes_per_sec: f64,
    byte_style: ByteUnitStyle,
    net_unit: NetworkSpeedUnit,
) -> String {
    match net_unit {
        NetworkSpeedUnit::BytesPerSecond => format_byte_rate_with(bytes_per_sec, byte_style),
        NetworkSpeedUnit::BitsPerSecond => format_bit_rate(bytes_per_sec),
    }
}

/// Returns `(primary, secondary)` formatted network rates for dual-unit displays.
pub fn format_network_rate_pair(bytes_per_sec: f64) -> (String, String) {
    format_network_rate_pair_with(bytes_per_sec, byte_unit(), network_speed_unit())
}

pub fn format_network_rate_pair_with(
    bytes_per_sec: f64,
    byte_style: ByteUnitStyle,
    net_unit: NetworkSpeedUnit,
) -> (String, String) {
    let bytes_text = format_byte_rate_with(bytes_per_sec, byte_style);
    let bits_text = format_bit_rate(bytes_per_sec);
    match net_unit {
        NetworkSpeedUnit::BytesPerSecond => (bytes_text, bits_text),
        NetworkSpeedUnit::BitsPerSecond => (bits_text, bytes_text),
    }
}

/// Computes the network chart Y-axis ceiling in bytes/sec along with its formatted label.
pub fn network_scale_ceiling(peak_bytes_per_sec: f64) -> (f64, String) {
    network_scale_ceiling_with(peak_bytes_per_sec, byte_unit(), network_speed_unit())
}

pub fn network_scale_ceiling_with(
    peak_bytes_per_sec: f64,
    byte_style: ByteUnitStyle,
    net_unit: NetworkSpeedUnit,
) -> (f64, String) {
    let peak = if peak_bytes_per_sec.is_finite() {
        peak_bytes_per_sec.max(0.0)
    } else {
        0.0
    };
    match net_unit {
        NetworkSpeedUnit::BytesPerSecond => {
            let base = byte_style.base();
            let mut size = base;
            for power in 1..=6 {
                let symbol = byte_style.rate_symbol(power);
                let steps: &[f64] = if power == 1 {
                    &[100.0, 500.0]
                } else {
                    &[1.0, 5.0, 10.0, 50.0, 100.0, 500.0]
                };
                for &step in steps {
                    let top = step * size;
                    if peak <= top {
                        return (top, format!("{step:.0} {symbol}"));
                    }
                }
                size *= base;
            }
            let e = base.powi(6);
            let top = (peak / e).ceil().max(1.0) * e;
            (top, format!("{:.0} {}", top / e, byte_style.rate_symbol(6)))
        }
        NetworkSpeedUnit::BitsPerSecond => {
            const UNITS: [(f64, &str); 5] = [
                (1e3, "Kbps"),
                (1e6, "Mbps"),
                (1e9, "Gbps"),
                (1e12, "Tbps"),
                (1e15, "Pbps"),
            ];
            let peak_bits = peak * 8.0;
            for (index, (size, symbol)) in UNITS.into_iter().enumerate() {
                let steps: &[f64] = if index == 0 {
                    &[100.0, 500.0]
                } else {
                    &[1.0, 5.0, 10.0, 50.0, 100.0, 500.0]
                };
                for &step in steps {
                    let top_bits = step * size;
                    if peak_bits <= top_bits {
                        return (top_bits / 8.0, format!("{step:.0} {symbol}"));
                    }
                }
            }
            let top_bits = (peak_bits / 1e15).ceil().max(1.0) * 1e15;
            (top_bits / 8.0, format!("{:.0} Pbps", top_bits / 1e15))
        }
    }
}

/// Formats a space quota option given in megabytes/mebibytes (e.g. `100 MB`, `2.0 GB`).
pub fn format_quota_mb(mb: u64) -> String {
    format_quota_mb_with(mb, byte_unit())
}

pub fn format_quota_mb_with(mb: u64, style: ByteUnitStyle) -> String {
    if mb >= 1024 && mb.is_multiple_of(1024) {
        let gb = mb / 1024;
        if gb >= 10 {
            format!("{gb} {}", style.gb_symbol())
        } else {
            format!("{gb}.0 {}", style.gb_symbol())
        }
    } else if mb >= 1000 && style == ByteUnitStyle::Decimal && mb.is_multiple_of(1000) {
        let gb = mb / 1000;
        if gb >= 10 {
            format!("{gb} {}", style.gb_symbol())
        } else {
            format!("{gb}.0 {}", style.gb_symbol())
        }
    } else {
        format!("{mb} {}", style.mb_symbol())
    }
}

/// Formats a duration in milliseconds as concise seconds (`0.5`, `1`, `2`, `5`).
pub fn format_interval_seconds(ms: u64) -> String {
    if ms.is_multiple_of(1000) {
        (ms / 1000).to_string()
    } else {
        let s = ms as f64 / 1000.0;
        format!("{s:.1}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_styles_format_capacities_correctly() {
        assert_eq!(format_bytes_with(0.0, ByteUnitStyle::Traditional), "0 B");
        assert_eq!(
            format_bytes_with(682.0 * 1024.0, ByteUnitStyle::Traditional),
            "682 KB"
        );
        assert_eq!(
            format_bytes_with(682.0 * 1024.0, ByteUnitStyle::Binary),
            "682 KiB"
        );
        assert_eq!(
            format_bytes_with(682.0 * 1000.0, ByteUnitStyle::Decimal),
            "682 KB"
        );
        assert_eq!(
            format_bytes_with(5.2 * 1024.0 * 1024.0, ByteUnitStyle::Traditional),
            "5.2 MB"
        );
        assert_eq!(
            format_bytes_with(5.2 * 1024.0 * 1024.0, ByteUnitStyle::Binary),
            "5.2 MiB"
        );
        assert_eq!(
            format_bytes_with(2.0 * 1024.0 * 1024.0 * 1024.0, ByteUnitStyle::Traditional),
            "2.0 GB"
        );
        assert_eq!(
            format_bytes_with(2.0 * 1000.0 * 1000.0 * 1000.0, ByteUnitStyle::Decimal),
            "2.0 GB"
        );
    }

    #[test]
    fn byte_rate_and_bit_rate_respect_style_and_decimal_bits() {
        assert_eq!(
            format_byte_rate_with(125_000_000.0, ByteUnitStyle::Traditional),
            "119.2 MB/s"
        );
        assert_eq!(
            format_byte_rate_with(125_000_000.0, ByteUnitStyle::Binary),
            "119.2 MiB/s"
        );
        assert_eq!(
            format_byte_rate_with(125_000_000.0, ByteUnitStyle::Decimal),
            "125.0 MB/s"
        );
        assert_eq!(format_bit_rate(125_000_000.0), "1.00 Gbps");

        let (primary, secondary) = format_network_rate_pair_with(
            125_000_000.0,
            ByteUnitStyle::Traditional,
            NetworkSpeedUnit::BitsPerSecond,
        );
        assert_eq!(primary, "1.00 Gbps");
        assert_eq!(secondary, "119.2 MB/s");
    }

    #[test]
    fn network_scale_ceiling_supports_both_units() {
        let (cap_b, lbl_b) = network_scale_ceiling_with(
            600.0 * 1024.0,
            ByteUnitStyle::Traditional,
            NetworkSpeedUnit::BytesPerSecond,
        );
        assert_eq!(lbl_b, "1 MB/s");
        assert!((cap_b - 1024.0 * 1024.0).abs() < 1e-6);

        let (cap_iec, lbl_iec) = network_scale_ceiling_with(
            600.0 * 1024.0,
            ByteUnitStyle::Binary,
            NetworkSpeedUnit::BytesPerSecond,
        );
        assert_eq!(lbl_iec, "1 MiB/s");
        assert!((cap_iec - 1024.0 * 1024.0).abs() < 1e-6);

        let (cap_bits, lbl_bits) = network_scale_ceiling_with(
            200_000.0,
            ByteUnitStyle::Traditional,
            NetworkSpeedUnit::BitsPerSecond,
        );
        // 200,000 B/s = 1.6 Mbps -> ceiling 5 Mbps = 625,000 B/s
        assert_eq!(lbl_bits, "5 Mbps");
        assert!((cap_bits - 625_000.0).abs() < 1e-6);
    }

    #[test]
    fn format_interval_seconds_handles_subsecond_and_integer() {
        assert_eq!(format_interval_seconds(500), "0.5");
        assert_eq!(format_interval_seconds(1000), "1");
        assert_eq!(format_interval_seconds(2000), "2");
        assert_eq!(format_interval_seconds(5000), "5");
    }
}

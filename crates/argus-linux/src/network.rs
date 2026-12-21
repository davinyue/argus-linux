use std::{
    collections::HashMap,
    fs,
    net::{Ipv4Addr, Ipv6Addr},
    path::Path,
    process::Command,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const ADDRESS_REFRESH: Duration = Duration::from_secs(10);
const WIFI_SPEED_REFRESH: Duration = Duration::from_secs(5);
const ARPHRD_ETHER: u32 = 1;
const ARPHRD_LOOPBACK: u32 = 772;
const IFF_UP: u32 = 0x1;
const IFF_LOOPBACK: u32 = 0x8;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub rx: Option<f64>,
    pub tx: Option<f64>,
}

#[derive(Default, Clone, Debug)]
pub struct Adapter {
    pub name: String,
    pub ifindex: u32,
    pub model: String,
    /// `ethernet` | `wifi` | `virtual` | `other`
    pub kind: &'static str,
    pub receive_link_speed: u64,
    pub transmit_link_speed: u64,
    pub mac: Option<String>,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub point: Point,
    counters: Option<[u64; 2]>,
}

impl Adapter {
    pub fn link_speed(&self) -> u64 {
        self.receive_link_speed.max(self.transmit_link_speed)
    }

    pub fn collect(old: &[Self], net_dev: &str, seconds: f64) -> Vec<Self> {
        let stats = parse_proc_net_dev(net_dev);
        let prev: HashMap<&str, &Self> = old.iter().map(|a| (a.name.as_str(), a)).collect();

        let mut raw = Vec::new();
        for entry in fs::read_dir("/sys/class/net")
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let arphrd = read_text(path.join("type")).parse::<u32>().unwrap_or(0);
            let flags = parse_hex(&read_text(path.join("flags")));
            if name == "lo" || arphrd == ARPHRD_LOOPBACK || (flags & IFF_LOOPBACK) != 0 {
                continue;
            }
            let ifindex = read_text(path.join("ifindex")).parse::<u32>().unwrap_or(0);
            let operstate = read_text(path.join("operstate"));
            let carrier = read_text(path.join("carrier")) == "1";
            let is_hardware = path.join("device").exists();
            let uevent = read_text(path.join("uevent"));
            let is_wifi = is_hardware
                && (path.join("wireless").exists()
                    || path.join("phy80211").exists()
                    || uevent.lines().any(|l| l == "DEVTYPE=wlan"));
            let kind = if !is_hardware {
                "virtual"
            } else if is_wifi {
                "wifi"
            } else if arphrd == ARPHRD_ETHER {
                "ethernet"
            } else {
                "other"
            };
            let counters = stats.get(&name).copied();
            let total_bytes = counters.map_or(0, |[rx, tx]| rx.saturating_add(tx));
            raw.push(RawAdapter {
                name,
                path,
                ifindex,
                operstate,
                flags,
                carrier,
                is_hardware,
                kind,
                counters,
                total_bytes,
            });
        }
        raw.sort_by(|a, b| a.name.cmp(&b.name));

        let topology: Vec<(String, u32, String)> = raw
            .iter()
            .map(|r| (r.name.clone(), r.ifindex, r.operstate.clone()))
            .collect();
        let addresses = cached_addresses(&topology);

        let is_up = |r: &RawAdapter| -> bool {
            if r.operstate == "up" {
                return true;
            }
            if r.operstate == "unknown" && (r.flags & IFF_UP) != 0 {
                let has_ip = addresses
                    .get(&r.name)
                    .is_some_and(|(v4, v6)| !v4.is_empty() || !v6.is_empty());
                return r.carrier || has_ip || r.total_bytes > 0;
            }
            false
        };

        let mut chosen: Vec<&RawAdapter> = raw
            .iter()
            .filter(|r| is_up(r) && (r.is_hardware || r.total_bytes > 0))
            .collect();
        if chosen.is_empty() {
            chosen = raw.iter().filter(|r| r.is_hardware).collect();
        }

        let wifi_to_probe: Vec<String> = chosen
            .iter()
            .filter(|r| r.kind == "wifi" && is_up(r) && read_sysfs_speed(&r.path) == 0)
            .map(|r| r.name.clone())
            .collect();
        let wifi_speeds = if wifi_to_probe.is_empty() {
            HashMap::new()
        } else {
            cached_wifi_speeds(&wifi_to_probe)
        };

        let mut adapters = Vec::with_capacity(chosen.len());
        for r in chosen {
            let point = prev
                .get(r.name.as_str())
                .filter(|before| before.ifindex == r.ifindex)
                .and_then(|before| rate_delta(r.counters?, before.counters?, seconds))
                .unwrap_or_default();

            let sysfs_speed = read_sysfs_speed(&r.path);
            let (receive_link_speed, transmit_link_speed) = if sysfs_speed > 0 {
                (sysfs_speed, sysfs_speed)
            } else if let Some(&(rx, tx)) = wifi_speeds.get(&r.name) {
                (rx, tx)
            } else {
                (0, 0)
            };

            let model = prev
                .get(r.name.as_str())
                .filter(|before| before.ifindex == r.ifindex && !before.model.is_empty())
                .map(|before| before.model.clone())
                .unwrap_or_else(|| read_model(&r.path, r.ifindex, &r.name));

            let mac = format_mac(&read_text(r.path.join("address")));
            let (ipv4, ipv6) = addresses.get(&r.name).cloned().unwrap_or_default();

            adapters.push(Adapter {
                name: r.name.clone(),
                ifindex: r.ifindex,
                model,
                kind: r.kind,
                receive_link_speed,
                transmit_link_speed,
                mac,
                ipv4,
                ipv6,
                point,
                counters: r.counters,
            });
        }

        // Physical adapters first, faster link first, then interface name.
        adapters.sort_by(|a, b| {
            (a.kind == "virtual")
                .cmp(&(b.kind == "virtual"))
                .then_with(|| b.link_speed().cmp(&a.link_speed()))
                .then_with(|| a.name.cmp(&b.name))
        });
        adapters
    }
}

struct RawAdapter {
    name: String,
    path: std::path::PathBuf,
    ifindex: u32,
    operstate: String,
    flags: u32,
    carrier: bool,
    is_hardware: bool,
    kind: &'static str,
    counters: Option<[u64; 2]>,
    total_bytes: u64,
}

#[derive(Default)]
struct NetCache {
    addresses_at: Option<Instant>,
    topology: Vec<(String, u32, String)>,
    addresses: HashMap<String, (Vec<String>, Vec<String>)>,
    wifi_at: Option<Instant>,
    wifi_names: Vec<String>,
    wifi_speeds: HashMap<String, (u64, u64)>,
}

fn cache() -> &'static Mutex<NetCache> {
    static CACHE: OnceLock<Mutex<NetCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(NetCache::default()))
}

fn cached_addresses(
    topology: &[(String, u32, String)],
) -> HashMap<String, (Vec<String>, Vec<String>)> {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    let stale = guard
        .addresses_at
        .is_none_or(|t| t.elapsed() >= ADDRESS_REFRESH)
        || guard.topology != topology;
    if stale {
        guard.addresses = query_addresses();
        guard.addresses_at = Some(Instant::now());
        guard.topology = topology.to_vec();
    }
    guard.addresses.clone()
}

fn cached_wifi_speeds(names: &[String]) -> HashMap<String, (u64, u64)> {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    let stale = guard
        .wifi_at
        .is_none_or(|t| t.elapsed() >= WIFI_SPEED_REFRESH)
        || guard.wifi_names != names;
    if stale {
        let mut out = HashMap::new();
        for name in names {
            if let Some(pair) = query_wifi_link_speed(name) {
                out.insert(name.clone(), pair);
            }
        }
        guard.wifi_speeds = out;
        guard.wifi_at = Some(Instant::now());
        guard.wifi_names = names.to_vec();
    }
    guard.wifi_speeds.clone()
}

fn read_text(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn parse_hex(input: &str) -> u32 {
    let hex = input
        .trim()
        .strip_prefix("0x")
        .or_else(|| input.trim().strip_prefix("0X"))
        .unwrap_or(input.trim());
    u32::from_str_radix(hex, 16).unwrap_or(0)
}

fn read_sysfs_speed(path: &Path) -> u64 {
    read_text(path.join("speed"))
        .parse::<i64>()
        .ok()
        .filter(|&mbps| mbps > 0)
        .map(|mbps| mbps as u64 * 1_000_000)
        .unwrap_or(0)
}

fn udev_prop(data: &str, key: &str) -> String {
    data.lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn read_model(path: &Path, ifindex: u32, name: &str) -> String {
    let udev = if ifindex > 0 {
        read_text(format!("/run/udev/data/n{ifindex}"))
    } else {
        String::new()
    };
    let mut vendor = udev_prop(&udev, "E:ID_VENDOR_FROM_DATABASE=");
    if vendor.is_empty() {
        vendor = udev_prop(&udev, "E:ID_VENDOR=").replace('_', " ");
    }
    let mut model = udev_prop(&udev, "E:ID_MODEL_FROM_DATABASE=");
    if model.is_empty() {
        model = udev_prop(&udev, "E:ID_MODEL=").replace('_', " ");
    }
    if model.is_empty()
        && let Ok(dev) = path.join("device").canonicalize()
        && let Some(usb) = dev.ancestors().find(|d| d.join("idVendor").exists())
    {
        let product = read_text(usb.join("product"));
        if !product.is_empty() {
            model = product;
        }
        if vendor.is_empty() {
            vendor = read_text(usb.join("manufacturer"));
        }
    }
    let driver = udev_prop(&udev, "E:ID_NET_DRIVER=");
    format_model(&vendor, &model, &driver, name)
}

pub fn format_model(vendor: &str, model: &str, driver: &str, fallback: &str) -> String {
    let model = model.trim();
    if !model.is_empty() {
        let short = clean_vendor(vendor);
        if !short.is_empty()
            && !model
                .to_ascii_lowercase()
                .contains(&short.to_ascii_lowercase())
        {
            return format!("{short} {model}");
        }
        return model.to_owned();
    }
    let driver = driver.trim();
    if !driver.is_empty() {
        return driver.to_owned();
    }
    fallback.to_owned()
}

fn clean_vendor(vendor: &str) -> String {
    let mut s = vendor.trim().to_owned();
    const SUFFIXES: [&str; 12] = [
        " and subsidiaries",
        " Semiconductor Co., Ltd.",
        " Electronics Co., Ltd.",
        " Technology Co., Ltd.",
        " Technologies Co., Ltd.",
        " Co., Ltd.",
        " Electronics Corp.",
        " Corporation",
        " Semiconductor",
        " Corp.",
        ", Inc.",
        " Inc.",
    ];
    loop {
        let trimmed = s.trim_end_matches([',', ' ']);
        let next = SUFFIXES
            .iter()
            .find_map(|suffix| trimmed.strip_suffix(suffix));
        match next {
            Some(prefix) => s = prefix.trim_end_matches([',', ' ']).to_owned(),
            None => {
                s = trimmed.to_owned();
                break;
            }
        }
    }
    s
}

pub fn format_mac(raw: &str) -> Option<String> {
    let parts: Vec<&str> = raw
        .trim()
        .split(|c| c == ':' || c == '-')
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 6 {
        return None;
    }
    let mut bytes = [0u8; 6];
    for (dst, part) in bytes.iter_mut().zip(parts) {
        if part.len() != 2 {
            return None;
        }
        *dst = u8::from_str_radix(part, 16).ok()?;
    }
    if bytes.iter().all(|&b| b == 0) {
        return None;
    }
    Some(
        bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join("-"),
    )
}

pub fn parse_proc_net_dev(input: &str) -> HashMap<String, [u64; 2]> {
    let mut out = HashMap::new();
    for line in input.lines() {
        let Some((key, row)) = line.split_once(':') else {
            continue;
        };
        let mut values = row.split_whitespace();
        let Some(rx) = values.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        let Some(tx) = values.nth(7).and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        out.insert(key.trim().to_owned(), [rx, tx]);
    }
    out
}

fn rate_delta(now: [u64; 2], old: [u64; 2], seconds: f64) -> Option<Point> {
    if !seconds.is_finite() || seconds <= 0. {
        return None;
    }
    Some(Point {
        rx: now[0].checked_sub(old[0]).map(|d| d as f64 / seconds),
        tx: now[1].checked_sub(old[1]).map(|d| d as f64 / seconds),
    })
}

fn query_addresses() -> HashMap<String, (Vec<String>, Vec<String>)> {
    for program in ["ip", "/usr/bin/ip", "/usr/sbin/ip", "/sbin/ip"] {
        if let Ok(output) = Command::new(program).args(["-j", "addr"]).output()
            && output.status.success()
        {
            return parse_ip_json(&String::from_utf8_lossy(&output.stdout));
        }
    }
    parse_proc_if_inet6(&read_text("/proc/net/if_inet6"))
}

fn is_link_local_v6(ip: Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xffc0) == 0xfe80
}

pub fn parse_ip_json(input: &str) -> HashMap<String, (Vec<String>, Vec<String>)> {
    let mut map: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
    let Ok(serde_json::Value::Array(ifaces)) = serde_json::from_str(input) else {
        return map;
    };
    for iface in ifaces {
        let Some(name) = iface.get("ifname").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(addrs) = iface.get("addr_info").and_then(serde_json::Value::as_array) else {
            continue;
        };
        let (mut v4, mut v6) = (Vec::new(), Vec::new());
        for addr in addrs {
            let family = addr
                .get("family")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let scope = addr
                .get("scope")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            let Some(local) = addr.get("local").and_then(serde_json::Value::as_str) else {
                continue;
            };
            if scope == "host" {
                continue;
            }
            match family {
                "inet" => {
                    if let Ok(ip) = local.parse::<Ipv4Addr>()
                        && !ip.is_loopback()
                    {
                        let s = ip.to_string();
                        if !v4.contains(&s) {
                            v4.push(s);
                        }
                    }
                }
                "inet6" => {
                    if scope != "link"
                        && let Ok(ip) = local.parse::<Ipv6Addr>()
                        && !ip.is_loopback()
                        && !is_link_local_v6(ip)
                    {
                        let s = ip.to_string();
                        if !v6.contains(&s) {
                            v6.push(s);
                        }
                    }
                }
                _ => {}
            }
        }
        map.insert(name.to_owned(), (v4, v6));
    }
    map
}

pub fn parse_proc_if_inet6(input: &str) -> HashMap<String, (Vec<String>, Vec<String>)> {
    let mut map: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
    for line in input.lines() {
        let mut fields = line.split_whitespace();
        let Some(hex) = fields.next() else {
            continue;
        };
        let Some(name) = fields.nth(4) else {
            continue;
        };
        if hex.len() != 32 {
            continue;
        }
        let mut octets = [0u8; 16];
        let mut valid = true;
        for (i, slot) in octets.iter_mut().enumerate() {
            match u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16) {
                Ok(b) => *slot = b,
                Err(_) => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid {
            continue;
        }
        let ip = Ipv6Addr::from(octets);
        if !ip.is_loopback() && !is_link_local_v6(ip) {
            let entry = map.entry(name.to_owned()).or_default();
            let s = ip.to_string();
            if !entry.1.contains(&s) {
                entry.1.push(s);
            }
        }
    }
    map
}

fn query_wifi_link_speed(ifname: &str) -> Option<(u64, u64)> {
    for program in ["iw", "/usr/sbin/iw", "/usr/bin/iw", "/sbin/iw"] {
        if let Ok(output) = Command::new(program).args(["dev", ifname, "link"]).output()
            && output.status.success()
        {
            return parse_iw_link(&String::from_utf8_lossy(&output.stdout));
        }
    }
    None
}

pub fn parse_iw_link(input: &str) -> Option<(u64, u64)> {
    let mut rx = 0u64;
    let mut tx = 0u64;
    for line in input.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("rx bitrate:") {
            rx = parse_iw_bitrate(rest).unwrap_or(rx);
        } else if let Some(rest) = trimmed.strip_prefix("tx bitrate:") {
            tx = parse_iw_bitrate(rest).unwrap_or(tx);
        }
    }
    (rx > 0 || tx > 0).then_some((rx, tx))
}

fn parse_iw_bitrate(rest: &str) -> Option<u64> {
    let mut parts = rest.split_whitespace();
    let value: f64 = parts.next()?.parse().ok()?;
    let unit = parts.next().unwrap_or_default();
    let scale = match unit {
        "GBit/s" => 1e9,
        "MBit/s" => 1e6,
        "kBit/s" | "KBit/s" => 1e3,
        "Bit/s" => 1.,
        _ => return None,
    };
    if !value.is_finite() || value <= 0. {
        return None;
    }
    Some((value * scale).round() as u64)
}

/// Byte rate in binary 1024-based traditional symbols: "0 KB/s", "25 KB/s", "119.2 MB/s".
pub fn byte_rate(bytes: f64) -> String {
    const KIB: f64 = 1024.;
    const MIB: f64 = 1024. * 1024.;
    const GIB: f64 = 1024. * 1024. * 1024.;
    const TIB: f64 = 1024. * 1024. * 1024. * 1024.;
    if !bytes.is_finite() || bytes < 1. {
        return "0 KB/s".into();
    }
    if bytes < MIB && (bytes / KIB).round() < 1024. {
        format!("{} KB/s", (bytes / KIB).round().max(1.))
    } else if bytes < GIB && ((bytes / MIB) * 10.).round() / 10. < 1024. {
        format!("{:.1} MB/s", bytes / MIB)
    } else if bytes < TIB && ((bytes / GIB) * 100.).round() / 100. < 1024. {
        format!("{:.2} GB/s", bytes / GIB)
    } else {
        format!("{:.2} TB/s", bytes / TIB)
    }
}

/// Bit rate in decimal symbols: "0 Kbps", "202 Kbps", "4.97 Mbps", "1.25 Gbps".
pub fn bit_rate(bytes: f64) -> String {
    let bits = bytes * 8.;
    if !bits.is_finite() || bits < 1. {
        "0 Kbps".into()
    } else if bits < 1e6 {
        format!("{:.*} Kbps", if bits < 1e4 { 1 } else { 0 }, bits / 1e3)
    } else if bits < 1e9 {
        format!("{:.*} Mbps", if bits < 1e7 { 2 } else { 1 }, bits / 1e6)
    } else {
        format!("{:.2} Gbps", bits / 1e9)
    }
}

/// Negotiated link speed: "1 Gbps", "2.5 Gbps", "866 Mbps", "1 Tbps".
pub fn link_speed(bits_per_second: u64) -> String {
    let bits = bits_per_second as f64;
    if bits >= 999.95e9 {
        let tbps = format!("{:.1}", bits / 1e12);
        format!("{} Tbps", tbps.trim_end_matches(".0"))
    } else if bits >= 999.5e6 {
        let gbps = format!("{:.1}", bits / 1e9);
        format!("{} Gbps", gbps.trim_end_matches(".0"))
    } else {
        format!("{:.0} Mbps", (bits / 1e6).round())
    }
}

/// Wi-Fi always displays receive and transmit link speeds separately; other links
/// split only when the two directions differ.
pub fn link_speed_per_direction(kind: &str, receive: u64, transmit: u64) -> bool {
    kind == "wifi" || receive != transmit
}

/// Network throughput chart scale ceiling matching `RateScale::Network(false)`:
/// 100 KB/s, 500 KB/s, 1 MB/s, 5 MB/s, 10 MB/s, 50 MB/s, 100 MB/s, 500 MB/s, 1 GB/s...
pub fn scale_ceiling(peak: f64) -> (f64, String) {
    const UNITS: [(f64, &str); 6] = [
        (1024., "KB/s"),
        (1024. * 1024., "MB/s"),
        (1024. * 1024. * 1024., "GB/s"),
        (1024. * 1024. * 1024. * 1024., "TB/s"),
        (1024. * 1024. * 1024. * 1024. * 1024., "PB/s"),
        (1024. * 1024. * 1024. * 1024. * 1024. * 1024., "EB/s"),
    ];
    let peak = if peak.is_finite() { peak.max(0.) } else { 0. };
    for (index, (size, symbol)) in UNITS.into_iter().enumerate() {
        let steps: &[f64] = if index == 0 {
            &[100., 500.]
        } else {
            &[1., 5., 10., 50., 100., 500.]
        };
        for &step in steps {
            let top = step * size;
            if top >= peak {
                return (top, format!("{step:.0} {symbol}"));
            }
        }
    }
    (peak, byte_rate(peak))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_and_link_formats_match_argus_conventions() {
        assert_eq!(byte_rate(0.), "0 KB/s");
        assert_eq!(byte_rate(10.), "1 KB/s");
        assert_eq!(byte_rate(25_250.), "25 KB/s");
        assert_eq!(byte_rate(621_250.), "607 KB/s");
        assert_eq!(byte_rate(1_000_000_000. / 8.), "119.2 MB/s");
        assert_eq!(byte_rate(2_500_000_000. / 8.), "298.0 MB/s");
        assert_eq!(byte_rate(1023.6 * 1024.), "1.0 MB/s");

        assert_eq!(bit_rate(0.), "0 Kbps");
        assert_eq!(bit_rate(25_250.), "202 Kbps");
        assert_eq!(bit_rate(621_250.), "4.97 Mbps");
        assert_eq!(bit_rate(125_000_000.), "1.00 Gbps");

        assert_eq!(link_speed(1_000_000_000), "1 Gbps");
        assert_eq!(link_speed(2_500_000_000), "2.5 Gbps");
        assert_eq!(link_speed(866_700_000), "867 Mbps");
        assert_eq!(link_speed(1_000_000_000_000), "1 Tbps");

        assert!(link_speed_per_direction(
            "wifi",
            1_000_000_000,
            1_000_000_000
        ));
        assert!(link_speed_per_direction(
            "ethernet",
            1_000_000_000,
            500_000_000
        ));
        assert!(!link_speed_per_direction(
            "ethernet",
            1_000_000_000,
            1_000_000_000
        ));
    }

    #[test]
    fn scale_ceiling_steps_through_network_multiples() {
        assert_eq!(scale_ceiling(0.), (100. * 1024., "100 KB/s".into()));
        assert_eq!(
            scale_ceiling(200. * 1024.),
            (500. * 1024., "500 KB/s".into())
        );
        assert_eq!(
            scale_ceiling(600. * 1024.),
            (1024. * 1024., "1 MB/s".into())
        );
        assert_eq!(
            scale_ceiling(2. * 1024. * 1024.),
            (5. * 1024. * 1024., "5 MB/s".into())
        );
        assert_eq!(
            scale_ceiling(6. * 1024. * 1024.),
            (10. * 1024. * 1024., "10 MB/s".into())
        );
    }

    #[test]
    fn mac_and_model_formatting() {
        assert_eq!(
            format_mac("02:00:5e:10:20:30"),
            Some("02-00-5E-10-20-30".into())
        );
        assert_eq!(format_mac("00:00:00:00:00:00"), None);
        assert_eq!(format_mac("invalid"), None);
        assert_eq!(
            format_model(
                "Realtek Semiconductor Co., Ltd.",
                "RTL8125 2.5GbE Controller",
                "r8169",
                "eno1"
            ),
            "Realtek RTL8125 2.5GbE Controller"
        );
        assert_eq!(
            format_model(
                "Intel Corporation",
                "Wi-Fi 6 AX200 (NGW)",
                "iwlwifi",
                "wlp6s0"
            ),
            "Intel Wi-Fi 6 AX200 (NGW)"
        );
        assert_eq!(
            format_model(
                "Realtek Semiconductor Co., Ltd.",
                "Realtek USB GbE Family Controller",
                "r8152",
                "enx00e04c"
            ),
            "Realtek USB GbE Family Controller"
        );
        assert_eq!(format_model("", "", "bridge", "virbr10"), "bridge");
    }

    #[test]
    fn ip_json_filters_loopback_and_link_local_ipv6() {
        let sample = r#"[
            {"ifname":"lo","addr_info":[
                {"family":"inet","local":"127.0.0.1","scope":"host"},
                {"family":"inet6","local":"::1","scope":"host"}
            ]},
            {"ifname":"eno1","addr_info":[
                {"family":"inet","local":"192.0.2.10","scope":"global"},
                {"family":"inet","local":"198.51.100.5","scope":"global"},
                {"family":"inet6","local":"fe80::1","scope":"link"},
                {"family":"inet6","local":"2001:db8::1","scope":"global"},
                {"family":"inet6","local":"fd00::42","scope":"global"}
            ]}
        ]"#;
        let parsed = parse_ip_json(sample);
        assert_eq!(parsed["lo"], (vec![], vec![]));
        assert_eq!(
            parsed["eno1"],
            (
                vec!["192.0.2.10".into(), "198.51.100.5".into()],
                vec!["2001:db8::1".into(), "fd00::42".into()]
            )
        );
    }

    #[test]
    fn proc_if_inet6_and_iw_link_parsing() {
        let inet6 = "\
00000000000000000000000000000001 01 80 10 80       lo
fe800000000000000000000000000001 02 40 20 80     eno1
20010db8000000000000000000000001 02 40 00 80     eno1
";
        let parsed = parse_proc_if_inet6(inet6);
        assert!(!parsed.contains_key("lo"));
        assert_eq!(parsed["eno1"].1, vec!["2001:db8::1".to_owned()]);

        let iw = "\
Connected to 02:00:5e:10:20:31 (on wlp6s0)
\tSSID: Office
\tfreq: 5180.0
\trx bitrate: 1201.0 MBit/s 80MHz HE-MCS 11
\ttx bitrate: 648.5 MBit/s 80MHz HE-MCS 7
";
        assert_eq!(parse_iw_link(iw), Some((1_201_000_000, 648_500_000)));
        assert_eq!(parse_iw_link("Not connected.\n"), None);
    }

    #[test]
    fn rate_delta_handles_counter_resets_and_zero_elapsed() {
        assert_eq!(
            rate_delta([1100, 2200], [100, 200], 2.),
            Some(Point {
                rx: Some(500.),
                tx: Some(1000.)
            })
        );
        assert_eq!(
            rate_delta([50, 500], [100, 200], 1.),
            Some(Point {
                rx: None,
                tx: Some(300.)
            })
        );
        assert_eq!(rate_delta([100, 200], [0, 0], 0.), None);
    }
}

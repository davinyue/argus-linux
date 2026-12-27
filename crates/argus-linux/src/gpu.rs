use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock},
    time::UNIX_EPOCH,
};

pub const VULKAN_VERSION_KEY: &str = "vulkanVersion";
pub const NVML_BOARD_KEY: &str = "nvmlBoard";

#[derive(Default, Clone, Debug)]
pub struct Point {
    pub util: Option<f64>,
    pub engines: BTreeMap<String, f64>,
    pub dedicated_used: Option<u64>,
    pub shared_used: Option<u64>,
    pub board_power: Option<f64>,
    pub average_watts: Option<f64>,
    pub instant_watts: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    pub last_interval: bool,
    pub source: &'static str,
    pub reasons: Vec<&'static str>,
}

#[derive(Default, Clone, Debug)]
pub struct Details {
    pub source: Option<&'static str>,
    pub effective_mhz: Option<f64>,
    pub memory_mv: Option<f64>,
    pub memory_activity: Option<f64>,
    pub read_gbps: Option<f64>,
    pub write_gbps: Option<f64>,
    pub policy: Option<Policy>,
    pub hotspot_c: Option<f64>,
    pub memory_c: Option<f64>,
    pub core_vr_c: Option<f64>,
    pub memory_vr_c: Option<f64>,
    pub soc_vr_c: Option<f64>,
    pub thermal_margin_c: Option<f64>,
    pub fan_percent: Option<f64>,
    pub average_watts: Option<f64>,
    pub instant_watts: Option<f64>,
    pub pcie_gen: Option<u32>,
    pub pcie_lanes: Option<u32>,
    pub pcie_tx_kbps: Option<u64>,
    pub pcie_rx_kbps: Option<u64>,
    pub pcie_replays: Option<u64>,
}

#[allow(dead_code)]
impl Details {
    pub fn has_any(&self, board_power: Option<f64>) -> bool {
        self.effective_mhz.is_some()
            || self.memory_mv.is_some()
            || self.memory_activity.is_some()
            || self.read_gbps.is_some()
            || self.write_gbps.is_some()
            || self.policy.is_some()
            || self.hotspot_c.is_some()
            || self.memory_c.is_some()
            || self.core_vr_c.is_some()
            || self.memory_vr_c.is_some()
            || self.soc_vr_c.is_some()
            || self.thermal_margin_c.is_some()
            || self.fan_percent.is_some()
            || board_power.is_some()
            || self.average_watts.is_some()
            || self.instant_watts.is_some()
            || self.pcie_gen.is_some()
            || self.pcie_lanes.is_some()
            || self.pcie_tx_kbps.is_some()
            || self.pcie_rx_kbps.is_some()
            || self.pcie_replays.is_some()
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum UtilSource {
    #[default]
    Driver,
    Process,
    Nvml,
}

#[derive(Default, Clone, Debug)]
pub struct Gpu {
    pub id: String,
    #[allow(dead_code)]
    pub card: String,
    pub name: String,
    pub driver: String,
    pub engines: Vec<String>,
    pub point: Point,
    pub util_source: UtilSource,
    pub dedicated_total: u64,
    pub shared_total: u64,
    pub temperature: Option<f64>,
    pub temperature_max: Option<f64>,
    pub fan_rpm: Option<u32>,
    pub clock_mhz: Option<f64>,
    pub clock_max_mhz: Option<f64>,
    pub memory_clock_mhz: Option<f64>,
    pub voltage_mv: Option<u32>,
    pub board_power: Option<f64>,
    pub board_power_limit: Option<f64>,
    pub power_percent: Option<f64>,
    pub power_source: Option<String>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub graphics_api: Option<(String, String)>,
    pub low_power: bool,
    pub details: Details,
    energy_uj: Option<u64>,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ClientCounters {
    pub engine_ns: BTreeMap<String, u64>,
    pub cycles: BTreeMap<String, (u64, u64)>,
    pub capacity: BTreeMap<String, u64>,
}

#[derive(Default, Clone, Debug)]
pub struct State {
    pub clients: BTreeMap<(String, String), ClientCounters>,
    owners: BTreeMap<(String, String), Option<u32>>,
}

pub fn watts(value: f64) -> String {
    if value > 0. && value < 1. {
        format!("{value:.3}")
    } else if value < 10. {
        format!("{value:.1}")
    } else {
        format!("{:.0}", value.round())
    }
}

pub fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_073_741_824.)
}

pub fn clock_mhz(mhz: f64) -> String {
    let rounded = format!("{mhz:.1}");
    let (neg, unsigned) = match rounded.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, rounded.as_str()),
    };
    let (int_part, frac_part) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, ch) in int_part.chars().enumerate() {
        if idx > 0 && (int_part.len() - idx) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let mut out = String::new();
    if neg && (int_part != "0" || frac_part != "0") {
        out.push('-');
    }
    out.push_str(&grouped);
    if frac_part != "0" {
        out.push('.');
        out.push_str(frac_part);
    }
    out
}

pub fn pcie_link_text(pcie_gen: Option<u32>, lanes: Option<u32>) -> Option<String> {
    match (pcie_gen, lanes) {
        (Some(g), Some(n)) => Some(format!("Gen{g} ×{n}")),
        (Some(g), None) => Some(format!("Gen{g}")),
        (None, Some(n)) => Some(format!("×{n}")),
        (None, None) => None,
    }
}

pub fn power_ceiling(peak_watts: f64) -> f64 {
    ((peak_watts.max(0.1) / 5.).ceil() * 5.).max(5.)
}

#[derive(Clone, Debug)]
struct VulkanDevice {
    vendor_id: u32,
    device_id: u32,
    device_type: String,
    device_name: String,
    api_version: String,
    driver_info: String,
    device_uuid: Option<[u8; 16]>,
}

#[derive(Clone, Debug, Default)]
struct CachedStatic {
    name: Option<String>,
    driver_version: Option<String>,
    driver_date: Option<String>,
    graphics_api: Option<(String, String)>,
    dedicated_total: u64,
    shared_total: u64,
    engines: Vec<String>,
    resolved_awake: bool,
}

#[derive(Default)]
struct StaticCache {
    vulkan: Option<Vec<VulkanDevice>>,
    gpus: HashMap<String, CachedStatic>,
}

static STATIC_CACHE: OnceLock<Mutex<StaticCache>> = OnceLock::new();

fn static_cache() -> &'static Mutex<StaticCache> {
    STATIC_CACHE.get_or_init(|| Mutex::new(StaticCache::default()))
}

#[derive(Clone, Debug)]
struct CardEntry {
    index: u32,
    card: String,
    card_path: PathBuf,
    device_path: PathBuf,
    id: String,
    driver: String,
    pci_slot: Option<String>,
    vendor_id: Option<u32>,
    device_id: Option<u32>,
    revision_hex: Option<String>,
    boot_vga: bool,
    has_pci: bool,
}

#[derive(Default, Clone, Debug)]
struct AmdGpuMetrics {
    temperature_edge: Option<f64>,
    temperature_hotspot: Option<f64>,
    temperature_mem: Option<f64>,
    temperature_vrgfx: Option<f64>,
    temperature_vrsoc: Option<f64>,
    temperature_vrmem: Option<f64>,
    average_gfx_activity: Option<f64>,
    average_umc_activity: Option<f64>,
    average_socket_power: Option<f64>,
    average_gfxclk_mhz: Option<f64>,
    current_gfxclk_mhz: Option<f64>,
    current_uclk_mhz: Option<f64>,
    voltage_gfx_mv: Option<u32>,
    voltage_mem_mv: Option<f64>,
    pcie_lanes: Option<u32>,
    pcie_gen: Option<u32>,
    indep_throttle_status: Option<u64>,
}

#[derive(Default, Clone, Debug)]
struct NvidiaSmiRow {
    bus_id: String,
    name: Option<String>,
    driver_version: Option<String>,
    util: Option<f64>,
    memory_activity: Option<f64>,
    dedicated_total: Option<u64>,
    dedicated_used: Option<u64>,
    temperature: Option<f64>,
    fan_percent: Option<f64>,
    clock_mhz: Option<f64>,
    clock_max_mhz: Option<f64>,
    memory_clock_mhz: Option<f64>,
    board_power: Option<f64>,
    board_power_limit: Option<f64>,
    pcie_gen: Option<u32>,
    pcie_lanes: Option<u32>,
    throttle_mask: Option<u64>,
}

fn read_trimmed(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

trait FiniteNum {
    fn is_finite_num(&self) -> bool;
}

impl FiniteNum for f64 {
    fn is_finite_num(&self) -> bool {
        self.is_finite()
    }
}

impl FiniteNum for u32 {
    fn is_finite_num(&self) -> bool {
        true
    }
}

impl FiniteNum for u64 {
    fn is_finite_num(&self) -> bool {
        true
    }
}

fn read_num<T: std::str::FromStr + FiniteNum>(path: impl AsRef<Path>) -> Option<T> {
    read_trimmed(path)
        .parse::<T>()
        .ok()
        .filter(FiniteNum::is_finite_num)
}

fn parse_hex_u32(s: &str) -> Option<u32> {
    let clean = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u32::from_str_radix(clean, 16).ok()
}

fn parse_hex_u64(s: &str) -> Option<u64> {
    let clean = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(clean, 16).ok()
}

fn parse_uevent(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    map
}

fn enumerate_cards() -> Vec<CardEntry> {
    let mut cards = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/drm") else {
        return cards;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(suffix) = name.strip_prefix("card") else {
            continue;
        };
        if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(index) = suffix.parse::<u32>() else {
            continue;
        };
        let card_path = entry.path();
        let device_path = card_path.join("device");
        let uevent = parse_uevent(&read_trimmed(device_path.join("uevent")));

        let driver = uevent
            .get("DRIVER")
            .cloned()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                fs::read_link(device_path.join("driver"))
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            })
            .unwrap_or_default();

        let pci_slot = uevent
            .get("PCI_SLOT_NAME")
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let pci_class = uevent
            .get("PCI_CLASS")
            .and_then(|s| parse_hex_u32(s))
            .or_else(|| {
                let raw = read_trimmed(device_path.join("class"));
                parse_hex_u32(&raw)
            });

        let has_pci = pci_slot.is_some();
        if has_pci {
            if let Some(cls) = pci_class {
                let is_display = (cls >> 16) == 0x03;
                if !is_display {
                    continue;
                }
            }
        } else {
            let has_render = fs::read_dir(device_path.join("drm"))
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("renderD"));
            let is_virtual = matches!(
                driver.as_str(),
                "vgem" | "vkms" | "simpledrm" | "simple-framebuffer" | ""
            );
            if !has_render && is_virtual {
                continue;
            }
            if driver.is_empty() && !has_render {
                continue;
            }
        }

        let (vendor_id, device_id) = uevent
            .get("PCI_ID")
            .and_then(|id| id.split_once(':'))
            .map(|(v, d)| (parse_hex_u32(v), parse_hex_u32(d)))
            .unwrap_or((None, None));

        let id = pci_slot.clone().unwrap_or_else(|| name.clone());
        let boot_vga = read_trimmed(device_path.join("boot_vga")) == "1";

        cards.push(CardEntry {
            index,
            card: name,
            card_path,
            device_path,
            id,
            driver,
            pci_slot,
            vendor_id,
            device_id,
            revision_hex: None,
            boot_vga,
            has_pci,
        });
    }
    cards.sort_by_key(|c| (!c.has_pci, !c.boot_vga, c.index));
    cards
}

fn strip_vulkan_driver_tag(name: &str) -> String {
    let trimmed = name.trim();
    if let Some((base, tag)) = trimmed.rsplit_once(" (")
        && tag.ends_with(')')
    {
        let inner = tag.trim_end_matches(')');
        if inner.starts_with("RADV")
            || inner.starts_with("ANV")
            || inner.starts_with("Mesa")
            || inner.starts_with("NVK")
            || inner.starts_with("LLVM")
            || inner.starts_with("Turnip")
            || inner.starts_with("PanVK")
            || inner.starts_with("V3DV")
            || inner.starts_with("Honeykrisp")
        {
            return base.trim().to_owned();
        }
    }
    trimmed.to_owned()
}

fn clean_driver_info(info: &str, driver: &str) -> String {
    let trimmed = info.trim();
    let base = if trimmed.starts_with("Mesa ") {
        trimmed.split('-').next().unwrap_or(trimmed).trim()
    } else {
        trimmed
    };
    if driver.is_empty() || base.is_empty() {
        base.to_owned()
    } else {
        format!("{base} ({driver})")
    }
}

fn parse_uuid(s: &str) -> Option<[u8; 16]> {
    let hex: String = s.trim().chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn parse_vulkan_summary(output: &str) -> Vec<VulkanDevice> {
    let mut devices = Vec::new();
    let mut in_devices = false;
    let mut current: Option<VulkanDevice> = None;

    for raw in output.lines() {
        let line = raw.trim();
        if line == "Devices:" {
            in_devices = true;
            continue;
        }
        if !in_devices {
            continue;
        }
        if line.starts_with("GPU") && line.ends_with(':') {
            if let Some(dev) = current.take() {
                devices.push(dev);
            }
            current = Some(VulkanDevice {
                vendor_id: 0,
                device_id: 0,
                device_type: String::new(),
                device_name: String::new(),
                api_version: String::new(),
                driver_info: String::new(),
                device_uuid: None,
            });
            continue;
        }
        let Some(dev) = current.as_mut() else {
            continue;
        };
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "apiVersion" => dev.api_version = val.to_owned(),
            "vendorID" => dev.vendor_id = parse_hex_u32(val).unwrap_or(0),
            "deviceID" => dev.device_id = parse_hex_u32(val).unwrap_or(0),
            "deviceType" => dev.device_type = val.to_owned(),
            "deviceName" => dev.device_name = val.to_owned(),
            "driverInfo" => dev.driver_info = val.to_owned(),
            "deviceUUID" => dev.device_uuid = parse_uuid(val),
            _ => {}
        }
    }
    if let Some(dev) = current {
        devices.push(dev);
    }
    devices
}

fn load_vulkan_devices(cache: &mut StaticCache) -> &[VulkanDevice] {
    if cache.vulkan.is_none() {
        let parsed = if Path::new("/usr/bin/vulkaninfo").exists() {
            Command::new("/usr/bin/vulkaninfo")
                .arg("--summary")
                .output()
                .ok()
                .filter(|out| out.status.success())
                .map(|out| parse_vulkan_summary(&String::from_utf8_lossy(&out.stdout)))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        cache.vulkan = Some(parsed);
    }
    cache.vulkan.as_deref().unwrap_or(&[])
}

fn parse_pci_bdf(bdf: &str) -> Option<(u16, u8, u8, u8)> {
    let mut parts = bdf.split(':');
    let domain = u16::from_str_radix(parts.next()?, 16).ok()?;
    let bus = u8::from_str_radix(parts.next()?, 16).ok()?;
    let (dev_s, func_s) = parts.next()?.split_once('.')?;
    let dev = u8::from_str_radix(dev_s, 16).ok()?;
    let func = u8::from_str_radix(func_s, 16).ok()?;
    Some((domain, bus, dev, func))
}

fn match_vulkan_device<'a>(
    devices: &'a [VulkanDevice],
    vendor_id: Option<u32>,
    device_id: Option<u32>,
    pci_slot: Option<&str>,
) -> Option<&'a VulkanDevice> {
    let (v, d) = (vendor_id?, device_id?);
    let matches: Vec<&VulkanDevice> = devices
        .iter()
        .filter(|dev| {
            dev.device_type != "PHYSICAL_DEVICE_TYPE_CPU"
                && dev.vendor_id == v
                && dev.device_id == d
        })
        .collect();
    if matches.is_empty() {
        return None;
    }
    if matches.len() == 1 {
        return Some(matches[0]);
    }
    if let Some((_, bus, _, _)) = pci_slot.and_then(parse_pci_bdf)
        && let Some(exact) = matches
            .iter()
            .copied()
            .find(|dev| dev.device_uuid.is_some_and(|uuid| uuid[4] == bus))
    {
        return Some(exact);
    }
    Some(matches[0])
}

fn lookup_amdgpu_ids(device_id: u32, revision_hex: &str) -> Option<String> {
    let text = fs::read_to_string("/usr/share/libdrm/amdgpu.ids").ok()?;
    lookup_amdgpu_ids_str(&text, device_id, revision_hex)
}

fn lookup_amdgpu_ids_str(text: &str, device_id: u32, revision_hex: &str) -> Option<String> {
    let want_rev = parse_hex_u32(revision_hex)?;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, ',');
        let (Some(dev_s), Some(rev_s), Some(name_s)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Some(dev) = parse_hex_u32(dev_s) else {
            continue;
        };
        let Some(rev) = parse_hex_u32(rev_s) else {
            continue;
        };
        let name = name_s.trim();
        if dev == device_id && rev == want_rev && !name.is_empty() {
            return Some(name.to_owned());
        }
    }
    None
}

fn lookup_udev_pci_name(pci_slot: &str) -> Option<String> {
    let path = format!("/run/udev/data/+pci:{pci_slot}");
    let text = fs::read_to_string(path).ok()?;
    let mut model = None;
    let mut vendor = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("E:")
            && let Some((k, v)) = rest.split_once('=')
        {
            match k.trim() {
                "ID_MODEL_FROM_DATABASE" => model = Some(v.trim().to_owned()),
                "ID_VENDOR_FROM_DATABASE" => vendor = Some(v.trim().to_owned()),
                _ => {}
            }
        }
    }
    match (vendor, model) {
        (_, Some(m)) if !m.is_empty() => Some(m),
        (Some(v), None) if !v.is_empty() => Some(format!("{v} GPU")),
        _ => None,
    }
}

fn lookup_pci_ids(vendor_id: u32, device_id: u32) -> Option<String> {
    for path in ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"] {
        if let Ok(text) = fs::read_to_string(path)
            && let Some(name) = lookup_pci_ids_str(&text, vendor_id, device_id)
        {
            return Some(name);
        }
    }
    None
}

fn lookup_pci_ids_str(text: &str, vendor_id: u32, device_id: u32) -> Option<String> {
    let want_vendor = format!("{vendor_id:04x}");
    let want_device = format!("{device_id:04x}");
    let mut in_vendor = false;
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with('\t') {
            if in_vendor {
                break;
            }
            if line.len() >= 6
                && line.is_char_boundary(4)
                && line[..4].eq_ignore_ascii_case(&want_vendor)
            {
                in_vendor = true;
            }
        } else if in_vendor && !line.starts_with("\t\t") {
            let rest = line.trim_start_matches('\t');
            if rest.len() >= 6
                && rest.is_char_boundary(4)
                && rest[..4].eq_ignore_ascii_case(&want_device)
                && rest.as_bytes()[4].is_ascii_whitespace()
            {
                let name = rest[4..].trim();
                if !name.is_empty() {
                    return Some(name.to_owned());
                }
            }
        }
    }
    None
}

fn vendor_fallback_name(vendor_id: Option<u32>, driver: &str) -> String {
    match vendor_id {
        Some(0x1002) => "AMD GPU".into(),
        Some(0x8086) => "Intel GPU".into(),
        Some(0x10de) => "NVIDIA GPU".into(),
        _ if !driver.is_empty() => format!("{driver} GPU"),
        _ => "GPU".into(),
    }
}

/// Howard Hinnant's civil-from-days algorithm: converts UNIX epoch seconds (UTC) to `YYYY-MM-DD`.
pub(crate) fn format_unix_date(unix_secs: u64) -> String {
    let z = (unix_secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

fn find_driver_ko(dir: &Path, driver: &str, depth: usize) -> Option<PathBuf> {
    if depth > 4 {
        return None;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    let targets = [
        format!("{driver}.ko"),
        format!("{driver}.ko.xz"),
        format!("{driver}.ko.zst"),
        format!("{driver}.ko.gz"),
    ];
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if targets.iter().any(|t| t == &name) {
            return Some(path);
        }
        if entry.file_type().is_ok_and(|t| t.is_dir())
            && let Some(found) = find_driver_ko(&path, driver, depth + 1)
        {
            return Some(found);
        }
    }
    None
}

fn resolve_driver_date(driver: &str) -> Option<String> {
    if driver.is_empty() {
        return None;
    }
    let release = read_trimmed("/proc/sys/kernel/osrelease");
    let ko_path = if !release.is_empty() {
        let drm_dir = PathBuf::from(format!("/lib/modules/{release}/kernel/drivers/gpu/drm"));
        find_driver_ko(&drm_dir, driver, 0)
    } else {
        None
    };
    let meta_path = ko_path.unwrap_or_else(|| PathBuf::from(format!("/sys/module/{driver}")));
    let modified = fs::metadata(meta_path).ok()?.modified().ok()?;
    let secs = modified.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(format_unix_date(secs))
}

fn resolve_static(card: &mut CardEntry, suspended: bool, old_gpu: Option<&Gpu>) -> CachedStatic {
    let mut guard = static_cache().lock().unwrap_or_else(|e| e.into_inner());
    resolve_static_in(&mut guard, card, suspended, old_gpu)
}

fn resolve_static_in(
    cache: &mut StaticCache,
    card: &mut CardEntry,
    suspended: bool,
    old_gpu: Option<&Gpu>,
) -> CachedStatic {
    if let Some(existing) = cache.gpus.get(&card.id).cloned()
        && existing.name.is_some()
        && (suspended || existing.resolved_awake)
    {
        return existing;
    }

    if !suspended && card.revision_hex.is_none() {
        let rev = read_trimmed(card.device_path.join("revision"));
        if !rev.is_empty() {
            card.revision_hex = Some(rev);
        }
    }

    let mut entry = cache.gpus.get(&card.id).cloned().unwrap_or_default();
    let upgrading_from_suspended = !suspended && !entry.resolved_awake;
    let mut vk_name = None;

    if !suspended {
        let vulkan = load_vulkan_devices(cache);
        if let Some(vk) = match_vulkan_device(
            vulkan,
            card.vendor_id,
            card.device_id,
            card.pci_slot.as_deref(),
        ) {
            if (upgrading_from_suspended || entry.graphics_api.is_none())
                && !vk.api_version.is_empty()
            {
                entry.graphics_api = Some((VULKAN_VERSION_KEY.into(), vk.api_version.clone()));
            }
            if (upgrading_from_suspended || entry.driver_version.is_none())
                && !vk.driver_info.is_empty()
            {
                entry.driver_version = Some(clean_driver_info(&vk.driver_info, &card.driver));
            }
            if !vk.device_name.is_empty() {
                let stripped = strip_vulkan_driver_tag(&vk.device_name);
                if !stripped.is_empty() {
                    vk_name = Some(stripped);
                }
            }
        }
    } else if let Some(prev) = old_gpu {
        if entry.name.is_none() && !prev.name.is_empty() {
            entry.name = Some(prev.name.clone());
        }
        if entry.driver_version.is_none() {
            entry.driver_version = prev.driver_version.clone();
        }
        if entry.driver_date.is_none() {
            entry.driver_date = prev.driver_date.clone();
        }
        if entry.graphics_api.is_none() {
            entry.graphics_api = prev.graphics_api.clone();
        }
        if entry.dedicated_total == 0 {
            entry.dedicated_total = prev.dedicated_total;
        }
        if entry.shared_total == 0 {
            entry.shared_total = prev.shared_total;
        }
        if entry.engines.is_empty() {
            entry.engines = prev.engines.clone();
        }
    }

    // Priority 1: AMD amdgpu.ids
    let amd_name = if card.vendor_id == Some(0x1002) {
        if let (Some(dev_id), Some(rev)) = (card.device_id, card.revision_hex.as_deref()) {
            lookup_amdgpu_ids(dev_id, rev)
        } else {
            None
        }
    } else {
        None
    };

    // Priority 2: Vulkan deviceName (if awake)
    // Priority 3: udev PCI database / pci.ids
    // Priority 4: device/product_name, prior suspended entry, or vendor fallback
    let resolved_name = amd_name
        .or(vk_name)
        .or_else(|| if suspended { entry.name.clone() } else { None })
        .or_else(|| card.pci_slot.as_deref().and_then(lookup_udev_pci_name))
        .or_else(|| {
            card.vendor_id
                .zip(card.device_id)
                .and_then(|(v, d)| lookup_pci_ids(v, d))
        })
        .or_else(|| {
            if !suspended {
                let p = read_trimmed(card.device_path.join("product_name"));
                (!p.is_empty()).then_some(p)
            } else {
                None
            }
        })
        .or_else(|| entry.name.clone())
        .unwrap_or_else(|| vendor_fallback_name(card.vendor_id, &card.driver));

    entry.name = Some(resolved_name);

    if entry.driver_version.is_none() {
        let osrel = read_trimmed("/proc/sys/kernel/osrelease");
        if !osrel.is_empty() && !card.driver.is_empty() {
            entry.driver_version = Some(format!("{osrel} ({})", card.driver));
        }
    }
    if entry.driver_date.is_none() {
        entry.driver_date = resolve_driver_date(&card.driver);
    }
    if !suspended {
        entry.resolved_awake = true;
    }

    cache.gpus.insert(card.id.clone(), entry.clone());
    entry
}

fn cache_dynamic_static(id: &str, gpu: &Gpu) {
    let mut guard = static_cache().lock().unwrap_or_else(|e| e.into_inner());
    let entry = guard.gpus.entry(id.to_owned()).or_default();
    if !gpu.name.is_empty() {
        entry.name = Some(gpu.name.clone());
    }
    if gpu.driver_version.is_some() {
        entry.driver_version = gpu.driver_version.clone();
    }
    if gpu.driver_date.is_some() {
        entry.driver_date = gpu.driver_date.clone();
    }
    if gpu.graphics_api.is_some() {
        entry.graphics_api = gpu.graphics_api.clone();
    }
    if gpu.dedicated_total > 0 {
        entry.dedicated_total = gpu.dedicated_total;
    }
    if gpu.shared_total > 0 {
        entry.shared_total = gpu.shared_total;
    }
    if !gpu.engines.is_empty() {
        entry.engines = gpu.engines.clone();
    }
}

fn parse_pcie_gt_per_s(speed_str: &str) -> Option<u32> {
    let val_str = speed_str
        .split_whitespace()
        .next()?
        .trim_end_matches("GT/s");
    let gt = val_str.parse::<f64>().ok()?;
    let tenths = (gt * 10.0).round() as u32;
    pcie_tenths_gt_to_gen(tenths)
}

fn pcie_tenths_gt_to_gen(tenths: u32) -> Option<u32> {
    match tenths {
        25 => Some(1),
        50 => Some(2),
        80 => Some(3),
        160 => Some(4),
        320 => Some(5),
        640 => Some(6),
        _ => None,
    }
}

fn read_sysfs_pcie_link(device_path: &Path) -> (Option<u32>, Option<u32>) {
    let speed = read_trimmed(device_path.join("current_link_speed"));
    let width = read_trimmed(device_path.join("current_link_width"));
    let pcie_gen = parse_pcie_gt_per_s(&speed);
    let lanes = width.parse::<u32>().ok().filter(|&n| n > 0);
    (pcie_gen, lanes)
}

fn parse_pp_dpm_freq(text: &str) -> (Option<f64>, Option<f64>) {
    let mut active = None;
    let mut max_mhz: Option<f64> = None;
    for line in text.lines() {
        let trimmed = line.trim();
        let is_active = trimmed.ends_with('*');
        let body = trimmed.trim_end_matches('*').trim();
        let Some((_, rest)) = body.split_once(':') else {
            continue;
        };
        for token in rest.split_whitespace() {
            let lower = token.to_ascii_lowercase();
            if let Some(num_str) = lower.strip_suffix("mhz")
                && let Ok(mhz) = num_str.parse::<f64>()
            {
                if is_active {
                    active = Some(mhz);
                }
                max_mhz = Some(max_mhz.map_or(mhz, |m| m.max(mhz)));
            }
        }
    }
    (active, max_mhz)
}

fn parse_pp_dpm_pcie(text: &str) -> (Option<u32>, Option<u32>) {
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.ends_with('*') {
            continue;
        }
        let body = trimmed.trim_end_matches('*').trim();
        let Some((_, rest)) = body.split_once(':') else {
            continue;
        };
        let mut pcie_gen = None;
        let mut lanes = None;
        let mut prev: Option<&str> = None;
        for token in rest.split(|c: char| c.is_whitespace() || c == ',') {
            let t = token.trim();
            if t.is_empty() {
                continue;
            }
            if t.eq_ignore_ascii_case("GT/s") {
                if let Some(num) = prev {
                    pcie_gen = parse_pcie_gt_per_s(num);
                }
            } else if t.contains("GT/s") {
                pcie_gen = parse_pcie_gt_per_s(t);
            } else if let Some(n_str) = t.strip_prefix('x').or_else(|| t.strip_prefix('X'))
                && let Ok(n) = n_str.parse::<u32>()
                && n > 0
            {
                lanes = Some(n);
            }
            prev = Some(t);
        }
        return (pcie_gen, lanes);
    }
    (None, None)
}

fn u16_at(bytes: &[u8], off: usize) -> Option<u16> {
    let chunk: [u8; 2] = bytes.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(chunk))
}

fn u64_at(bytes: &[u8], off: usize) -> Option<u64> {
    let chunk: [u8; 8] = bytes.get(off..off + 8)?.try_into().ok()?;
    Some(u64::from_le_bytes(chunk))
}

fn valid_u16(bytes: &[u8], off: usize) -> Option<u16> {
    u16_at(bytes, off).filter(|&v| v != u16::MAX)
}

fn parse_amd_indep_throttle_reasons(bits: u64) -> Vec<&'static str> {
    let mut reasons = Vec::new();
    if bits & 0x0000_0000_0000_00FF != 0 {
        reasons.push("power");
    }
    if bits & 0x0000_0000_00FF_0000 != 0 {
        reasons.push("current");
    }
    if bits & 0x0000_FFFF_0000_0000 != 0 {
        reasons.push("thermal");
    }
    let known = 0x0000_FFFF_00FF_00FF_u64;
    if bits & !known != 0 {
        reasons.push("otherPolicy");
    }
    reasons
}

fn parse_amd_gpu_metrics(bytes: &[u8]) -> Option<AmdGpuMetrics> {
    if bytes.len() < 4 {
        return None;
    }
    let structure_size = u16_at(bytes, 0)? as usize;
    if structure_size < 4 || structure_size > bytes.len() {
        return None;
    }
    let data = &bytes[..structure_size];
    let format_rev = data[2];
    let content_rev = data[3];

    let mut m = AmdGpuMetrics::default();
    match (format_rev, content_rev) {
        (1, 0..=3) => {
            if data.len() < 0x50 {
                return None;
            }
            m.temperature_edge = valid_u16(data, 0x04)
                .map(f64::from)
                .filter(|&t| t > 0.0 && t < 200.0);
            m.temperature_hotspot = valid_u16(data, 0x06)
                .map(f64::from)
                .filter(|&t| t > 0.0 && t < 200.0);
            m.temperature_mem = valid_u16(data, 0x08)
                .filter(|&v| v > 0)
                .map(f64::from)
                .filter(|&t| t < 200.0);
            m.temperature_vrgfx = valid_u16(data, 0x0A)
                .filter(|&v| v > 0)
                .map(f64::from)
                .filter(|&t| t < 200.0);
            m.temperature_vrsoc = valid_u16(data, 0x0C)
                .filter(|&v| v > 0)
                .map(f64::from)
                .filter(|&t| t < 200.0);
            m.temperature_vrmem = valid_u16(data, 0x0E)
                .filter(|&v| v > 0)
                .map(f64::from)
                .filter(|&t| t < 200.0);
            m.average_gfx_activity = valid_u16(data, 0x10).map(|v| f64::from(v).clamp(0.0, 100.0));
            m.average_umc_activity = valid_u16(data, 0x12).map(|v| f64::from(v).clamp(0.0, 100.0));
            m.average_socket_power = valid_u16(data, 0x16).map(f64::from);
            m.average_gfxclk_mhz = valid_u16(data, 0x28).filter(|&v| v > 0).map(f64::from);
            m.current_gfxclk_mhz = valid_u16(data, 0x36).map(f64::from);
            m.current_uclk_mhz = valid_u16(data, 0x3A).map(f64::from);
            m.pcie_lanes = valid_u16(data, 0x4A).filter(|&v| v > 0).map(u32::from);
            m.pcie_gen = valid_u16(data, 0x4C)
                .filter(|&v| v > 0)
                .and_then(|v| pcie_tenths_gt_to_gen(u32::from(v)));

            if content_rev >= 2 && data.len() >= 0x70 {
                m.voltage_gfx_mv = valid_u16(data, 0x6A).filter(|&v| v > 0).map(u32::from);
                m.voltage_mem_mv = valid_u16(data, 0x6C).filter(|&v| v > 0).map(f64::from);
            }
            if content_rev == 3 && data.len() >= 0x78 {
                m.indep_throttle_status = u64_at(data, 0x70).filter(|&v| v != u64::MAX);
            }
            Some(m)
        }
        (1, 4) | (1, 5) => {
            let (min_len, pcie_w_off, pcie_s_off, gfxclk_off, uclk_off) = if content_rev == 4 {
                (0x120, 0x30, 0x32, 0xF0, 0x118)
            } else {
                (0x168, 0x70, 0x72, 0x138, 0x160)
            };
            if data.len() < min_len {
                return None;
            }
            m.temperature_hotspot = valid_u16(data, 0x04)
                .map(f64::from)
                .filter(|&t| t > 0.0 && t < 200.0);
            m.temperature_mem = valid_u16(data, 0x06)
                .filter(|&v| v > 0)
                .map(f64::from)
                .filter(|&t| t < 200.0);
            m.temperature_vrsoc = valid_u16(data, 0x08)
                .filter(|&v| v > 0)
                .map(f64::from)
                .filter(|&t| t < 200.0);
            m.average_socket_power = valid_u16(data, 0x0A).map(f64::from);
            m.average_gfx_activity = valid_u16(data, 0x0C).map(|v| f64::from(v).clamp(0.0, 100.0));
            m.average_umc_activity = valid_u16(data, 0x0E).map(|v| f64::from(v).clamp(0.0, 100.0));
            m.pcie_lanes = valid_u16(data, pcie_w_off)
                .filter(|&v| v > 0)
                .map(u32::from);
            m.pcie_gen = valid_u16(data, pcie_s_off)
                .filter(|&v| v > 0)
                .and_then(|v| pcie_tenths_gt_to_gen(u32::from(v)));
            m.current_gfxclk_mhz = valid_u16(data, gfxclk_off).map(f64::from);
            m.current_uclk_mhz = valid_u16(data, uclk_off).map(f64::from);
            Some(m)
        }
        (2, 0..=4) => {
            // gpu_metrics_v2_0 puts system_clock_counter at 0x08 (+4B padding at 0x04),
            // shifting temp/activity/power/clocks relative to v2_1..=v2_4 (all 120B before v2_2's 0x78 indep_throttle_status).
            if data.len() < 0x78 {
                return None;
            }
            let (
                temp_off,
                act_off,
                sock_off,
                gfx_pwr_off,
                avg_gfxclk_off,
                cur_gfxclk_off,
                cur_uclk_off,
            ) = if content_rev == 0 {
                (0x10, 0x28, 0x2C, 0x32, 0x44, 0x50, 0x54)
            } else {
                (0x04, 0x1C, 0x28, 0x2E, 0x40, 0x4C, 0x50)
            };
            m.temperature_edge = valid_u16(data, temp_off)
                .map(|v| f64::from(v) / 100.0)
                .filter(|&t| t > 0.0 && t < 200.0);
            m.average_gfx_activity =
                valid_u16(data, act_off).map(|v| (f64::from(v) / 100.0).clamp(0.0, 100.0));
            m.average_socket_power = valid_u16(data, gfx_pwr_off)
                .or_else(|| valid_u16(data, sock_off))
                .map(|v| f64::from(v) / 1000.0);
            m.average_gfxclk_mhz = valid_u16(data, avg_gfxclk_off)
                .filter(|&v| v > 0)
                .map(f64::from);
            m.current_gfxclk_mhz = valid_u16(data, cur_gfxclk_off).map(f64::from);
            m.current_uclk_mhz = valid_u16(data, cur_uclk_off).map(f64::from);
            if content_rev >= 2 && data.len() >= 0x80 {
                m.indep_throttle_status = u64_at(data, 0x78).filter(|&v| v != u64::MAX);
            }
            Some(m)
        }
        _ => None,
    }
}

fn find_hwmon_dir(device_path: &Path) -> Option<PathBuf> {
    let hwmon_root = device_path.join("hwmon");
    let entries = fs::read_dir(hwmon_root).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

fn collect_amdgpu(
    card: &CardEntry,
    gpu: &mut Gpu,
    driver_busy: &mut Option<f64>,
    known_engines: &mut Vec<String>,
) {
    let dev = &card.device_path;

    *driver_busy = read_num::<f64>(dev.join("gpu_busy_percent")).map(|v| v.clamp(0.0, 100.0));
    gpu.details.memory_activity =
        read_num::<f64>(dev.join("mem_busy_percent")).map(|v| v.clamp(0.0, 100.0));

    gpu.dedicated_total = read_num::<u64>(dev.join("mem_info_vram_total")).unwrap_or(0);
    gpu.point.dedicated_used = read_num::<u64>(dev.join("mem_info_vram_used"));
    gpu.shared_total = read_num::<u64>(dev.join("mem_info_gtt_total")).unwrap_or(0);
    gpu.point.shared_used = read_num::<u64>(dev.join("mem_info_gtt_used"));

    if let Some(hwmon) = find_hwmon_dir(dev) {
        if let Ok(files) = fs::read_dir(&hwmon) {
            let mut temp_prefixes = BTreeSet::new();
            for entry in files.flatten() {
                let fname = entry.file_name().to_string_lossy().into_owned();
                if fname.starts_with("temp")
                    && let Some(prefix) = fname.strip_suffix("_input")
                {
                    temp_prefixes.insert(prefix.to_owned());
                }
            }
            for prefix in temp_prefixes {
                let Some(raw_mc) = read_num::<f64>(hwmon.join(format!("{prefix}_input"))) else {
                    continue;
                };
                let temp_c = raw_mc / 1000.0;
                let label =
                    read_trimmed(hwmon.join(format!("{prefix}_label"))).to_ascii_lowercase();
                match label.as_str() {
                    "edge" => {
                        if temp_c > 0.0 && temp_c < 200.0 {
                            gpu.temperature = Some(temp_c);
                        }
                        if let Some(crit_mc) = read_num::<f64>(hwmon.join(format!("{prefix}_crit")))
                        {
                            let crit_c = crit_mc / 1000.0;
                            if crit_c > 0.0 && crit_c <= 200.0 {
                                gpu.temperature_max = Some(crit_c);
                            }
                        }
                    }
                    "" if prefix == "temp1" => {
                        if temp_c > 0.0 && temp_c < 200.0 {
                            gpu.temperature = Some(temp_c);
                        }
                        if let Some(crit_mc) = read_num::<f64>(hwmon.join(format!("{prefix}_crit")))
                        {
                            let crit_c = crit_mc / 1000.0;
                            if crit_c > 0.0 && crit_c <= 200.0 {
                                gpu.temperature_max = Some(crit_c);
                            }
                        }
                    }
                    "junction" | "hotspot" => {
                        if temp_c > 0.0 && temp_c < 200.0 {
                            gpu.details.hotspot_c = Some(temp_c);
                        }
                    }
                    "mem" => {
                        if temp_c > 0.0 && temp_c < 200.0 {
                            gpu.details.memory_c = Some(temp_c);
                        }
                    }
                    "vrgfx" | "vr_gfx" => {
                        if temp_c > 0.0 && temp_c < 200.0 {
                            gpu.details.core_vr_c = Some(temp_c);
                        }
                    }
                    "vrmem" | "vr_mem" => {
                        if temp_c > 0.0 && temp_c < 200.0 {
                            gpu.details.memory_vr_c = Some(temp_c);
                        }
                    }
                    "vrsoc" | "vr_soc" => {
                        if temp_c > 0.0 && temp_c < 200.0 {
                            gpu.details.soc_vr_c = Some(temp_c);
                        }
                    }
                    _ => {}
                }
            }
        }

        gpu.clock_mhz = read_num::<f64>(hwmon.join("freq1_input")).map(|hz| hz / 1_000_000.0);
        gpu.memory_clock_mhz =
            read_num::<f64>(hwmon.join("freq2_input")).map(|hz| hz / 1_000_000.0);
        gpu.voltage_mv = read_num::<u32>(hwmon.join("in0_input"));

        let power_uw = read_num::<f64>(hwmon.join("power1_average"))
            .or_else(|| read_num::<f64>(hwmon.join("power1_input")));
        if let Some(uw) = power_uw {
            gpu.board_power = Some(uw / 1_000_000.0);
            gpu.power_source = Some("Linux amdgpu · hwmon".into());
        }
        gpu.board_power_limit = read_num::<f64>(hwmon.join("power1_cap"))
            .or_else(|| read_num::<f64>(hwmon.join("power1_cap_default")))
            .map(|uw| uw / 1_000_000.0);

        gpu.fan_rpm = read_num::<u32>(hwmon.join("fan1_input"));
        if let Some(pwm) = read_num::<f64>(hwmon.join("pwm1")) {
            let max = read_num::<f64>(hwmon.join("pwm1_max"))
                .filter(|&m| m > 0.0)
                .unwrap_or(255.0);
            gpu.details.fan_percent = Some((pwm / max * 100.0).clamp(0.0, 100.0));
        }
    }

    let sclk_text = read_trimmed(dev.join("pp_dpm_sclk"));
    if !sclk_text.is_empty() {
        let (active, max_mhz) = parse_pp_dpm_freq(&sclk_text);
        if gpu.clock_mhz.is_none() {
            gpu.clock_mhz = active;
        }
        gpu.clock_max_mhz = max_mhz;
    }

    let mclk_text = read_trimmed(dev.join("pp_dpm_mclk"));
    if !mclk_text.is_empty() && gpu.memory_clock_mhz.is_none() {
        let (active, _) = parse_pp_dpm_freq(&mclk_text);
        gpu.memory_clock_mhz = active;
    }

    let pcie_dpm = read_trimmed(dev.join("pp_dpm_pcie"));
    if !pcie_dpm.is_empty() {
        let (pcie_gen, lanes) = parse_pp_dpm_pcie(&pcie_dpm);
        gpu.details.pcie_gen = pcie_gen;
        gpu.details.pcie_lanes = lanes;
    }

    if let Ok(metrics_bytes) = fs::read(dev.join("gpu_metrics"))
        && let Some(gm) = parse_amd_gpu_metrics(&metrics_bytes)
    {
        if gpu.temperature.is_none() {
            gpu.temperature = gm.temperature_edge;
        }
        if gpu.details.hotspot_c.is_none() {
            gpu.details.hotspot_c = gm.temperature_hotspot;
        }
        if gpu.details.memory_c.is_none() {
            gpu.details.memory_c = gm.temperature_mem;
        }
        if gpu.details.core_vr_c.is_none() {
            gpu.details.core_vr_c = gm.temperature_vrgfx;
        }
        if gpu.details.soc_vr_c.is_none() {
            gpu.details.soc_vr_c = gm.temperature_vrsoc;
        }
        if gpu.details.memory_vr_c.is_none() {
            gpu.details.memory_vr_c = gm.temperature_vrmem;
        }
        if driver_busy.is_none() {
            *driver_busy = gm.average_gfx_activity;
        }
        if gpu.details.memory_activity.is_none() {
            gpu.details.memory_activity = gm.average_umc_activity;
        }
        if gm.average_gfxclk_mhz.is_some() {
            gpu.details.effective_mhz = gm.average_gfxclk_mhz;
        }
        if gpu.clock_mhz.is_none() {
            gpu.clock_mhz = gm.current_gfxclk_mhz;
        }
        if gpu.memory_clock_mhz.is_none() {
            gpu.memory_clock_mhz = gm.current_uclk_mhz;
        }
        if gpu.voltage_mv.is_none() {
            gpu.voltage_mv = gm.voltage_gfx_mv;
        }
        if gpu.details.memory_mv.is_none() {
            gpu.details.memory_mv = gm.voltage_mem_mv;
        }
        if gpu.board_power.is_none()
            && let Some(w) = gm.average_socket_power
        {
            gpu.board_power = Some(w);
            gpu.power_source = Some("Linux amdgpu · SMU".into());
        }
        if gm.pcie_gen.is_some() {
            gpu.details.pcie_gen = gm.pcie_gen;
        }
        if gm.pcie_lanes.is_some() {
            gpu.details.pcie_lanes = gm.pcie_lanes;
        }
        if let Some(bits) = gm.indep_throttle_status {
            gpu.details.policy = Some(Policy {
                last_interval: true,
                source: "Linux amdgpu",
                reasons: parse_amd_indep_throttle_reasons(bits),
            });
        }
        if gpu.details.source.is_none()
            && (gpu.details.effective_mhz.is_some()
                || gpu.details.memory_activity.is_some()
                || gpu.details.policy.is_some())
        {
            gpu.details.source = Some("Linux amdgpu");
        }
    }

    gpu.details.pcie_replays = read_num::<u64>(dev.join("pcie_replay_count"));

    let (sys_gen, sys_lanes) = read_sysfs_pcie_link(dev);
    if gpu.details.pcie_gen.is_none() {
        gpu.details.pcie_gen = sys_gen;
    }
    if gpu.details.pcie_lanes.is_none() {
        gpu.details.pcie_lanes = sys_lanes;
    }

    let fw_dir = dev.join("fw_version");
    if fw_dir.join("me_fw_version").exists() || fw_dir.join("pfp_fw_version").exists() {
        known_engines.push("3D".into());
    }
    if fw_dir.join("mec_fw_version").exists() {
        known_engines.push("Compute".into());
    }
    if fw_dir.join("sdma_fw_version").exists() {
        known_engines.push("Copy".into());
    }
    if fw_dir.join("vcn_fw_version").exists() {
        known_engines.push("Video Decode".into());
        known_engines.push("Video Encode".into());
    }
}

fn read_flag_nonzero(path: impl AsRef<Path>) -> Option<bool> {
    let text = fs::read_to_string(path).ok()?;
    let val = text.trim().parse::<u64>().ok()?;
    Some(val != 0)
}

fn collect_intel_throttle(dir: &Path, source: &'static str, prefix: &str) -> Option<Policy> {
    let status_file = if prefix.is_empty() || prefix == "reason_" {
        dir.join("status")
    } else {
        dir.join(format!("{prefix}status"))
    };
    let mut found_any = status_file.exists();
    let mut power = false;
    let mut thermal = false;
    let mut current = false;

    for (suffix, group) in [
        ("pl1", 0),
        ("pl2", 0),
        ("pl4", 0),
        ("thermal", 1),
        ("prochot", 1),
        ("ratl", 1),
        ("vr_thermalert", 1),
        ("vr_tdc", 2),
    ] {
        let path = dir.join(format!("{prefix}{suffix}"));
        if let Some(active) = read_flag_nonzero(&path) {
            found_any = true;
            if active {
                match group {
                    0 => power = true,
                    1 => thermal = true,
                    _ => current = true,
                }
            }
        }
    }

    if !found_any {
        return None;
    }

    let mut reasons = Vec::new();
    if power {
        reasons.push("power");
    }
    if thermal {
        reasons.push("thermal");
    }
    if current {
        reasons.push("current");
    }
    Some(Policy {
        last_interval: false,
        source,
        reasons,
    })
}

fn collect_intel(
    card: &CardEntry,
    gpu: &mut Gpu,
    old_gpu: Option<&Gpu>,
    seconds: f64,
    is_xe: bool,
) {
    let source = if is_xe { "Intel Xe" } else { "Intel i915" };
    if is_xe {
        let freq_dir = card.device_path.join("tile0/gt0/freq0");
        gpu.clock_mhz = read_num::<f64>(freq_dir.join("act_freq"));
        gpu.clock_max_mhz = read_num::<f64>(freq_dir.join("rp0_freq"));
        gpu.details.policy = collect_intel_throttle(&freq_dir.join("throttle"), source, "reason_");
    } else {
        gpu.clock_mhz = read_num::<f64>(card.card_path.join("gt_act_freq_mhz"))
            .or_else(|| read_num::<f64>(card.card_path.join("gt/gt0/rps_act_freq_mhz")));
        gpu.clock_max_mhz = read_num::<f64>(card.card_path.join("gt_RP0_freq_mhz"))
            .or_else(|| read_num::<f64>(card.card_path.join("gt/gt0/rps_RP0_freq_mhz")));
        gpu.details.policy =
            collect_intel_throttle(&card.card_path.join("gt/gt0"), source, "throttle_reason_");
    }

    if gpu.details.policy.is_some() {
        gpu.details.source = Some(source);
    }

    if let Some(hwmon) = find_hwmon_dir(&card.device_path) {
        if is_xe {
            if let Ok(files) = fs::read_dir(&hwmon) {
                let mut temps = Vec::new();
                for entry in files.flatten() {
                    let fname = entry.file_name().to_string_lossy().into_owned();
                    if fname.starts_with("temp") && fname.ends_with("_input") {
                        temps.push(fname);
                    }
                }
                temps.sort();
                for fname in temps {
                    if let Some(mc) = read_num::<f64>(hwmon.join(&fname)) {
                        let c = mc / 1000.0;
                        if c > 0.0 && c < 200.0 {
                            gpu.temperature = Some(c);
                            break;
                        }
                    }
                }
            }
            gpu.voltage_mv = read_num::<u32>(hwmon.join("in1_input"))
                .or_else(|| read_num::<u32>(hwmon.join("in0_input")));
        } else {
            gpu.temperature = read_num::<f64>(hwmon.join("temp1_input"))
                .map(|mc| mc / 1000.0)
                .filter(|&c| c > 0.0 && c < 200.0);
            gpu.voltage_mv = read_num::<u32>(hwmon.join("in0_input"));
        }

        gpu.fan_rpm = read_num::<u32>(hwmon.join("fan1_input"));
        gpu.board_power_limit = read_num::<f64>(hwmon.join("power1_max"))
            .or_else(|| read_num::<f64>(hwmon.join("power1_cap")))
            .map(|uw| uw / 1_000_000.0);

        let energy_uj = read_num::<u64>(hwmon.join("energy1_input"));
        gpu.energy_uj = energy_uj;
        if let (Some(new_uj), Some(old_uj)) = (energy_uj, old_gpu.and_then(|g| g.energy_uj))
            && new_uj >= old_uj
            && seconds > 0.0
        {
            let watts_val = (new_uj - old_uj) as f64 / 1_000_000.0 / seconds;
            gpu.board_power = Some(watts_val);
            gpu.power_source = Some(format!("{source} · hwmon"));
        } else if let Some(uw) = read_num::<f64>(hwmon.join("power1_average"))
            .or_else(|| read_num::<f64>(hwmon.join("power1_input")))
        {
            gpu.board_power = Some(uw / 1_000_000.0);
            gpu.power_source = Some(format!("{source} · hwmon"));
        }
    }

    let (pcie_gen, lanes) = read_sysfs_pcie_link(&card.device_path);
    gpu.details.pcie_gen = pcie_gen;
    gpu.details.pcie_lanes = lanes;
}

fn normalize_pci_bus_id(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if let Some((domain, rest)) = lower.split_once(':')
        && domain.len() > 4
    {
        let trimmed = domain.trim_start_matches('0');
        let norm_domain = if trimmed.len() <= 4 {
            format!("{:0>4}", trimmed)
        } else {
            trimmed.to_owned()
        };
        return format!("{norm_domain}:{rest}");
    }
    lower
}

fn parse_nvml_policy_reasons(bits: u64) -> Vec<&'static str> {
    const MAPPING: &[(u64, &str)] = &[
        (1, "idle"),
        (2, "clockPolicy"),
        (4, "power"),
        (8, "slowdown"),
        (16, "sync"),
        (32 | 64, "thermal"),
        (128, "brake"),
        (256, "display"),
        (512, "boardLimit"),
        (1024, "reliability"),
    ];
    let mut unknown = bits;
    let mut reasons = Vec::new();
    for &(mask, key) in MAPPING {
        if bits & mask != 0 {
            reasons.push(key);
        }
        unknown &= !mask;
    }
    if unknown != 0 {
        reasons.push("otherPolicy");
    }
    reasons
}

fn parse_nvidia_smi_field_str(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("N/A") || t.starts_with('[') {
        None
    } else {
        Some(t.to_owned())
    }
}

fn parse_nvidia_smi_f64(raw: &str) -> Option<f64> {
    parse_nvidia_smi_field_str(raw)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn parse_nvidia_smi_u32(raw: &str) -> Option<u32> {
    parse_nvidia_smi_field_str(raw)?.parse::<u32>().ok()
}

fn parse_nvidia_smi_u64(raw: &str) -> Option<u64> {
    parse_nvidia_smi_field_str(raw)?.parse::<u64>().ok()
}

fn parse_nvidia_smi_row(line: &str) -> Option<NvidiaSmiRow> {
    let cols: Vec<&str> = line.split(',').collect();
    if cols.len() < 17 {
        return None;
    }
    // Allow commas in GPU name only if extra columns exist before the remaining 15 fields
    let tail_start = cols.len() - 15;
    let bus_id = normalize_pci_bus_id(cols[0]);
    if bus_id.is_empty() {
        return None;
    }
    let name_joined = cols[1..tail_start].join(",");
    let c = &cols[tail_start..];
    Some(NvidiaSmiRow {
        bus_id,
        name: parse_nvidia_smi_field_str(&name_joined),
        driver_version: parse_nvidia_smi_field_str(c[0]),
        util: parse_nvidia_smi_f64(c[1]).map(|v| v.clamp(0.0, 100.0)),
        memory_activity: parse_nvidia_smi_f64(c[2]).map(|v| v.clamp(0.0, 100.0)),
        dedicated_total: parse_nvidia_smi_u64(c[3]).map(|mib| mib * 1_048_576),
        dedicated_used: parse_nvidia_smi_u64(c[4]).map(|mib| mib * 1_048_576),
        temperature: parse_nvidia_smi_f64(c[5]),
        fan_percent: parse_nvidia_smi_f64(c[6]).map(|v| v.clamp(0.0, 100.0)),
        clock_mhz: parse_nvidia_smi_f64(c[7]),
        clock_max_mhz: parse_nvidia_smi_f64(c[8]),
        memory_clock_mhz: parse_nvidia_smi_f64(c[9]),
        board_power: parse_nvidia_smi_f64(c[10]),
        board_power_limit: parse_nvidia_smi_f64(c[11]),
        pcie_gen: parse_nvidia_smi_u32(c[12]),
        pcie_lanes: parse_nvidia_smi_u32(c[13]),
        throttle_mask: parse_nvidia_smi_field_str(c[14]).and_then(|s| parse_hex_u64(&s)),
    })
}

static NVIDIA_QUERY_IDX: OnceLock<usize> = OnceLock::new();

fn query_nvidia_smi(awake_bus_ids: &[String]) -> HashMap<String, NvidiaSmiRow> {
    let mut map = HashMap::new();
    if !Path::new("/usr/bin/nvidia-smi").exists() {
        return map;
    }
    const QUERIES: [&str; 2] = [
        "--query-gpu=pci.bus_id,name,driver_version,utilization.gpu,utilization.memory,memory.total,memory.used,temperature.gpu,fan.speed,clocks.current.graphics,clocks.max.graphics,clocks.current.memory,power.draw,enforced.power.limit,pcie.link.gen.current,pcie.link.width.current,clocks_event_reasons.active",
        "--query-gpu=pci.bus_id,name,driver_version,utilization.gpu,utilization.memory,memory.total,memory.used,temperature.gpu,fan.speed,clocks.current.graphics,clocks.max.graphics,clocks.current.memory,power.draw,power.limit,pcie.link.gen.current,pcie.link.width.current,clocks_throttle_reasons.active",
    ];
    let bus_filter = (!awake_bus_ids.is_empty()).then(|| awake_bus_ids.join(","));

    let run = |query: &str| {
        let mut cmd = Command::new("/usr/bin/nvidia-smi");
        if let Some(ids) = &bus_filter {
            cmd.args(["-i", ids]);
        }
        cmd.args([query, "--format=csv,noheader,nounits"])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .filter(|s| !s.trim().is_empty())
    };

    let stdout = if let Some(&idx) = NVIDIA_QUERY_IDX.get() {
        run(QUERIES[idx])
    } else if let Some(out) = run(QUERIES[0]) {
        let _ = NVIDIA_QUERY_IDX.set(0);
        Some(out)
    } else if let Some(out) = run(QUERIES[1]) {
        let _ = NVIDIA_QUERY_IDX.set(1);
        Some(out)
    } else {
        None
    };

    let Some(stdout) = stdout else {
        return map;
    };

    for line in stdout.lines() {
        if let Some(row) = parse_nvidia_smi_row(line) {
            map.insert(row.bus_id.clone(), row);
        }
    }
    map
}

fn map_fdinfo_engine(raw: &str) -> Option<&'static str> {
    let key = raw.trim().to_ascii_lowercase();
    match key.as_str() {
        "gfx" | "render" | "rcs" | "gpu" => Some("3D"),
        "compute" | "ccs" => Some("Compute"),
        "dma" | "copy" | "bcs" => Some("Copy"),
        "dec" | "video" | "vcs" => Some("Video Decode"),
        "enc" | "enc_1" => Some("Video Encode"),
        "jpeg" => Some("JPEG"),
        "vpe" | "video-enhance" | "vecs" => Some("Video Processing"),
        _ if key.starts_with("rcs") => Some("3D"),
        _ if key.starts_with("ccs") => Some("Compute"),
        _ if key.starts_with("bcs") => Some("Copy"),
        _ if key.starts_with("vcs") || key.starts_with("dec") => Some("Video Decode"),
        _ if key.starts_with("enc") => Some("Video Encode"),
        _ if key.starts_with("vecs") => Some("Video Processing"),
        _ if key.starts_with("jpeg") => Some("JPEG"),
        _ => None,
    }
}

fn parse_fdinfo(text: &str) -> Option<(String, String, ClientCounters)> {
    let mut pdev = None;
    let mut client_id = None;
    let mut counters = ClientCounters::default();

    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "drm-pdev" => {
                if !val.is_empty() {
                    pdev = Some(val.to_ascii_lowercase());
                }
            }
            "drm-client-id" => {
                if !val.is_empty() {
                    client_id = Some(val.to_owned());
                }
            }
            _ => {
                if let Some(eng) = key.strip_prefix("drm-engine-") {
                    if let Some(engine_name) =
                        eng.strip_prefix("capacity-").and_then(map_fdinfo_engine)
                    {
                        if let Ok(cap) = val.split_whitespace().next().unwrap_or("").parse::<u64>()
                            && cap > 0
                        {
                            *counters.capacity.entry(engine_name.to_owned()).or_insert(0) += cap;
                        }
                    } else if let Some(engine_name) = map_fdinfo_engine(eng)
                        && let Ok(ns) = val.split_whitespace().next().unwrap_or("").parse::<u64>()
                    {
                        *counters
                            .engine_ns
                            .entry(engine_name.to_owned())
                            .or_insert(0) += ns;
                    }
                } else if let Some(eng) = key.strip_prefix("drm-cycles-") {
                    if let Some(engine_name) = map_fdinfo_engine(eng)
                        && let Ok(cyc) = val.split_whitespace().next().unwrap_or("").parse::<u64>()
                    {
                        counters.cycles.entry(engine_name.to_owned()).or_default().0 += cyc;
                    }
                } else if let Some(eng) = key.strip_prefix("drm-total-cycles-")
                    && let Some(engine_name) = map_fdinfo_engine(eng)
                    && let Ok(tot) = val.split_whitespace().next().unwrap_or("").parse::<u64>()
                {
                    counters.cycles.entry(engine_name.to_owned()).or_default().1 += tot;
                }
            }
        }
    }

    Some((pdev?, client_id?, counters))
}

fn collect_fdinfo_clients() -> (
    BTreeMap<(String, String), ClientCounters>,
    BTreeMap<(String, String), Option<u32>>,
) {
    let mut clients = BTreeMap::new();
    let mut owners = BTreeMap::new();
    let Ok(proc_entries) = fs::read_dir("/proc") else {
        return (clients, owners);
    };
    for proc_entry in proc_entries.flatten() {
        let pid_name = proc_entry.file_name();
        let pid_str = pid_name.to_string_lossy();
        if pid_str.is_empty() || !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Some(pid) = pid_str.parse::<u32>().ok() else {
            continue;
        };
        let fd_dir = proc_entry.path().join("fd");
        let Ok(fds) = fs::read_dir(&fd_dir) else {
            continue;
        };
        for fd_entry in fds.flatten() {
            let Ok(target) = fs::read_link(fd_entry.path()) else {
                continue;
            };
            if !target.to_string_lossy().starts_with("/dev/dri/") {
                continue;
            }
            let fdinfo_path = proc_entry.path().join("fdinfo").join(fd_entry.file_name());
            let Ok(text) = fs::read_to_string(fdinfo_path) else {
                continue;
            };
            if let Some((pdev, client_id, counters)) = parse_fdinfo(&text) {
                let key = (pdev, client_id);
                owners
                    .entry(key.clone())
                    .and_modify(|owner| {
                        if *owner != Some(pid) {
                            *owner = None;
                        }
                    })
                    .or_insert(Some(pid));
                clients.entry(key).or_insert(counters);
            }
        }
    }
    (clients, owners)
}

fn compute_fdinfo_engine_utils(
    old_clients: &BTreeMap<(String, String), ClientCounters>,
    new_clients: &BTreeMap<(String, String), ClientCounters>,
    seconds: f64,
) -> HashMap<String, BTreeMap<String, f64>> {
    let mut per_gpu: HashMap<String, BTreeMap<String, f64>> = HashMap::new();
    if seconds <= 0.0 {
        return per_gpu;
    }

    for (key, new_c) in new_clients {
        let Some(old_c) = old_clients.get(key) else {
            continue;
        };
        let pdev = &key.0;
        let gpu_map = per_gpu.entry(pdev.clone()).or_default();

        for (engine, &new_ns) in &new_c.engine_ns {
            let Some(&old_ns) = old_c.engine_ns.get(engine) else {
                continue;
            };
            let Some(delta_ns) = new_ns.checked_sub(old_ns) else {
                continue;
            };
            let cap = new_c.capacity.get(engine).copied().unwrap_or(1).max(1) as f64;
            let pct = (delta_ns as f64 / (cap * seconds * 1_000_000_000.0)) * 100.0;
            *gpu_map.entry(engine.clone()).or_insert(0.0) += pct;
        }

        for (engine, &(new_cyc, new_tot)) in &new_c.cycles {
            let Some(&(old_cyc, old_tot)) = old_c.cycles.get(engine) else {
                continue;
            };
            let (Some(d_cyc), Some(d_tot)) =
                (new_cyc.checked_sub(old_cyc), new_tot.checked_sub(old_tot))
            else {
                continue;
            };
            if d_tot == 0 {
                continue;
            }
            let cap = new_c.capacity.get(engine).copied().unwrap_or(1).max(1) as f64;
            let pct = (d_cyc as f64 / (d_tot as f64 * cap)) * 100.0;
            *gpu_map.entry(engine.clone()).or_insert(0.0) += pct;
        }
    }

    for gpu_map in per_gpu.values_mut() {
        for val in gpu_map.values_mut() {
            *val = val.clamp(0.0, 100.0);
        }
    }
    per_gpu
}

/// Attribute only unshared DRM clients that existed in both samples.
pub fn process_utils(old: &State, new: &State, seconds: f64) -> BTreeMap<u32, f64> {
    let mut by_pid: BTreeMap<u32, BTreeMap<(String, String), ClientCounters>> = BTreeMap::new();
    for (key, counters) in &new.clients {
        if let Some(Some(pid)) = new.owners.get(key)
            && old.owners.get(key) == Some(&Some(*pid))
        {
            by_pid
                .entry(*pid)
                .or_default()
                .insert(key.clone(), counters.clone());
        }
    }
    by_pid
        .into_iter()
        .filter_map(|(pid, clients)| {
            let engines = compute_fdinfo_engine_utils(&old.clients, &clients, seconds);
            engines
                .values()
                .flat_map(|m| m.values().copied())
                .reduce(f64::max)
                .map(|v| (pid, v))
        })
        .collect()
}

fn engine_order_key(name: &str) -> (u8, &str) {
    let rank = match name {
        "3D" => 0,
        "Compute" => 1,
        "Copy" => 2,
        "Video Decode" => 3,
        "Video Encode" => 4,
        "Video Processing" => 5,
        "JPEG" => 6,
        _ => 7,
    };
    (rank, name)
}

fn merge_engines(
    gpu: &mut Gpu,
    driver_busy: Option<f64>,
    known_engines: Vec<String>,
    fdinfo_map: Option<&BTreeMap<String, f64>>,
    nvml_engines: Vec<(String, Option<f64>)>,
) {
    let mut engine_set: BTreeSet<String> = BTreeSet::new();
    for e in known_engines {
        engine_set.insert(e);
    }
    for (e, _) in &nvml_engines {
        engine_set.insert(e.clone());
    }
    if let Some(fd_map) = fdinfo_map {
        for e in fd_map.keys() {
            engine_set.insert(e.clone());
        }
    }
    if driver_busy.is_some() || engine_set.is_empty() {
        engine_set.insert("3D".into());
    }

    let mut ordered: Vec<String> = engine_set.into_iter().collect();
    ordered.sort_by(|a, b| engine_order_key(a).cmp(&engine_order_key(b)));

    let nvml_lookup: HashMap<String, Option<f64>> = nvml_engines.into_iter().collect();
    let mut values = BTreeMap::new();

    for eng in &ordered {
        if gpu.util_source == UtilSource::Nvml
            && let Some(&val) = nvml_lookup.get(eng)
        {
            if let Some(v) = val {
                values.insert(eng.clone(), v.clamp(0.0, 100.0));
            }
            continue;
        }
        if eng == "3D" {
            let fd_3d = fdinfo_map.and_then(|m| m.get("3D").copied());
            let val = match (driver_busy, fd_3d) {
                (Some(d), Some(f)) => {
                    if f > d {
                        gpu.util_source = UtilSource::Process;
                    } else {
                        gpu.util_source = UtilSource::Driver;
                    }
                    Some(d.max(f))
                }
                (Some(d), None) => {
                    gpu.util_source = UtilSource::Driver;
                    Some(d)
                }
                (None, Some(f)) => {
                    gpu.util_source = UtilSource::Process;
                    Some(f)
                }
                (None, None) => None,
            };
            if let Some(v) = val {
                values.insert(eng.clone(), v.clamp(0.0, 100.0));
            }
        } else {
            let fd_val = fdinfo_map.and_then(|m| m.get(eng).copied());
            if fd_val.is_some() && driver_busy.is_none() && gpu.util_source != UtilSource::Nvml {
                gpu.util_source = UtilSource::Process;
            }
            if let Some(v) = fd_val {
                values.insert(eng.clone(), v.clamp(0.0, 100.0));
            }
        }
    }

    gpu.engines = ordered;
    gpu.point.engines = values;

    let max_engine = gpu.point.engines.values().copied().reduce(f64::max);
    let overall = match (gpu.point.util, driver_busy, max_engine) {
        (Some(n), d, e) => Some(n.max(d.unwrap_or(0.0)).max(e.unwrap_or(0.0))),
        (None, Some(d), Some(e)) => Some(d.max(e)),
        (None, Some(d), None) => Some(d),
        (None, None, Some(e)) => Some(e),
        (None, None, None) => None,
    };
    gpu.point.util = overall.map(|v| v.clamp(0.0, 100.0));
}

pub fn collect(old: &[Gpu], old_state: &State, seconds: f64) -> (Vec<Gpu>, State) {
    let mut cards = enumerate_cards();
    let mut suspended_flags = Vec::with_capacity(cards.len());
    let mut awake_nvidia_bus_ids = Vec::new();
    let mut any_awake_nvidia = false;
    let mut any_awake_non_nvidia = false;

    for card in &cards {
        let status = read_trimmed(card.device_path.join("power/runtime_status"));
        let suspended = status == "suspended";
        if !suspended {
            if card.driver == "nvidia" {
                any_awake_nvidia = true;
                if let Some(slot) = &card.pci_slot {
                    awake_nvidia_bus_ids.push(slot.clone());
                }
            } else {
                any_awake_non_nvidia = true;
            }
        }
        suspended_flags.push(suspended);
    }

    let nvidia_map = if any_awake_nvidia {
        query_nvidia_smi(&awake_nvidia_bus_ids)
    } else {
        HashMap::new()
    };

    let (new_clients, owners, fdinfo_utils) = if any_awake_non_nvidia {
        let (clients, owners) = collect_fdinfo_clients();
        let utils = compute_fdinfo_engine_utils(&old_state.clients, &clients, seconds);
        (clients, owners, utils)
    } else {
        (BTreeMap::new(), BTreeMap::new(), HashMap::new())
    };

    let mut gpus = Vec::with_capacity(cards.len());

    for (card, suspended) in cards.iter_mut().zip(suspended_flags) {
        let old_gpu = old.iter().find(|g| g.id == card.id);
        let static_info = resolve_static(card, suspended, old_gpu);

        let mut gpu = Gpu {
            id: card.id.clone(),
            card: card.card.clone(),
            name: static_info
                .name
                .unwrap_or_else(|| vendor_fallback_name(card.vendor_id, &card.driver)),
            driver: card.driver.clone(),
            driver_version: static_info.driver_version,
            driver_date: static_info.driver_date,
            graphics_api: static_info.graphics_api,
            low_power: suspended,
            ..Default::default()
        };

        if suspended {
            gpu.dedicated_total = static_info.dedicated_total;
            gpu.shared_total = static_info.shared_total;
            gpu.engines = if static_info.engines.is_empty() {
                vec!["3D".into()]
            } else {
                static_info.engines
            };
            gpu.point.engines = BTreeMap::new();
            gpus.push(gpu);
            continue;
        }

        let mut driver_busy = None;
        let mut known_engines = Vec::new();
        if let Some(prev) = old_gpu {
            known_engines.extend(prev.engines.iter().cloned());
        }
        let mut nvml_engines = Vec::new();

        match card.driver.as_str() {
            "amdgpu" => collect_amdgpu(card, &mut gpu, &mut driver_busy, &mut known_engines),
            "i915" => collect_intel(card, &mut gpu, old_gpu, seconds, false),
            "xe" => collect_intel(card, &mut gpu, old_gpu, seconds, true),
            "nvidia" => {
                if let Some(row) = card
                    .pci_slot
                    .as_deref()
                    .and_then(|s| nvidia_map.get(&normalize_pci_bus_id(s)))
                {
                    if let Some(name) = &row.name {
                        gpu.name = name.clone();
                    }
                    if let Some(ver) = &row.driver_version {
                        gpu.driver_version = Some(ver.clone());
                    }
                    gpu.util_source = UtilSource::Nvml;
                    gpu.point.util = row.util;
                    driver_busy = row.util;
                    nvml_engines.push(("3D".into(), row.util));
                    gpu.details.memory_activity = row.memory_activity;
                    if let Some(tot) = row.dedicated_total {
                        gpu.dedicated_total = tot;
                    }
                    gpu.point.dedicated_used = row.dedicated_used;
                    gpu.temperature = row.temperature;
                    gpu.details.fan_percent = row.fan_percent;
                    gpu.clock_mhz = row.clock_mhz;
                    gpu.clock_max_mhz = row.clock_max_mhz;
                    gpu.memory_clock_mhz = row.memory_clock_mhz;
                    gpu.board_power = row.board_power;
                    if row.board_power.is_some() {
                        gpu.power_source = Some(NVML_BOARD_KEY.into());
                    }
                    gpu.board_power_limit = row.board_power_limit;
                    gpu.details.pcie_gen = row.pcie_gen;
                    gpu.details.pcie_lanes = row.pcie_lanes;
                    if let Some(mask) = row.throttle_mask {
                        gpu.details.policy = Some(Policy {
                            last_interval: false,
                            source: "NVIDIA NVML",
                            reasons: parse_nvml_policy_reasons(mask),
                        });
                    }
                    gpu.details.source = Some("NVIDIA NVML");
                }
            }
            _ => {
                let (pcie_gen, lanes) = read_sysfs_pcie_link(&card.device_path);
                gpu.details.pcie_gen = pcie_gen;
                gpu.details.pcie_lanes = lanes;
            }
        }

        if let (Some(power), Some(limit)) = (gpu.board_power, gpu.board_power_limit)
            && limit > 0.0
        {
            gpu.power_percent = Some((power / limit * 100.0).max(0.0));
        }
        gpu.point.board_power = gpu.board_power;

        let fd_map = card
            .pci_slot
            .as_deref()
            .and_then(|slot| fdinfo_utils.get(slot));
        merge_engines(&mut gpu, driver_busy, known_engines, fd_map, nvml_engines);

        cache_dynamic_static(&card.id, &gpu);
        gpus.push(gpu);
    }

    (
        gpus,
        State {
            clients: new_clients,
            owners,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_watts_gigabytes_clock_pcie_and_ceiling() {
        assert_eq!(watts(0.0), "0.0");
        assert_eq!(watts(0.0124), "0.012");
        assert_eq!(watts(0.9994), "0.999");
        assert_eq!(watts(7.44), "7.4");
        assert_eq!(watts(12.3), "12");
        assert_eq!(watts(12.6), "13");

        assert_eq!(gigabytes(0), "0.0");
        assert_eq!(gigabytes(8 * 1_073_741_824), "8.0");
        assert_eq!(gigabytes(3_364_483_072), "3.1");

        assert_eq!(clock_mhz(800.0), "800");
        assert_eq!(clock_mhz(2700.0), "2,700");
        assert_eq!(clock_mhz(1900.5), "1,900.5");
        assert_eq!(clock_mhz(999.96), "1,000");

        assert_eq!(pcie_link_text(Some(4), Some(8)).as_deref(), Some("Gen4 ×8"));
        assert_eq!(pcie_link_text(Some(4), None).as_deref(), Some("Gen4"));
        assert_eq!(pcie_link_text(None, Some(8)).as_deref(), Some("×8"));
        assert_eq!(pcie_link_text(None, None), None);

        assert_eq!(power_ceiling(0.0), 5.0);
        assert_eq!(power_ceiling(0.1), 5.0);
        assert_eq!(power_ceiling(12.0), 15.0);
        assert_eq!(power_ceiling(130.0), 130.0);
        assert_eq!(power_ceiling(130.1), 135.0);
    }

    #[test]
    fn formats_unix_civil_date() {
        assert_eq!(format_unix_date(0), "1970-01-01");
        assert_eq!(format_unix_date(1_734_270_600), "2024-12-15");
        assert_eq!(format_unix_date(1_709_164_800), "2024-02-29");
    }

    #[test]
    fn parses_pp_dpm_sclk_and_pcie() {
        let sclk = "0: 300Mhz \n1: 0Mhz *\n2: 1900Mhz \n";
        assert_eq!(parse_pp_dpm_freq(sclk), (Some(0.0), Some(1900.0)));

        let sclk_active = "0: 300Mhz \n1: 1500Mhz *\n2: 1900Mhz \n";
        assert_eq!(parse_pp_dpm_freq(sclk_active), (Some(1500.0), Some(1900.0)));

        let pcie = "0: 2.5GT/s, x8 81Mhz \n1: 16.0GT/s, x8 619Mhz *\n";
        assert_eq!(parse_pp_dpm_pcie(pcie), (Some(4), Some(8)));

        let pcie_spaced = "0: 2.5 GT/s, x4\n1: 16.0 GT/s, x16 *\n";
        assert_eq!(parse_pp_dpm_pcie(pcie_spaced), (Some(4), Some(16)));
    }

    #[test]
    fn looks_up_amdgpu_ids_with_header_and_hex_revisions() {
        let text = "\
# List of AMDGPU IDs
#
1.0.0
731F,\t00,\tAMD Radeon RX 5700 XT
7340,\tC5,\tAMD Radeon RX 5500 XT
";
        assert_eq!(
            lookup_amdgpu_ids_str(text, 0x731F, "0x0").as_deref(),
            Some("AMD Radeon RX 5700 XT")
        );
        assert_eq!(
            lookup_amdgpu_ids_str(text, 0x7340, "0xc5").as_deref(),
            Some("AMD Radeon RX 5500 XT")
        );
        assert_eq!(lookup_amdgpu_ids_str(text, 0x7340, "0x01"), None);
    }

    #[test]
    fn parses_navi14_v1_3_gpu_metrics_payload() {
        // Real Navi 14 RX 5500 XT v1_3 binary layout (120 bytes = 0x78)
        let mut buf = vec![0xFFu8; 0x78];
        buf[0..2].copy_from_slice(&(0x78u16).to_le_bytes());
        buf[2] = 1; // format_revision = 1
        buf[3] = 3; // content_revision = 3
        buf[0x04..0x06].copy_from_slice(&44u16.to_le_bytes()); // edge = 44 C
        buf[0x06..0x08].copy_from_slice(&47u16.to_le_bytes()); // hotspot = 47 C
        buf[0x08..0x0A].copy_from_slice(&0u16.to_le_bytes()); // mem = 0 (unsupported on Navi 14)
        buf[0x0A..0x0C].copy_from_slice(&0u16.to_le_bytes()); // vrgfx = 0
        buf[0x0C..0x0E].copy_from_slice(&0u16.to_le_bytes()); // vrsoc = 0
        buf[0x0E..0x10].copy_from_slice(&0u16.to_le_bytes()); // vrmem = 0
        buf[0x10..0x12].copy_from_slice(&15u16.to_le_bytes()); // average_gfx_activity = 15%
        buf[0x12..0x14].copy_from_slice(&3u16.to_le_bytes()); // average_umc_activity = 3%
        buf[0x16..0x18].copy_from_slice(&12u16.to_le_bytes()); // average_socket_power = 12 W
        buf[0x28..0x2A].copy_from_slice(&1450u16.to_le_bytes()); // average_gfxclk = 1450 MHz
        buf[0x36..0x38].copy_from_slice(&1500u16.to_le_bytes()); // current_gfxclk = 1500 MHz
        buf[0x3A..0x3C].copy_from_slice(&875u16.to_le_bytes()); // current_uclk = 875 MHz
        buf[0x4A..0x4C].copy_from_slice(&8u16.to_le_bytes()); // pcie_link_width = 8
        buf[0x4C..0x4E].copy_from_slice(&160u16.to_le_bytes()); // pcie_link_speed = 16.0 GT/s -> Gen4
        buf[0x6A..0x6C].copy_from_slice(&750u16.to_le_bytes()); // voltage_gfx = 750 mV
        buf[0x6C..0x6E].copy_from_slice(&1350u16.to_le_bytes()); // voltage_mem = 1350 mV
        buf[0x70..0x78].copy_from_slice(&0u64.to_le_bytes()); // indep_throttle_status = 0

        let m = parse_amd_gpu_metrics(&buf).expect("valid v1_3 payload");
        assert_eq!(m.temperature_edge, Some(44.0));
        assert_eq!(m.temperature_hotspot, Some(47.0));
        assert_eq!(m.temperature_mem, None);
        assert_eq!(m.temperature_vrgfx, None);
        assert_eq!(m.temperature_vrsoc, None);
        assert_eq!(m.temperature_vrmem, None);
        assert_eq!(m.average_gfx_activity, Some(15.0));
        assert_eq!(m.average_umc_activity, Some(3.0));
        assert_eq!(m.average_socket_power, Some(12.0));
        assert_eq!(m.average_gfxclk_mhz, Some(1450.0));
        assert_eq!(m.current_gfxclk_mhz, Some(1500.0));
        assert_eq!(m.current_uclk_mhz, Some(875.0));
        assert_eq!(m.pcie_lanes, Some(8));
        assert_eq!(m.pcie_gen, Some(4));
        assert_eq!(
            pcie_link_text(m.pcie_gen, m.pcie_lanes).as_deref(),
            Some("Gen4 ×8")
        );
        assert_eq!(m.voltage_gfx_mv, Some(750));
        assert_eq!(m.voltage_mem_mv, Some(1350.0));
        assert_eq!(m.indep_throttle_status, Some(0));
        assert!(parse_amd_indep_throttle_reasons(0).is_empty());

        // Multi-bit active indep_throttle_status
        let bits = (1u64 << 0) | (1u64 << 17) | (1u64 << 33) | (1u64 << 50);
        buf[0x70..0x78].copy_from_slice(&bits.to_le_bytes());
        let m2 = parse_amd_gpu_metrics(&buf).expect("valid v1_3 payload");
        assert_eq!(
            parse_amd_indep_throttle_reasons(m2.indep_throttle_status.unwrap()),
            vec!["power", "current", "thermal", "otherPolicy"]
        );
    }

    #[test]
    fn parses_v1_4_and_v1_5_gpu_metrics_payloads() {
        let mut buf14 = vec![0xFFu8; 0x120];
        buf14[0..2].copy_from_slice(&(0x120u16).to_le_bytes());
        buf14[2] = 1;
        buf14[3] = 4;
        buf14[0x04..0x06].copy_from_slice(&68u16.to_le_bytes()); // hotspot
        buf14[0x06..0x08].copy_from_slice(&72u16.to_le_bytes()); // mem
        buf14[0x08..0x0A].copy_from_slice(&55u16.to_le_bytes()); // vrsoc
        buf14[0x0A..0x0C].copy_from_slice(&210u16.to_le_bytes()); // curr_socket_power
        buf14[0x0C..0x0E].copy_from_slice(&88u16.to_le_bytes()); // avg_gfx_activity
        buf14[0x0E..0x10].copy_from_slice(&34u16.to_le_bytes()); // avg_umc_activity
        buf14[0x30..0x32].copy_from_slice(&16u16.to_le_bytes()); // pcie_link_width
        buf14[0x32..0x34].copy_from_slice(&160u16.to_le_bytes()); // pcie_link_speed -> Gen4
        buf14[0xF0..0xF2].copy_from_slice(&2450u16.to_le_bytes()); // current_gfxclk[0]
        buf14[0x118..0x11A].copy_from_slice(&1250u16.to_le_bytes()); // current_uclk

        let m14 = parse_amd_gpu_metrics(&buf14).expect("valid v1_4 payload");
        assert_eq!(m14.temperature_hotspot, Some(68.0));
        assert_eq!(m14.temperature_mem, Some(72.0));
        assert_eq!(m14.temperature_vrsoc, Some(55.0));
        assert_eq!(m14.average_socket_power, Some(210.0));
        assert_eq!(m14.average_gfx_activity, Some(88.0));
        assert_eq!(m14.average_umc_activity, Some(34.0));
        assert_eq!(m14.pcie_lanes, Some(16));
        assert_eq!(m14.pcie_gen, Some(4));
        assert_eq!(m14.current_gfxclk_mhz, Some(2450.0));
        assert_eq!(m14.current_uclk_mhz, Some(1250.0));

        let mut buf15 = vec![0xFFu8; 0x168];
        buf15[0..2].copy_from_slice(&(0x168u16).to_le_bytes());
        buf15[2] = 1;
        buf15[3] = 5;
        buf15[0x04..0x06].copy_from_slice(&71u16.to_le_bytes());
        buf15[0x06..0x08].copy_from_slice(&76u16.to_le_bytes());
        buf15[0x08..0x0A].copy_from_slice(&59u16.to_le_bytes());
        buf15[0x0A..0x0C].copy_from_slice(&260u16.to_le_bytes());
        buf15[0x0C..0x0E].copy_from_slice(&91u16.to_le_bytes());
        buf15[0x0E..0x10].copy_from_slice(&40u16.to_le_bytes());
        buf15[0x70..0x72].copy_from_slice(&16u16.to_le_bytes()); // pcie_link_width
        buf15[0x72..0x74].copy_from_slice(&320u16.to_le_bytes()); // pcie_link_speed -> Gen5
        buf15[0x138..0x13A].copy_from_slice(&2620u16.to_le_bytes()); // current_gfxclk[0]
        buf15[0x160..0x162].copy_from_slice(&1300u16.to_le_bytes()); // current_uclk

        let m15 = parse_amd_gpu_metrics(&buf15).expect("valid v1_5 payload");
        assert_eq!(m15.temperature_hotspot, Some(71.0));
        assert_eq!(m15.temperature_mem, Some(76.0));
        assert_eq!(m15.temperature_vrsoc, Some(59.0));
        assert_eq!(m15.average_socket_power, Some(260.0));
        assert_eq!(m15.average_gfx_activity, Some(91.0));
        assert_eq!(m15.average_umc_activity, Some(40.0));
        assert_eq!(m15.pcie_lanes, Some(16));
        assert_eq!(m15.pcie_gen, Some(5));
        assert_eq!(m15.current_gfxclk_mhz, Some(2620.0));
        assert_eq!(m15.current_uclk_mhz, Some(1300.0));
    }

    #[test]
    fn parses_apu_v2_0_v2_2_v2_3_and_v2_4_gpu_metrics_payloads() {
        // Real 128-byte (0x80) v2_2 layout with indep_throttle_status at 0x78
        let mut buf = vec![0xFFu8; 0x80];
        buf[0..2].copy_from_slice(&(0x80u16).to_le_bytes());
        buf[2] = 2; // format_revision = 2 (APU)
        buf[3] = 2; // content_revision = 2
        buf[0x04..0x06].copy_from_slice(&5230u16.to_le_bytes()); // 52.30 C
        buf[0x1C..0x1E].copy_from_slice(&4567u16.to_le_bytes()); // 45.67 %
        buf[0x28..0x2A].copy_from_slice(&15400u16.to_le_bytes()); // average_socket_power = 15.4 W
        buf[0x40..0x42].copy_from_slice(&1200u16.to_le_bytes()); // avg gfxclk 1200 MHz
        buf[0x4C..0x4E].copy_from_slice(&1600u16.to_le_bytes()); // cur gfxclk 1600 MHz
        buf[0x50..0x52].copy_from_slice(&2400u16.to_le_bytes()); // cur uclk 2400 MHz
        buf[0x78..0x80].copy_from_slice(&(1u64 << 32).to_le_bytes()); // thermal throttle at 0x78

        let m = parse_amd_gpu_metrics(&buf).expect("valid 128-byte v2_2 payload");
        assert_eq!(m.temperature_edge, Some(52.3));
        assert_eq!(m.average_gfx_activity, Some(45.67));
        assert_eq!(m.average_socket_power, Some(15.4));
        assert_eq!(m.average_gfxclk_mhz, Some(1200.0));
        assert_eq!(m.current_gfxclk_mhz, Some(1600.0));
        assert_eq!(m.current_uclk_mhz, Some(2400.0));
        assert_eq!(
            parse_amd_indep_throttle_reasons(m.indep_throttle_status.unwrap()),
            vec!["thermal"]
        );

        // Prefer average_gfx_power (0x2E) over average_socket_power (0x28) when != u16::MAX
        buf[0x2E..0x30].copy_from_slice(&8500u16.to_le_bytes());
        let m_gfx_pwr = parse_amd_gpu_metrics(&buf).expect("valid v2_2 with gfx power");
        assert_eq!(m_gfx_pwr.average_socket_power, Some(8.5));

        // v2_0 (120 bytes = 0x78) puts system_clock_counter at 0x08 (4B padding at 0x04)
        let mut buf20 = vec![0xFFu8; 0x78];
        buf20[0..2].copy_from_slice(&(0x78u16).to_le_bytes());
        buf20[2] = 2;
        buf20[3] = 0;
        buf20[0x10..0x12].copy_from_slice(&4900u16.to_le_bytes()); // temperature_gfx
        buf20[0x28..0x2A].copy_from_slice(&4250u16.to_le_bytes()); // average_gfx_activity (42.5%)
        buf20[0x2C..0x2E].copy_from_slice(&14000u16.to_le_bytes()); // socket_power
        buf20[0x32..0x34].copy_from_slice(&6200u16.to_le_bytes()); // gfx_power preferred
        buf20[0x44..0x46].copy_from_slice(&1100u16.to_le_bytes());
        buf20[0x50..0x52].copy_from_slice(&1350u16.to_le_bytes());
        buf20[0x54..0x56].copy_from_slice(&1600u16.to_le_bytes());
        let m20 = parse_amd_gpu_metrics(&buf20).expect("valid v2_0 payload");
        assert_eq!(m20.temperature_edge, Some(49.0));
        assert_eq!(m20.average_gfx_activity, Some(42.5));
        assert_eq!(m20.average_socket_power, Some(6.2));
        assert_eq!(m20.average_gfxclk_mhz, Some(1100.0));
        assert_eq!(m20.current_gfxclk_mhz, Some(1350.0));
        assert_eq!(m20.current_uclk_mhz, Some(1600.0));

        // v2_3 / v2_4: indep_throttle_status at 0x78; non-zero temperatures at 0x80..0x88 must NOT be misread
        for rev in [3u8, 4u8] {
            let mut buf_later = vec![0xFFu8; 0xB0];
            buf_later[0..2].copy_from_slice(&(0xB0u16).to_le_bytes());
            buf_later[2] = 2;
            buf_later[3] = rev;
            buf_later[0x78..0x80].copy_from_slice(&0u64.to_le_bytes());
            buf_later[0x80..0x88].copy_from_slice(&0x5123_4567_89AB_CDEFu64.to_le_bytes());
            let parsed = parse_amd_gpu_metrics(&buf_later).expect("valid v2_3/v2_4 payload");
            assert_eq!(parsed.temperature_edge, None);
            assert_eq!(parsed.average_gfx_activity, None);
            assert_eq!(parsed.average_socket_power, None);
            assert_eq!(parsed.indep_throttle_status, Some(0));
        }
    }

    #[test]
    fn parses_fdinfo_amdgpu_and_xe_and_deduplicates_and_handles_exit() {
        let fd_amd = "\
drm-driver:\tamdgpu
drm-client-id:\t230
drm-pdev:\t0000:09:00.0
drm-engine-gfx:\t1000000000 ns
drm-engine-compute:\t500000000 ns
drm-engine-capacity-gfx:\t1
";
        let fd_xe = "\
drm-driver:\txe
drm-client-id:\t42
drm-pdev:\t0000:00:02.0
drm-cycles-rcs:\t1000
drm-total-cycles-rcs:\t4000
drm-cycles-bcs:\t500
drm-total-cycles-bcs:\t4000
";
        let (p1, c1, cnt1) = parse_fdinfo(fd_amd).unwrap();
        let (p2, c2, cnt2) = parse_fdinfo(fd_xe).unwrap();

        let mut old_clients = BTreeMap::new();
        old_clients.insert(
            (p1.clone(), c1.clone()),
            ClientCounters {
                engine_ns: BTreeMap::from([
                    ("3D".into(), 500_000_000),
                    ("Compute".into(), 250_000_000),
                ]),
                cycles: BTreeMap::new(),
                capacity: BTreeMap::from([("3D".into(), 1)]),
            },
        );
        old_clients.insert(
            (p2.clone(), c2.clone()),
            ClientCounters {
                engine_ns: BTreeMap::new(),
                cycles: BTreeMap::from([("3D".into(), (500, 2000)), ("Copy".into(), (500, 2000))]),
                capacity: BTreeMap::new(),
            },
        );
        // Exited client present in old_clients, absent in new_clients
        old_clients.insert(
            ("0000:09:00.0".into(), "999".into()),
            ClientCounters {
                engine_ns: BTreeMap::from([("3D".into(), 9_000_000_000)]),
                cycles: BTreeMap::new(),
                capacity: BTreeMap::new(),
            },
        );

        let mut new_clients = BTreeMap::new();
        // Deduplication check: same (pdev, client_id) inserted via entry().or_insert()
        new_clients.entry((p1.clone(), c1.clone())).or_insert(cnt1);
        new_clients
            .entry((p1.clone(), c1))
            .or_insert_with(|| unreachable!());
        new_clients.entry((p2, c2)).or_insert(cnt2);
        // Newly spawned client absent in old_clients
        new_clients.insert(
            ("0000:09:00.0".into(), "777".into()),
            ClientCounters {
                engine_ns: BTreeMap::from([("3D".into(), 5_000_000_000)]),
                cycles: BTreeMap::new(),
                capacity: BTreeMap::new(),
            },
        );

        let utils = compute_fdinfo_engine_utils(&old_clients, &new_clients, 1.0);
        let amd = &utils["0000:09:00.0"];
        assert!((amd["3D"] - 50.0).abs() < 1e-6);
        assert!((amd["Compute"] - 25.0).abs() < 1e-6);

        let xe = &utils["0000:00:02.0"];
        assert!((xe["3D"] - 25.0).abs() < 1e-6);
        assert!((xe["Copy"] - 0.0).abs() < 1e-6);
    }

    #[test]
    fn process_utilization_excludes_shared_and_new_clients() {
        let key = ("0000:01:00.0".to_owned(), "1".to_owned());
        let shared = ("0000:01:00.0".to_owned(), "2".to_owned());
        let new = ("0000:01:00.0".to_owned(), "3".to_owned());
        let counter = |ns| ClientCounters {
            engine_ns: BTreeMap::from([("3D".into(), ns)]),
            ..Default::default()
        };
        let old = State {
            clients: BTreeMap::from([
                (key.clone(), counter(100_000_000)),
                (shared.clone(), counter(0)),
            ]),
            owners: BTreeMap::from([(key.clone(), Some(12)), (shared.clone(), None)]),
        };
        let current = State {
            clients: BTreeMap::from([
                (key.clone(), counter(350_000_000)),
                (shared.clone(), counter(500_000_000)),
                (new.clone(), counter(500_000_000)),
            ]),
            owners: BTreeMap::from([(key, Some(12)), (shared, None), (new, Some(13))]),
        };
        assert_eq!(
            process_utils(&old, &current, 1.),
            BTreeMap::from([(12, 25.)])
        );
    }

    #[test]
    fn divides_fdinfo_cycles_by_engine_capacity() {
        let fd_old = "\
drm-driver:\txe
drm-client-id:\t99
drm-pdev:\t0000:00:02.0
drm-cycles-rcs:\t1000
drm-total-cycles-rcs:\t4000
drm-engine-capacity-rcs:\t2
";
        let fd_new = "\
drm-driver:\txe
drm-client-id:\t99
drm-pdev:\t0000:00:02.0
drm-cycles-rcs:\t3000
drm-total-cycles-rcs:\t8000
drm-engine-capacity-rcs:\t2
";
        let (p, c, cnt_old) = parse_fdinfo(fd_old).unwrap();
        let (_, _, cnt_new) = parse_fdinfo(fd_new).unwrap();
        let old_clients = BTreeMap::from([((p.clone(), c.clone()), cnt_old)]);
        let new_clients = BTreeMap::from([((p.clone(), c), cnt_new)]);
        let utils = compute_fdinfo_engine_utils(&old_clients, &new_clients, 1.0);
        // d_cyc = 2000, d_tot = 4000, cap = 2 => 2000 / (4000 * 2) * 100 = 25%
        assert!((utils[&p]["3D"] - 25.0).abs() < 1e-6);
    }

    #[test]
    fn upgrades_suspended_static_cache_once_gpu_wakes() {
        let dir = std::env::temp_dir().join(format!("argus-gpu-cache-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut card = CardEntry {
            index: 0,
            card: "card0".into(),
            card_path: dir.clone(),
            device_path: dir.clone(),
            id: "0000:03:00.0".into(),
            driver: "amdgpu".into(),
            pci_slot: Some("0000:03:00.0".into()),
            vendor_id: Some(0x1002),
            device_id: Some(0x73FF),
            revision_hex: None,
            boot_vga: false,
            has_pci: true,
        };
        let mut cache = StaticCache {
            vulkan: Some(vec![VulkanDevice {
                vendor_id: 0x1002,
                device_id: 0x73FF,
                device_type: "PHYSICAL_DEVICE_TYPE_DISCRETE_GPU".into(),
                device_name: "AMD Radeon RX 6600 (RADV NAVI23)".into(),
                api_version: "1.3.274".into(),
                driver_info: "Mesa 24.0.5 - RADV".into(),
                device_uuid: None,
            }]),
            gpus: HashMap::new(),
        };

        // Tick 1: GPU is suspended at boot, resolves fallback without Vulkan
        let suspended_entry = resolve_static_in(&mut cache, &mut card, true, None);
        assert!(!suspended_entry.resolved_awake);
        assert!(card.revision_hex.is_none());

        // Tick 2: GPU wakes up, revision file exists -> upgrades metadata via Vulkan and marks resolved_awake
        fs::write(dir.join("revision"), "0xc7\n").unwrap();
        let awake_entry = resolve_static_in(&mut cache, &mut card, false, None);
        assert!(awake_entry.resolved_awake);
        assert_eq!(card.revision_hex.as_deref(), Some("0xc7"));
        assert_eq!(
            awake_entry.graphics_api.as_ref().map(|(_, v)| v.as_str()),
            Some("1.3.274")
        );
        assert_eq!(
            awake_entry.driver_version.as_deref(),
            Some("Mesa 24.0.5 (amdgpu)")
        );

        // Tick 3: Fast path hits cache without re-reading sysfs revision
        card.revision_hex = None;
        let _ = fs::remove_file(dir.join("revision"));
        let cached_entry = resolve_static_in(&mut cache, &mut card, false, None);
        assert!(cached_entry.resolved_awake);
        assert!(card.revision_hex.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_nvidia_smi_csv_and_normalizes_bus_id() {
        assert_eq!(normalize_pci_bus_id("00000000:01:00.0"), "0000:01:00.0");
        assert_eq!(normalize_pci_bus_id("0000:09:00.0"), "0000:09:00.0");

        let line = "00000000:01:00.0, NVIDIA GeForce RTX 4080, 550.120, 42, 18, 16376, 4096, 54, 35, 2505, 2850, 11201, 145.6, 320.0, 4, 16, 0x0000000000000004";
        let row = parse_nvidia_smi_row(line).expect("valid nvidia-smi row");
        assert_eq!(row.bus_id, "0000:01:00.0");
        assert_eq!(row.name.as_deref(), Some("NVIDIA GeForce RTX 4080"));
        assert_eq!(row.driver_version.as_deref(), Some("550.120"));
        assert_eq!(row.util, Some(42.0));
        assert_eq!(row.memory_activity, Some(18.0));
        assert_eq!(row.dedicated_total, Some(16376 * 1_048_576));
        assert_eq!(row.dedicated_used, Some(4096 * 1_048_576));
        assert_eq!(row.temperature, Some(54.0));
        assert_eq!(row.fan_percent, Some(35.0));
        assert_eq!(row.clock_mhz, Some(2505.0));
        assert_eq!(row.clock_max_mhz, Some(2850.0));
        assert_eq!(row.memory_clock_mhz, Some(11201.0));
        assert_eq!(row.board_power, Some(145.6));
        assert_eq!(row.board_power_limit, Some(320.0));
        assert_eq!(row.pcie_gen, Some(4));
        assert_eq!(row.pcie_lanes, Some(16));
        assert_eq!(row.throttle_mask, Some(4));
        assert_eq!(parse_nvml_policy_reasons(4), vec!["power"]);
        assert_eq!(parse_nvml_policy_reasons(0x64), vec!["power", "thermal"]);
        assert!(parse_nvml_policy_reasons(0).is_empty());
    }

    #[test]
    fn live_host_smoke_collect() {
        let (gpus1, state1) = collect(&[], &State::default(), 1.0);
        let (gpus2, _state2) = collect(&gpus1, &state1, 1.0);
        for gpu in &gpus2 {
            println!(
                "live GPU: card={} id={} name={} driver={} util={:?} vram={}/{} gtt={}/{} temp={:?} hotspot={:?} clock={:?} max_clock={:?} power={:?} pcie={:?} policy={:?}",
                gpu.card,
                gpu.id,
                gpu.name,
                gpu.driver,
                gpu.point.util,
                gpu.point.dedicated_used.unwrap_or(0),
                gpu.dedicated_total,
                gpu.point.shared_used.unwrap_or(0),
                gpu.shared_total,
                gpu.temperature,
                gpu.details.hotspot_c,
                gpu.clock_mhz,
                gpu.clock_max_mhz,
                gpu.board_power,
                pcie_link_text(gpu.details.pcie_gen, gpu.details.pcie_lanes),
                gpu.details.policy
            );
            assert!(!gpu.id.is_empty());
            assert!(!gpu.name.is_empty());
            assert!(!gpu.engines.is_empty());
            if let Some(u) = gpu.point.util {
                assert!(u.is_finite() && (0.0..=100.0).contains(&u));
            }
            for (eng, &val) in &gpu.point.engines {
                assert!(!eng.is_empty());
                assert!(val.is_finite() && (0.0..=100.0).contains(&val));
            }
        }
    }
}

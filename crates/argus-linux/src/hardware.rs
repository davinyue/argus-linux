use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
pub struct Hardware {
    pub telemetry: crate::cpu::Cpu,
    pub cpu: String,
    pub cores: usize,
    pub sockets: usize,
    pub logical: usize,
    pub speed: String,
    pub base: String,
    pub cache: [u64; 3],
    pub gpu: String,
    pub busy: Option<f64>,
    pub temperature: String,
    pub gpu_temp: String,
    pub watts: String,
    pub gpu_power: String,
    pub gpus: Vec<crate::gpu::Gpu>,
    pub gpu_state: crate::gpu::State,
    pub disks: BTreeMap<String, crate::disk::Disk>,
    pub nics: Vec<crate::network::Adapter>,
    pub battery: Option<f64>,
    pub uptime: String,
    pub cached: String,
    pub slab: String,
    pub cached_kib: Option<u64>,
    pub slab_kib: Option<u64>,
    pub handles: String,
}
fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_owned()
}
fn num(path: impl AsRef<Path>) -> Option<f64> {
    read(path).parse().ok()
}
fn collect_battery() -> Option<f64> {
    collect_battery_from(Path::new("/sys/class/power_supply"))
}

fn collect_battery_from(dir: &Path) -> Option<f64> {
    let mut lowest: Option<f64> = None;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if read(path.join("type")) != "Battery" {
            continue;
        }
        if read(path.join("scope")) == "Device" {
            continue;
        }
        if read(path.join("present")) == "0" {
            continue;
        }
        let Some(cap) = num(path.join("capacity")) else {
            continue;
        };
        if cap.is_finite() && (0.0..=100.0).contains(&cap) {
            lowest = Some(lowest.map_or(cap, |cur| cur.min(cap)));
        }
    }
    lowest
}
fn unit(v: Option<f64>, suffix: &str) -> String {
    v.map_or_else(|| "—".into(), |x| format!("{x:.1} {suffix}"))
}
impl Hardware {
    pub fn collect(mem: &str, old: &Self, stat: &str, net_dev: &str, seconds: f64) -> Self {
        let mut h = Self::default();
        let info = read("/proc/cpuinfo");
        let mut cores = BTreeSet::new();
        let mut sockets = BTreeSet::new();
        let mut speed = 0.;
        for cpu in info.split("\n\n") {
            let get = |key: &str| {
                cpu.lines()
                    .filter_map(|l| l.split_once(':'))
                    .find(|(k, _)| k.trim() == key)
                    .map(|(_, v)| v.trim())
                    .unwrap_or("")
            };
            if get("processor").is_empty() {
                continue;
            }
            h.logical += 1;
            if h.cpu.is_empty() {
                h.cpu = get("model name").to_owned();
                let c = &mut h.telemetry;
                c.vendor = get("vendor_id").into();
                c.microcode = get("microcode").into();
                let hex = |k| {
                    get(k)
                        .parse::<u32>()
                        .map(|n| format!("0x{n:X}"))
                        .unwrap_or("—".into())
                };
                c.identity = format!(
                    "{} / {} / {}",
                    hex("cpu family"),
                    hex("model"),
                    get("stepping")
                );
                c.flags = get("flags")
                    .split_whitespace()
                    .filter(|f| {
                        matches!(
                            *f,
                            "sse"
                                | "sse2"
                                | "pni"
                                | "ssse3"
                                | "sse4_1"
                                | "sse4_2"
                                | "avx"
                                | "avx2"
                                | "aes"
                                | "sha_ni"
                                | "bmi1"
                                | "bmi2"
                                | "adx"
                                | "fma"
                                | "f16c"
                                | "popcnt"
                                | "pclmulqdq"
                                | "vaes"
                                | "vpclmulqdq"
                                | "sse4a"
                                | "abm"
                                | "svm"
                                | "vmx"
                        ) || f.starts_with("avx512")
                    })
                    .map(|f| match f {
                        "pni" => "SSE3".into(),
                        "abm" => "LZCNT".into(),
                        "sha_ni" => "SHA".into(),
                        _ => f.replace("sse4_", "sse4.").to_uppercase(),
                    })
                    .collect();
            }
            if let Ok(id) = get("processor").parse::<usize>() {
                h.telemetry.logical.insert(
                    id,
                    crate::cpu::Thread {
                        core: (
                            get("physical id").parse().unwrap_or(0),
                            get("core id").parse().unwrap_or(id),
                        ),
                        mhz: get("cpu MHz").parse().ok(),
                        ..Default::default()
                    },
                );
            }
            speed += get("cpu MHz").parse::<f64>().unwrap_or_default();
            sockets.insert(get("physical id"));
            cores.insert((get("physical id"), get("core id")));
        }
        h.speed = if speed > 0. {
            format!("{:.2} GHz", speed / h.logical as f64 / 1000.)
        } else {
            "—".into()
        };
        h.base = num("/sys/devices/system/cpu/cpu0/cpufreq/base_frequency")
            .map(|n| format!("{:.2} GHz", n / 1e6))
            .or_else(|| {
                num("/sys/devices/system/cpu/cpu0/acpi_cppc/nominal_freq")
                    .map(|n| format!("{:.2} GHz", n / 1000.))
            })
            .unwrap_or("—".into());
        h.sockets = sockets.len();
        h.cores = cores.len();
        if old.logical == h.logical {
            h.cache = old.cache;
        } else {
            let mut seen = BTreeSet::new();
            for i in 0..h.logical {
                for dir in fs::read_dir(format!("/sys/devices/system/cpu/cpu{i}/cache"))
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    let p = dir.path();
                    let level = read(p.join("level")).parse::<usize>().unwrap_or_default();
                    if (1..=3).contains(&level)
                        && seen.insert((
                            level,
                            read(p.join("type")),
                            read(p.join("shared_cpu_list")),
                        ))
                    {
                        h.cache[level - 1] += read(p.join("size"))
                            .trim_end_matches('K')
                            .parse::<u64>()
                            .unwrap_or_default();
                    }
                }
            }
        }
        h.disks = crate::disk::Disk::collect(&old.disks, seconds);
        h.nics = crate::network::Adapter::collect(&old.nics, net_dev, seconds);
        h.battery = collect_battery();
        for dir in fs::read_dir("/sys/class/hwmon")
            .into_iter()
            .flatten()
            .flatten()
        {
            let p = dir.path();
            let t = unit(num(p.join("temp1_input")).map(|v| v / 1000.), "°C");
            let power = unit(
                num(p.join("power1_average"))
                    .or_else(|| num(p.join("power1_input")))
                    .map(|v| v / 1e6),
                "W",
            );
            match read(p.join("name")).as_str() {
                "k10temp" | "coretemp" => {
                    h.telemetry.driver = read(p.join("name"));
                    for file in fs::read_dir(&p).into_iter().flatten().flatten() {
                        let file = file.file_name().to_string_lossy().into_owned();
                        if file.starts_with("temp")
                            && let Some(key) = file.strip_suffix("_input")
                            && let Some(value) = num(p.join(&file))
                        {
                            let name = read(p.join(format!("{key}_label")));
                            h.telemetry.sensors.push((
                                if name.is_empty() { key.into() } else { name },
                                value / 1000.,
                            ));
                        }
                    }
                    h.temperature = t;
                    h.watts = power;
                }
                _ => {}
            }
        }
        h.telemetry.sensors.sort_by(|a, b| a.0.cmp(&b.0));
        h.telemetry.collect(stat, &old.telemetry, seconds);
        if let Some(w) = h.telemetry.power[0] {
            h.watts = unit(Some(w), "W");
        }
        let (gpus, gpu_state) = crate::gpu::collect(&old.gpus, &old.gpu_state, seconds);
        h.gpus = gpus;
        h.gpu_state = gpu_state;
        if let Some(primary) = h.gpus.first() {
            h.gpu = primary.name.clone();
            h.busy = primary.point.util;
            h.gpu_temp = primary
                .temperature
                .map_or_else(|| "—".into(), |t| format!("{t:.0} °C"));
            h.gpu_power = primary
                .board_power
                .map_or_else(|| "—".into(), |w| format!("{} W", crate::gpu::watts(w)));
        } else {
            h.gpu_temp = "—".into();
            h.gpu_power = "—".into();
        }
        let seconds = read("/proc/uptime")
            .split('.')
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or_default();
        h.uptime = format!(
            "{}d {:02}:{:02}:{:02}",
            seconds / 86400,
            seconds / 3600 % 24,
            seconds / 60 % 60,
            seconds % 60
        );
        let kib = |key: &str| {
            mem.lines()
                .find_map(|l| l.strip_prefix(key))
                .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        };
        h.cached_kib = kib("Cached:");
        h.slab_kib = kib("Slab:");
        h.cached = h
            .cached_kib
            .map_or_else(|| "—".into(), crate::units::format_kib_gb);
        h.slab = h
            .slab_kib
            .map_or_else(|| "—".into(), crate::units::format_kib_gb);
        h.handles = read("/proc/sys/fs/file-nr")
            .split_whitespace()
            .next()
            .unwrap_or("—")
            .into();
        h
    }
}

#[cfg(test)]
mod tests {
    use super::collect_battery_from;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempPowerSupply {
        root: PathBuf,
    }

    impl TempPowerSupply {
        fn new() -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("argus-hardware-test-{}-{id}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn add_supply(
            &self,
            name: &str,
            supply_type: &str,
            scope: Option<&str>,
            present: Option<&str>,
            capacity: Option<&str>,
        ) {
            let dir = self.root.join(name);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("type"), format!("{supply_type}\n")).unwrap();
            if let Some(scope) = scope {
                fs::write(dir.join("scope"), format!("{scope}\n")).unwrap();
            }
            if let Some(present) = present {
                fs::write(dir.join("present"), format!("{present}\n")).unwrap();
            }
            if let Some(capacity) = capacity {
                fs::write(dir.join("capacity"), format!("{capacity}\n")).unwrap();
            }
        }
    }

    impl Drop for TempPowerSupply {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn collect_battery_includes_system_and_missing_scope() {
        let sys = TempPowerSupply::new();
        sys.add_supply("BAT0", "Battery", None, Some("1"), Some("72"));
        assert_eq!(collect_battery_from(&sys.root), Some(72.0));

        let sys_explicit = TempPowerSupply::new();
        sys_explicit.add_supply("BAT1", "Battery", Some("System"), Some("1"), Some("64"));
        assert_eq!(collect_battery_from(&sys_explicit.root), Some(64.0));
    }

    #[test]
    fn collect_battery_ignores_device_scope_and_absent_slots() {
        let sys = TempPowerSupply::new();
        sys.add_supply("AC", "Mains", None, Some("1"), None);
        sys.add_supply(
            "hidpp_battery_0",
            "Battery",
            Some("Device"),
            Some("1"),
            Some("15"),
        );
        sys.add_supply("BAT1", "Battery", Some("System"), Some("0"), Some("5"));
        assert_eq!(collect_battery_from(&sys.root), None);
    }

    #[test]
    fn collect_battery_picks_lowest_valid_system_battery() {
        let sys = TempPowerSupply::new();
        sys.add_supply(
            "hidpp_battery_0",
            "Battery",
            Some("Device"),
            Some("1"),
            Some("10"),
        );
        sys.add_supply("BAT0", "Battery", None, Some("1"), Some("85"));
        sys.add_supply("BAT1", "Battery", Some("System"), Some("1"), Some("42"));
        sys.add_supply("BAT2", "Battery", Some("System"), Some("0"), Some("12"));
        assert_eq!(collect_battery_from(&sys.root), Some(42.0));
    }
}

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
    pub uptime: String,
    pub cached: String,
    pub slab: String,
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
        let size = |key: &str| {
            unit(
                mem.lines()
                    .find_map(|l| l.strip_prefix(key))
                    .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
                    .map(|v| v / 1048576.),
                "GiB",
            )
        };
        h.cached = size("Cached:");
        h.slab = size("Slab:");
        h.handles = read("/proc/sys/fs/file-nr")
            .split_whitespace()
            .next()
            .unwrap_or("—")
            .into();
        h
    }
}

use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default, Clone, Copy)]
pub struct Point {
    pub active: Option<f64>,
    pub read: Option<f64>,
    pub write: Option<f64>,
    pub response: Option<f64>,
}
#[derive(Default)]
pub struct Disk {
    pub model: String,
    pub capacity: String,
    pub bytes: Option<u64>,
    pub write_cache: bool,
    pub kind: String,
    pub bus: String,
    pub firmware: String,
    pub serial: String,
    pub smart: bool,
    pub sectors: [String; 2],
    pub link: String,
    pub trim: bool,
    pub temp: Option<f64>,
    pub warning: Option<f64>,
    pub critical: Option<f64>,
    pub volumes: Vec<Volume>,
    pub point: Point,
    pub sequence: String,
    counters: Option<[u64; 7]>,
}
pub struct Volume {
    pub name: String,
    pub size: String,
    pub format: String,
    pub mounts: String,
}
fn text(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_owned()
}
fn size(p: &Path) -> String {
    text(p.join("size"))
        .parse::<u64>()
        .map(|n| {
            if n < 2048 {
                format!("{} B", n * 512)
            } else if n < 2097152 {
                format!("{:.1} MiB", n as f64 / 2048.)
            } else {
                format!("{:.1} GiB", n as f64 / 2097152.)
            }
        })
        .unwrap_or("—".into())
}
fn prop(data: &str, k: &str) -> String {
    data.lines()
        .find_map(|l| l.strip_prefix(k))
        .unwrap_or_default()
        .into()
}
fn volume(p: &Path, mountinfo: &str) -> Volume {
    let dev = text(p.join("dev"));
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut format = prop(&text(format!("/run/udev/data/b{dev}")), "E:ID_FS_TYPE=");
    let mut mounts = Vec::new();
    for l in mountinfo.lines() {
        let Some((left, right)) = l.split_once(" - ") else {
            continue;
        };
        let mut cols = left.split_whitespace();
        let mut fs = right.split_whitespace();
        let kind = fs.next().unwrap_or_default();
        if cols.nth(2) != Some(dev.as_str()) && fs.next() != Some(format!("/dev/{name}").as_str()) {
            continue;
        }
        if format.is_empty() {
            format = kind.into();
        }
        if let Some(path) = cols.nth(1) {
            mounts.push(path.replace("\\040", " ").replace("\\134", "\\"));
        }
    }
    Volume {
        name,
        size: size(p),
        format,
        mounts: mounts.join(" · "),
    }
}

fn counters(data: &str) -> Option<[u64; 7]> {
    let fields: Vec<_> = data.split_whitespace().collect();
    let n = |i: usize| fields.get(i)?.parse::<u64>().ok();
    Some([n(9)?, n(2)?, n(6)?, n(0)?, n(4)?, n(3)?, n(7)?])
}
fn difference(now: [u64; 7], old: [u64; 7], seconds: f64) -> Option<Point> {
    if seconds <= 0. {
        return None;
    }
    let delta = |i: usize| now[i].checked_sub(old[i]).map(|v| v as f64);
    let requests = delta(3)? + delta(4)?;
    // Linux block statistics count 512-byte sectors even for 4 KiB devices.
    Some(Point {
        active: Some((delta(0)? / (seconds * 10.)).min(100.)),
        read: Some(delta(1)? * 512. / seconds),
        write: Some(delta(2)? * 512. / seconds),
        response: Some(if requests > 0. {
            (delta(5)? + delta(6)?) / requests
        } else {
            0.
        }),
    })
}
impl Disk {
    pub fn collect(old: &BTreeMap<String, Self>, seconds: f64) -> BTreeMap<String, Self> {
        let mut result = BTreeMap::new();
        let mounts = text("/proc/self/mountinfo");
        for entry in fs::read_dir("/sys/block").into_iter().flatten().flatten() {
            let p = entry.path();
            let device = p.join("device");
            if !device.exists() {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            let sequence = text(p.join("diskseq"));
            let data = counters(&text(p.join("stat")));
            let point = old
                .get(&id)
                .filter(|before| before.sequence == sequence)
                .and_then(|before| difference(data?, before.counters?, seconds))
                .unwrap_or_default();
            let dev = text(p.join("dev"));
            let udev = text(format!("/run/udev/data/b{dev}"));
            let bus = match prop(&udev, "E:ID_BUS=").as_str() {
                "usb" => "USB".into(),
                "ata" if udev.contains("E:ID_ATA_SATA=1") => "SATA".into(),
                _ if id.starts_with("nvme") => "NVMe".into(),
                x => x.to_uppercase(),
            };
            let media = match text(p.join("queue/rotational")).as_str() {
                "1" => "HDD",
                "0" if bus != "USB" => "SSD",
                _ => "",
            };
            let kind = if bus.is_empty() {
                media.to_string()
            } else if media.is_empty() {
                bus.clone()
            } else {
                format!("{media} ({bus})")
            };
            let mut firmware = text(device.join("firmware_rev"));
            if firmware.is_empty() {
                firmware = text(device.join("rev"));
            }
            let speed = text(device.join("device/current_link_speed"));
            let width = text(device.join("device/current_link_width"));
            let link = if bus == "USB" {
                device
                    .canonicalize()
                    .ok()
                    .and_then(|p| {
                        p.ancestors().find_map(|dir| {
                            if !dir.join("idVendor").exists() {
                                return None;
                            }
                            let mb = text(dir.join("speed")).parse::<f64>().ok()?;
                            Some(if mb >= 1000. {
                                format!("{} Gbps", mb / 1000.)
                            } else {
                                format!("{mb} Mbps")
                            })
                        })
                    })
                    .unwrap_or_default()
            } else if bus == "SATA" {
                device
                    .canonicalize()
                    .ok()
                    .and_then(|path| {
                        path.ancestors().find_map(|p| {
                            p.file_name()?
                                .to_str()?
                                .strip_prefix("ata")?
                                .parse::<u32>()
                                .ok()
                        })
                    })
                    .map(|n| text(format!("/sys/class/ata_link/link{n}/sata_spd")))
                    .unwrap_or_default()
            } else if speed.is_empty() {
                String::new()
            } else {
                format!("{speed} ×{width}")
            };
            let mut serial = text(device.join("serial"));
            if serial.is_empty() {
                serial = prop(&udev, "E:ID_SERIAL_SHORT=");
            }
            let mut volumes = fs::read_dir(&p)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|d| d.path().join("partition").exists())
                .map(|d| volume(&d.path(), &mounts))
                .collect::<Vec<_>>();
            if volumes.is_empty() {
                volumes.push(volume(&p, &mounts));
            }
            volumes.sort_by(|a, b| a.name.len().cmp(&b.name.len()).then(a.name.cmp(&b.name)));
            let mut disk = Self {
                model: text(device.join("model")),
                capacity: size(&p),
                bytes: text(p.join("size"))
                    .parse::<u64>()
                    .ok()
                    .and_then(|n| n.checked_mul(512)),
                write_cache: text(p.join("queue/write_cache")) == "write back",
                kind,
                bus,
                firmware,
                serial,
                smart: prop(&udev, "E:ID_ATA_FEATURE_SET_SMART=") == "1",
                sequence,
                counters: data,
                point,
                volumes,
                sectors: ["logical", "physical"]
                    .map(|k| text(p.join(format!("queue/{k}_block_size")))),
                link,
                trim: text(p.join("queue/discard_max_bytes"))
                    .parse::<u64>()
                    .is_ok_and(|v| v > 0),
                ..Default::default()
            };
            for hw in fs::read_dir(&device)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|d| d.file_name().to_string_lossy().starts_with("hwmon"))
            {
                let temp = |k| {
                    text(hw.path().join(format!("temp1_{k}")))
                        .parse::<f64>()
                        .ok()
                        .filter(|v| (-50000.0..=200000.0).contains(v))
                        .map(|v| v / 1000.)
                };
                if let Some(t) = temp("input") {
                    disk.temp = Some(t);
                    disk.warning = temp("max");
                    disk.critical = temp("crit");
                    break;
                }
            }
            result.insert(id, disk);
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_fields() {
        let old = [0; 7];
        let now = counters("3 0 100 15 1 0 50 5 0 1200 1300").unwrap();
        let d = difference(now, old, 2.).unwrap();
        assert_eq!(
            (d.active, d.read, d.write, d.response),
            (Some(60.), Some(25600.), Some(12800.), Some(5.))
        );
        assert!(difference(old, now, 1.).is_none());
        assert_eq!(difference(now, now, 1.).unwrap().response, Some(0.));
        assert!(difference(now, old, 0.).is_none());
        assert_eq!(difference(now, old, 0.5).unwrap().active, Some(100.));
        assert!(counters("1 2").is_none());
    }
}

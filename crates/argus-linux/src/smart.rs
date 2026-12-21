use serde_json::Value;
use std::{collections::BTreeMap, process::Command};
const SERVICE: &str = "org.freedesktop.UDisks2";

#[derive(Default)]
pub struct Health {
    pub sequence: String,
    pub nvme: bool,
    pub numbers: BTreeMap<&'static str, u64>,
    pub sensors: Vec<(usize, u64)>,
    pub warnings: Vec<String>,
    pub failing: Option<bool>,
    pub ata_values: Vec<i64>,
    pub temps: Vec<(u64, f64)>,
    pub ata: Vec<[String; 5]>,
}
fn bus(args: &[&str]) -> Option<Value> {
    let result = Command::new("/usr/bin/busctl")
        .args([
            "--system",
            "--timeout=2s",
            "--allow-interactive-authorization=no",
            "--json=short",
        ])
        .args(args)
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    serde_json::from_slice(&result.stdout).ok()
}
impl Health {
    pub fn read(name: &str, sequence: String, nvme: bool, model: &str) -> Option<Self> {
        let path = format!("/org/freedesktop/UDisks2/block_devices/{name}");
        let drive = bus(&[
            "get-property",
            SERVICE,
            &path,
            "org.freedesktop.UDisks2.Block",
            "Drive",
        ])?;
        let object = drive["data"].as_str()?;
        if !object.starts_with("/org/freedesktop/UDisks2/drives/") {
            return None;
        }
        let interface = if nvme {
            "org.freedesktop.UDisks2.NVMe.Controller"
        } else {
            "org.freedesktop.UDisks2.Drive.Ata"
        };
        let props = bus(&[
            "call",
            SERVICE,
            object,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            "s",
            interface,
        ])
        .unwrap_or_default();
        let data = bus(&[
            "call",
            SERVICE,
            object,
            interface,
            "SmartGetAttributes",
            "a{sv}",
            "0",
        ])
        .unwrap_or_default();
        let mut h = Self {
            sequence,
            nvme,
            ..Default::default()
        };
        let p = &props["data"][0];
        let a = &data["data"][0];
        if nvme {
            h.decode_nvme(a, p);
        } else {
            h.decode_ata(a, model);
            h.failing = p["SmartFailing"]["data"]
                .as_bool()
                .filter(|_| p["SmartUpdated"]["data"].as_u64().unwrap_or_default() > 0);
        }
        (!h.numbers.is_empty() || !h.ata.is_empty() || h.failing.is_some()).then_some(h)
    }
    fn decode_nvme(&mut self, a: &Value, p: &Value) {
        for (field, key) in [
            ("percent_used", "percentageUsed"),
            ("avail_spare", "availableSpare"),
            ("spare_thresh", "spareThreshold"),
            ("power_cycles", "powerCycles"),
            ("unsafe_shutdowns", "unsafeShutdowns"),
            ("media_errors", "mediaErrors"),
            ("num_err_log_entries", "errorLogEntries"),
            ("ctrl_busy_time", "controllerBusyTime"),
            ("total_data_read", "totalRead"),
            ("total_data_written", "totalWritten"),
            ("warning_temp_time", "warningTemperatureTime"),
            ("critical_temp_time", "criticalTemperatureTime"),
        ] {
            if let Some(v) = a[field]["data"].as_u64() {
                self.numbers.insert(key, v);
            }
        }
        if let Some(values) = a["temp_sensors"]["data"].as_array() {
            self.sensors = values
                .iter()
                .enumerate()
                .filter_map(|(i, v)| Some((i + 1, v.as_u64().filter(|v| *v > 0)?)))
                .collect();
        }
        if p["SmartUpdated"]["data"].as_u64().unwrap_or_default() == 0 {
            return;
        }
        for (field, key) in [
            ("SmartPowerOnHours", "powerOnHours"),
            ("SmartTemperature", "compositeTemperature"),
        ] {
            if let Some(v) = p[field]["data"].as_u64() {
                self.numbers.insert(key, v);
            }
        }
        if let Some(w) = p["SmartCriticalWarning"]["data"].as_array() {
            self.failing = Some(!w.is_empty());
            self.warnings = w
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            if w.is_empty() {
                self.numbers.insert("criticalWarning", 0);
            }
        }
    }
    fn decode_ata(&mut self, attributes: &Value, model: &str) {
        let galax = model.trim().eq_ignore_ascii_case("GALAX TA1D0240A");
        for entry in attributes.as_array().into_iter().flatten() {
            let (Some(id), Some(name), Some(value), Some(unit)) = (
                entry[0].as_u64(),
                entry[1].as_str(),
                entry[6].as_i64(),
                entry[7].as_i64(),
            ) else {
                continue;
            };
            // Model-specific interpretation requested for this SSD. Undo UDisks'
            // millikelvin conversion only when it yields an exact percentage.
            let (name, value, unit) = if galax && id == 231 {
                let remaining = match unit {
                    4 if (273150..=373150).contains(&value) && (value - 273150) % 1000 == 0 => {
                        (value - 273150) / 1000
                    }
                    0 | 1 | 6 if (0..=100).contains(&value) => value,
                    _ => -1,
                };
                if remaining >= 0 {
                    self.numbers
                        .insert("percentageUsed", (100 - remaining) as u64);
                }
                ("ssd-life-left", remaining, 6)
            } else {
                (name, value, unit)
            };
            let rendered = match unit {
                2 => format!("{:.1} h", value as f64 / 3600000.),
                4 => {
                    let temp = value as f64 / 1000. - 273.15;
                    self.temps.push((id, temp));
                    format!("{temp:.0} °C")
                }
                6 if value < 0 => "—".into(),
                6 => format!("{value}%"),
                7 => format!("{value} MB"),
                _ => value.to_string(),
            };
            self.ata_values.push(value);
            if let Ok(v) = u64::try_from(value) {
                match (id, unit) {
                    (9, 2) => {
                        self.numbers.insert("powerOnHours", v / 3600000);
                    }
                    (12, _) => {
                        self.numbers.insert("powerCycles", v);
                    }
                    (170, 6) => {
                        self.numbers.insert("availableSpare", v);
                    }
                    _ => {}
                }
            }
            let norm = |i: usize| {
                entry[i]
                    .as_i64()
                    .filter(|n| *n >= 0)
                    .map_or("—".into(), |n| n.to_string())
            };
            self.ata.push([
                format!("{id}   {name}"),
                norm(3),
                norm(4),
                norm(5),
                rendered,
            ]);
        }
    }
}
pub fn collect(disks: Vec<(String, String, bool, String)>) -> BTreeMap<String, Health> {
    disks
        .into_iter()
        .filter_map(|(id, sequence, nvme, model)| {
            Health::read(&id, sequence, nvme, &model).map(|h| (id, h))
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_sensors() {
        let mut h = Health::default();
        h.decode_ata(
            &serde_json::json!([
                [194, "temp", 0, 95, 90, 0, 306150, 4, {}],
                [231, "temp", 0, 88, 85, 0, 372150, 4, {}]
            ]),
            "GALAX TA1D0240B",
        );
        assert_eq!(h.temps.len(), 2);
        assert_eq!(h.ata[0][4], "33 °C");
        assert_eq!(h.ata[1][4], "99 °C");
    }
    #[test]
    fn galax_life_keeps_temperature_separate() {
        for (value, unit, life) in [
            (372150, 4, Some(99)),
            (273150, 4, Some(0)),
            (100, 6, Some(100)),
            (374150, 4, None),
            (372151, 4, None),
        ] {
            let mut h = Health::default();
            h.decode_ata(
                &serde_json::json!([
                    [194, "temp", 0, 67, 67, 0, 306150, 4, {}],
                    [231, "temp", 0, 100, 100, 0, value, unit, {}]
                ]),
                "GALAX TA1D0240A ",
            );
            assert_eq!(h.temps.len(), 1);
            assert_eq!(h.temps[0].0, 194);
            assert_eq!(
                h.numbers.get("percentageUsed").copied(),
                life.map(|v| 100 - v)
            );
            assert_eq!(h.ata_values[1], life.map_or(-1, |v| v as i64));
            assert_eq!(h.ata[1][4], life.map_or("—".into(), |v| format!("{v}%")));
        }
    }
}

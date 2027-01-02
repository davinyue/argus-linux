//! Read-only Intel NPU telemetry. Collected only for the visible performance page.
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{BufRead, BufReader},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_UTILIZATION_JITTER_PERCENT: f64 = 105.0;
const MIN_INTERVAL: Duration = Duration::from_secs(1);
const HISTORY_LEN: usize = 60;

#[derive(Debug)]
pub struct Npu {
    pub id: String,
    pub node: String,
    pub name: String,
    pub driver: String,
    pub pci_id: Option<String>,
    pub pci_slot: Option<String>,
    pub utilization: Option<f64>,
    pub frequency_mhz: Option<u64>,
    pub max_frequency_mhz: Option<u64>,
    pub memory_bytes: Option<u64>,
    pub power_state: Option<String>,
    pub sched_mode: Option<String>,
    pub history: Vec<Option<f64>>,
}

pub type Snapshot = Arc<Vec<Npu>>;

struct Track {
    name: String,
    busy: Option<(u64, Instant)>,
    history: VecDeque<Option<f64>>,
}

/// The normal sampling loop can be running while the main window is hidden.
/// Keep no collector or allocated history outside an active performance session.
#[derive(Default)]
pub struct Session {
    collector: Option<Collector>,
    generation: u64,
}

impl Session {
    pub fn sample(&mut self, active: bool, paused: bool, generation: u64) -> Option<Snapshot> {
        self.sample_with(active, paused, generation, Collector::poll)
    }

    fn sample_with(
        &mut self,
        active: bool,
        paused: bool,
        generation: u64,
        poll: impl FnOnce(&mut Collector) -> Snapshot,
    ) -> Option<Snapshot> {
        if !active || self.generation != generation {
            self.collector = None;
            self.generation = generation;
        }
        if !active {
            return None;
        }
        if paused {
            if let Some(collector) = &mut self.collector {
                collector.reset_baselines();
            }
            return None;
        }
        Some(poll(self.collector.get_or_insert_with(Default::default)))
    }
}

/// State exists only during a visible performance session.
#[derive(Default)]
pub struct Collector {
    tracks: BTreeMap<String, Track>,
    last_poll: Option<Instant>,
    snapshot: Snapshot,
}

impl Collector {
    fn reset_baselines(&mut self) {
        for track in self.tracks.values_mut() {
            track.busy = None;
        }
    }

    pub fn poll(&mut self) -> Snapshot {
        self.poll_with_clock(Path::new("/sys/class/accel"), Instant::now)
    }

    #[cfg(test)]
    fn poll_at(&mut self, root: &Path, now: Instant) -> Snapshot {
        self.poll_with_clock(root, || now)
    }

    fn poll_with_clock(&mut self, root: &Path, clock: impl Fn() -> Instant) -> Snapshot {
        let now = clock();
        // The kernel explicitly recommends a 1-second minimum read interval
        // for npu_busy_time_us to avoid affecting job submission.
        if self.last_poll.is_some_and(|last| {
            now.checked_duration_since(last)
                .is_some_and(|elapsed| elapsed < MIN_INTERVAL)
        }) {
            return Arc::clone(&self.snapshot);
        }

        let mut entries = fs::read_dir(root)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let node = entry.file_name().into_string().ok()?;
                let index = node.strip_prefix("accel")?.parse::<u32>().ok()?;
                Some((index, node, entry.path().join("device")))
            })
            .collect::<Vec<_>>();
        entries.sort_by_key(|(index, _, _)| *index);

        let mut snapshot = Vec::new();
        let mut tracks = BTreeMap::new();
        for (_, node, device) in entries {
            let uevent = read_text(&device, "uevent").unwrap_or_default();
            let driver = property(&uevent, "DRIVER").map(str::to_owned).or_else(|| {
                fs::read_link(device.join("driver"))
                    .ok()?
                    .file_name()?
                    .to_str()
                    .map(str::to_owned)
            });
            // Do not infer AMD or other drivers' metric semantics from Intel's ABI.
            if driver.as_deref() != Some("intel_vpu") {
                continue;
            }
            let driver = driver.unwrap_or_default();
            let pci_id = property(&uevent, "PCI_ID").map(str::to_owned);
            let pci_slot = property(&uevent, "PCI_SLOT_NAME").map(str::to_owned);
            // A recycled accel index must not inherit another device's counters.
            let id = format!(
                "{node}:{}:{}",
                pci_slot.as_deref().unwrap_or(""),
                pci_id.as_deref().unwrap_or("")
            );
            let mut track = self.tracks.remove(&id).unwrap_or_else(|| Track {
                name: pci_id.as_deref().and_then(pci_model).unwrap_or_else(|| {
                    pci_id
                        .as_ref()
                        .map_or_else(|| "Intel NPU".into(), |pci| format!("Intel NPU ({pci})"))
                }),
                busy: None,
                history: VecDeque::new(),
            });
            // Measure each device close to its own counter read; PCI name
            // lookup or another device's sysfs reads may have taken time.
            let measured_at = clock();
            let busy = read_u64(&device, "npu_busy_time_us");
            let utilization =
                track
                    .busy
                    .zip(busy)
                    .and_then(|((previous, previous_at), current)| {
                        utilization(
                            previous,
                            current,
                            measured_at.checked_duration_since(previous_at)?,
                        )
                    });
            // Missing metrics and counter resets establish a new baseline rather
            // than presenting an idle reading or extrapolating over a blind gap.
            track.busy = busy.map(|value| (value, measured_at));
            track.history.push_back(utilization);
            if track.history.len() > HISTORY_LEN {
                track.history.pop_front();
            }

            snapshot.push(Npu {
                id: id.clone(),
                node,
                name: track.name.clone(),
                driver,
                pci_id,
                pci_slot,
                utilization,
                frequency_mhz: frequency(&device, "freq/current_freq", "npu_current_frequency_mhz"),
                max_frequency_mhz: frequency(&device, "freq/hw_max_freq", "npu_max_frequency_mhz"),
                memory_bytes: read_u64(&device, "npu_memory_utilization"),
                power_state: read_text(&device, "power_state"),
                sched_mode: read_text(&device, "sched_mode"),
                history: track.history.iter().copied().collect(),
            });
            tracks.insert(id, track);
        }
        // Waiting from the end of a poll guarantees at least one second
        // between reads even if sysfs latency varies across devices.
        self.last_poll = Some(clock());
        self.tracks = tracks;
        self.snapshot = Arc::new(snapshot);
        Arc::clone(&self.snapshot)
    }
}

fn read_text(path: &Path, file: &str) -> Option<String> {
    let value = fs::read_to_string(path.join(file)).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn read_u64(path: &Path, file: &str) -> Option<u64> {
    read_text(path, file)?.parse().ok()
}

fn frequency(path: &Path, modern: &str, legacy: &str) -> Option<u64> {
    // Both ABI versions report MHz. Zero is a valid idle frequency.
    read_u64(path, modern).or_else(|| read_u64(path, legacy))
}

fn property<'a>(uevent: &'a str, key: &str) -> Option<&'a str> {
    uevent.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        let value = value.trim();
        (name == key && !value.is_empty()).then_some(value)
    })
}

fn utilization(previous: u64, current: u64, elapsed: Duration) -> Option<f64> {
    if elapsed < MIN_INTERVAL {
        return None;
    }
    let delta = current.checked_sub(previous)?;
    let wall_us = elapsed.as_secs_f64() * 1_000_000.0;
    let percent = delta as f64 * 100.0 / wall_us;
    (percent.is_finite() && percent <= MAX_UTILIZATION_JITTER_PERCENT)
        .then_some(percent.clamp(0.0, 100.0))
}

fn pci_model(pci_id: &str) -> Option<String> {
    let (vendor, device) = pci_id.split_once(':')?;
    for path in ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"] {
        if let Ok(file) = fs::File::open(path)
            && let Some(name) = pci_model_from(BufReader::new(file), vendor, device)
        {
            return Some(name);
        }
    }
    None
}

fn pci_model_from(reader: impl BufRead, vendor: &str, device: &str) -> Option<String> {
    if vendor.len() != 4 || device.len() != 4 {
        return None;
    }
    let mut in_vendor = false;
    for line in reader.lines().map_while(Result::ok) {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with('\t') {
            if in_vendor {
                break;
            }
            in_vendor = line
                .split_whitespace()
                .next()
                .is_some_and(|id| id.eq_ignore_ascii_case(vendor));
        } else if in_vendor && !line.starts_with("\t\t") {
            if let Some((id, name)) = line.trim_start().split_once(char::is_whitespace)
                && id.eq_ignore_ascii_case(device)
                && !name.trim().is_empty()
            {
                return Some(name.trim().to_owned());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "argus-npu-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }

        fn device(&self, node: &str, driver: &str, pci: &str) {
            self.write(
                node,
                "uevent",
                &format!("DRIVER={driver}\nPCI_ID=8086:7D1D\nPCI_SLOT_NAME={pci}\n"),
            );
        }

        fn write(&self, node: &str, file: &str, value: &str) {
            let path = self.0.join(node).join("device").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, value).unwrap();
        }

        fn remove(&self, node: &str, file: &str) {
            fs::remove_file(self.0.join(node).join("device").join(file)).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn hides_missing_and_unsupported_devices() {
        let fixture = Fixture::new();
        fixture.device("accel0", "amdxdna", "0000:01:00.0");
        fixture.device("accel_control", "intel_vpu", "0000:02:00.0");
        let mut collector = Collector::default();
        let now = Instant::now();
        assert!(
            collector
                .poll_at(&fixture.0.join("missing"), now)
                .is_empty()
        );
        assert!(collector.poll_at(&fixture.0, now + MIN_INTERVAL).is_empty());
    }

    #[test]
    fn samples_idle_load_reset_and_missing_values_at_no_more_than_one_hz() {
        let fixture = Fixture::new();
        fixture.device("accel0", "intel_vpu", "0000:00:0b.0");
        fixture.write("accel0", "npu_busy_time_us", "0");
        fixture.write("accel0", "freq/current_freq", "0");
        fixture.write("accel0", "freq/hw_max_freq", "1600");
        fixture.write("accel0", "npu_current_frequency_mhz", "333");
        fixture.write("accel0", "npu_memory_utilization", "616271872");
        fixture.write("accel0", "power_state", "D3hot");
        fixture.write("accel0", "sched_mode", "HW");

        let mut collector = Collector::default();
        let now = Instant::now();
        let first = collector.poll_at(&fixture.0, now);
        assert_eq!(first[0].utilization, None);
        assert_eq!(first[0].frequency_mhz, Some(0));
        assert_eq!(first[0].max_frequency_mhz, Some(1600));
        assert_eq!(first[0].memory_bytes, Some(616271872));
        assert_eq!(first[0].pci_slot.as_deref(), Some("0000:00:0b.0"));
        assert_eq!(first[0].power_state.as_deref(), Some("D3hot"));
        assert_eq!(first[0].sched_mode.as_deref(), Some("HW"));

        let idle = collector.poll_at(&fixture.0, now + MIN_INTERVAL);
        assert_eq!(idle[0].utilization, Some(0.0));

        fixture.write("accel0", "npu_busy_time_us", "250000");
        fixture.write("accel0", "freq/current_freq", "700");
        let skipped = collector.poll_at(&fixture.0, now + Duration::from_millis(1500));
        assert!(Arc::ptr_eq(&idle, &skipped));
        let load = collector.poll_at(&fixture.0, now + MIN_INTERVAL * 2);
        assert_eq!(load[0].utilization, Some(25.0));
        assert_eq!(load[0].frequency_mhz, Some(700));

        fixture.write("accel0", "npu_busy_time_us", "10");
        let reset = collector.poll_at(&fixture.0, now + MIN_INTERVAL * 3);
        assert_eq!(reset[0].utilization, None);
        fixture.write("accel0", "npu_busy_time_us", "100010");
        let recovered = collector.poll_at(&fixture.0, now + MIN_INTERVAL * 4);
        assert_eq!(recovered[0].utilization, Some(10.0));
        fixture.remove("accel0", "npu_busy_time_us");
        fixture.remove("accel0", "freq/current_freq");
        fixture.write("accel0", "npu_memory_utilization", "unavailable");
        let missing = collector.poll_at(&fixture.0, now + MIN_INTERVAL * 5);
        assert_eq!(missing[0].utilization, None);
        assert_eq!(missing[0].frequency_mhz, Some(333));
        assert_eq!(missing[0].memory_bytes, None);

        fixture.write("accel0", "npu_busy_time_us", "500000");
        let baseline = collector.poll_at(&fixture.0, now + MIN_INTERVAL * 6);
        assert_eq!(baseline[0].utilization, None);
        assert_eq!(
            baseline[0].history,
            vec![None, Some(0.), Some(25.), None, Some(10.), None, None]
        );
    }

    #[test]
    fn distinct_device_counters_and_recycled_indices_do_not_mix() {
        let fixture = Fixture::new();
        fixture.device("accel10", "intel_vpu", "0000:03:00.0");
        fixture.device("accel2", "intel_vpu", "0000:01:00.0");
        fixture.write("accel2", "npu_busy_time_us", "100");
        fixture.write("accel10", "npu_busy_time_us", "8000");
        let now = Instant::now();
        let mut collector = Collector::default();
        let first = collector.poll_at(&fixture.0, now);
        assert_eq!(first[0].node, "accel2");
        assert_eq!(first[1].node, "accel10");
        fixture.write("accel10", "npu_busy_time_us", "508000");
        fixture.write("accel2", "npu_busy_time_us", "100100");
        let load = collector.poll_at(&fixture.0, now + MIN_INTERVAL);
        assert_eq!(load[0].utilization, Some(10.));
        assert_eq!(load[1].utilization, Some(50.));

        fixture.device("accel2", "intel_vpu", "0000:02:00.0");
        fs::remove_dir_all(fixture.0.join("accel10")).unwrap();
        let changed = collector.poll_at(&fixture.0, now + MIN_INTERVAL * 2);
        assert_eq!(changed.len(), 1);
        assert_ne!(changed[0].id, load[0].id);
        assert_eq!(changed[0].history, vec![None]);
    }

    #[test]
    fn history_is_bounded_and_missing_fields_remain_unavailable() {
        let fixture = Fixture::new();
        fixture.device("accel0", "intel_vpu", "0000:04:00.0");
        let mut collector = Collector::default();
        let now = Instant::now();
        for i in 0..65 {
            collector.poll_at(&fixture.0, now + MIN_INTERVAL * i);
        }
        let snapshot = collector.poll_at(&fixture.0, now + MIN_INTERVAL * 65);
        assert_eq!(snapshot[0].history, vec![None; HISTORY_LEN]);
        assert_eq!(snapshot[0].utilization, None);
        assert_eq!(snapshot[0].frequency_mhz, None);
        assert_eq!(snapshot[0].memory_bytes, None);
        assert_eq!(snapshot[0].power_state, None);
    }

    #[test]
    fn hidden_or_new_performance_session_drops_history_and_does_not_poll() {
        let fixture = Fixture::new();
        fixture.device("accel0", "intel_vpu", "0000:05:00.0");
        fixture.write("accel0", "npu_busy_time_us", "100");
        let t = Instant::now();
        let mut session = Session::default();
        assert!(
            session
                .sample_with(false, false, 0, |_| panic!("hidden page polled sysfs"))
                .is_none()
        );
        assert!(session.collector.is_none());

        let baseline = session
            .sample_with(true, false, 0, |collector| collector.poll_at(&fixture.0, t))
            .unwrap();
        assert_eq!(baseline[0].history, vec![None]);
        fixture.write("accel0", "npu_busy_time_us", "250100");
        let active = session
            .sample_with(true, false, 0, |collector| {
                collector.poll_at(&fixture.0, t + MIN_INTERVAL)
            })
            .unwrap();
        assert_eq!(active[0].utilization, Some(25.0));

        // A very fast hide/reopen may not coincide with a sampling iteration.
        // The generation change still discards the old session.
        let reopened = session
            .sample_with(true, false, 1, |collector| {
                collector.poll_at(&fixture.0, t + MIN_INTERVAL * 2)
            })
            .unwrap();
        assert_eq!(reopened[0].history, vec![None]);
        assert!(
            session
                .sample_with(false, false, 1, |_| panic!("hidden page polled sysfs"))
                .is_none()
        );
        assert!(session.collector.is_none());
    }

    #[test]
    fn pause_preserves_history_and_resets_busy_baselines_without_polling() {
        let fixture = Fixture::new();
        fixture.device("accel0", "intel_vpu", "0000:05:00.0");
        let t = Instant::now();
        let mut session = Session::default();
        let pause = |session: &mut Session, active| {
            assert!(
                session
                    .sample_with(active, true, 0, |_| panic!("paused session polled sysfs"))
                    .is_none()
            );
        };
        let sample = |session: &mut Session, tick: u32, busy: &str| {
            fixture.write("accel0", "npu_busy_time_us", busy);
            session
                .sample_with(true, false, 0, |collector| {
                    collector.poll_at(&fixture.0, t + MIN_INTERVAL * tick)
                })
                .unwrap()
        };

        pause(&mut session, true);
        assert!(session.collector.is_none());
        sample(&mut session, 0, "0");
        let before = sample(&mut session, 1, "250000");
        assert_eq!(before[0].history, vec![None, Some(25.0)]);
        pause(&mut session, true);
        let collector = session.collector.as_ref().unwrap();
        assert_eq!(collector.last_poll, Some(t + MIN_INTERVAL));
        assert_eq!(collector.snapshot[0].history, before[0].history);

        let resumed = sample(&mut session, 5, "2250000");
        assert_eq!(resumed[0].history, vec![None, Some(25.0), None]);
        let next = sample(&mut session, 6, "2750000");
        assert_eq!(next[0].history, vec![None, Some(25.0), None, Some(50.0)]);
        pause(&mut session, false);
        assert!(session.collector.is_none());
    }

    #[test]
    fn invalid_intervals_and_counter_anomalies_are_unavailable() {
        assert_eq!(utilization(10, 9, MIN_INTERVAL), None);
        assert_eq!(utilization(0, 10, Duration::ZERO), None);
        assert_eq!(utilization(0, 1_000_000, MIN_INTERVAL), Some(100.0));
        assert_eq!(utilization(0, 1_000_500, MIN_INTERVAL), Some(100.0));
        assert_eq!(utilization(0, 1_050_000, MIN_INTERVAL), Some(100.0));
        assert_eq!(utilization(0, 1_050_001, MIN_INTERVAL), None);
        assert_eq!(utilization(0, 2_000_000, MIN_INTERVAL), None);
        assert_eq!(utilization(0, 250_000, MIN_INTERVAL * 2), Some(12.5));
    }

    #[test]
    fn pci_ids_match_exact_vendor_and_device() {
        let ids = b"8086  Intel\n\t7d1d  Example NPU\n\t\t0001  Board\n1234  Other\n\t7d1d  Other Device\n";
        assert_eq!(
            pci_model_from(&ids[..], "8086", "7D1D").as_deref(),
            Some("Example NPU")
        );
        assert_eq!(
            pci_model_from(&ids[..], "1234", "7d1d").as_deref(),
            Some("Other Device")
        );
        assert_eq!(pci_model_from(&ids[..], "8086", "0001"), None);
    }
}

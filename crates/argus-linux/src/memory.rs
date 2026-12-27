use crate::sample::field;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::{Arc, RwLock},
};

#[derive(Default)]
pub struct Memory {
    pub parts: [u64; 5],
    pub available: u64,
    pub committed: Option<u64>,
    pub limit: Option<u64>,
    pub cached: u64,
    pub reclaim: u64,
    pub unreclaim: u64,
    pub swap: u64,
    pub swap_free: u64,
}
impl Memory {
    pub fn read(mem: &str, total: u64, used: u64) -> Self {
        let get = |key| field(mem, key).unwrap_or_default();
        let available = total - used;
        let free = get("MemFree:").min(available);
        // Dirty pages and zswap already contribute to the used estimate.
        let compressed = get("Zswap:").min(used);
        let dirty = (get("Dirty:") + get("Writeback:")).min(used - compressed);
        Self {
            parts: [
                used - compressed - dirty,
                compressed,
                dirty,
                available - free,
                free,
            ],
            available,
            committed: field(mem, "Committed_AS:"),
            limit: field(mem, "CommitLimit:"),
            cached: get("Cached:"),
            reclaim: get("SReclaimable:"),
            unreclaim: get("SUnreclaim:"),
            swap: get("SwapTotal:"),
            swap_free: get("SwapFree:"),
        }
    }
}
#[derive(Default)]
pub struct Slot {
    pub part: String,
    pub rated: Option<String>,
    pub profiles: Vec<crate::dram::Profile>,
    pub configured: Option<u32>,
    pub size: u64,
    pub kind: String,
    pub form: String,
    pub speed: String,
    pub maximum: String,
    pub rank: String,
    pub width: String,
    pub total_width: String,
    pub location: String,
    pub bank: String,
}
#[derive(Default)]
pub struct Inventory {
    pub timings: Vec<crate::dram::ChannelTiming>,
    pub slots: BTreeMap<usize, Slot>,
    pub installed: u64,
    pub count: usize,
    pub kind: String,
    pub form: String,
    pub speed: String,
}
impl Inventory {
    fn parse(input: &str) -> Self {
        let mut result = Self::default();
        for line in input.lines() {
            let Some((key, value)) = line
                .strip_prefix("E:MEMORY_DEVICE_")
                .and_then(|s| s.split_once('='))
            else {
                continue;
            };
            let Some((id, property)) = key.split_once('_') else {
                continue;
            };
            let Ok(index) = id.parse::<usize>() else {
                continue;
            };
            let slot = result.slots.entry(index).or_default();
            if value == "Unknown" {
                continue;
            }
            match property {
                "SIZE" => slot.size = value.parse::<u64>().unwrap_or_default() / 1024,
                "TYPE" => slot.kind = value.to_owned(),
                "FORM_FACTOR" => slot.form = value.to_owned(),
                "PART_NUMBER" => {
                    slot.part = value.trim().to_owned();
                    slot.rated = crate::dram::rated(&slot.part);
                }
                "CONFIGURED_SPEED_MTS" => {
                    slot.configured = value.parse().ok().filter(|n| *n > 0);
                    if slot.configured.is_some() {
                        slot.speed = format!("{value} MT/s");
                    }
                }
                "SPEED_MTS" => slot.maximum = format!("{value} MT/s"),
                "RANK" => slot.rank = value.to_owned(),
                "DATA_WIDTH" => slot.width = value.to_owned(),
                "TOTAL_WIDTH" => slot.total_width = value.to_owned(),
                "LOCATOR" => slot.location = value.to_owned(),
                "BANK_LOCATOR" => slot.bank = value.to_owned(),
                _ => {}
            }
        }
        let installed: Vec<_> = result.slots.values().filter(|s| s.size > 0).collect();
        let distinct = |get: fn(&Slot) -> &String| {
            installed
                .iter()
                .map(|s| get(s).as_str())
                .filter(|v| !v.is_empty())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(" / ")
        };
        result.installed = installed.iter().map(|s| s.size).sum();
        result.count = installed.len();
        result.kind = distinct(|s| &s.kind);
        result.form = distinct(|s| &s.form);
        result.speed = distinct(|s| &s.speed);
        result
    }
    pub fn title(&self, total: u64) -> String {
        if self.installed > 0 {
            let style = crate::units::byte_unit();
            let base = style.base();
            let gb = (self.installed as f64 * 1024.0) / (base * base * base);
            format!("{gb:.0} {} {}", style.gb_symbol(), self.kind)
        } else {
            crate::units::format_kib_gb(total)
        }
    }
}
static INVENTORY_CACHE: RwLock<Option<((bool, bool), Arc<Inventory>)>> = RwLock::new(None);

fn load_inventory() -> Inventory {
    let mut info =
        Inventory::parse(&fs::read_to_string("/run/udev/data/+dmi:id").unwrap_or_default());
    if info.kind == "DDR4" {
        let profiles = crate::dram::profiles();
        for slot in info.slots.values_mut().filter(|s| s.size > 0) {
            let mut matches = profiles.iter().filter(|(part, _)| *part == slot.part);
            if let Some((_, first)) = matches.next()
                && matches.all(|(_, p)| p == first)
            {
                slot.profiles.clone_from(first);
            }
        }
        info.timings = crate::dram::current();
    }
    info
}

fn inventory_cache_key() -> (bool, bool) {
    (
        crate::settings::kernel_sensors_enabled(),
        Path::new("/sys/kernel/argus_memory/umc").exists()
            || Path::new("/sys/kernel/argus_memory/spd").exists(),
    )
}

pub fn inventory() -> Arc<Inventory> {
    let key = inventory_cache_key();
    {
        let guard = INVENTORY_CACHE.read().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_key, cached)) = guard.as_ref()
            && *cached_key == key
        {
            return Arc::clone(cached);
        }
    }
    let inv = Arc::new(load_inventory());
    let mut guard = INVENTORY_CACHE.write().unwrap_or_else(|e| e.into_inner());
    if let Some((cached_key, cached)) = guard.as_ref()
        && *cached_key == key
    {
        return Arc::clone(cached);
    }
    if inventory_cache_key() == key {
        *guard = Some((key, Arc::clone(&inv)));
    }
    inv
}

pub fn invalidate_inventory() {
    *INVENTORY_CACHE.write().unwrap_or_else(|e| e.into_inner()) = None;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partitions_do_not_double_count() {
        let mem = Memory::read("MemFree: 10\nZswap: 4\nDirty: 5\nWriteback: 1", 100, 60);
        assert_eq!(mem.parts, [50, 4, 6, 30, 10]);
        assert_eq!(
            Memory::read("MemFree: 99\nZswap: 22\nDirty: 9", 100, 5).parts,
            [0, 5, 0, 0, 95]
        );
    }
    #[test]
    fn firmware_slots() {
        let info = Inventory::parse(
            "E:MEMORY_DEVICE_0_TYPE=Unknown\nE:MEMORY_DEVICE_1_SIZE=8589934592\nE:MEMORY_DEVICE_1_TYPE=DDR4\nE:MEMORY_DEVICE_1_CONFIGURED_SPEED_MTS=3200",
        );
        assert_eq!(
            (info.slots.len(), info.count, info.installed),
            (2, 1, 8388608)
        );
        assert_eq!(info.speed, "3200 MT/s");
        assert_eq!(Inventory::parse("").installed, 0);
    }
}

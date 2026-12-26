//! Bounded LRU `gpui::ImageCache` implementation for application icons.

use gpui::{
    App, AppContext as _, Entity, ImageCache, ImageCacheError, ImageCacheItem, RenderImage,
    Resource, WeakEntity, Window, hash,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

/// Maximum number of cached icon entries retained across renders.
pub(super) const MAX_ENTRIES: usize = 96;
/// Minimum entries kept when enforcing `MAX_BYTES` during deferred eviction.
pub(super) const MIN_KEEP_ENTRIES: usize = 64;
/// Maximum decoded BGRA memory budget before evicting above `MIN_KEEP_ENTRIES`.
pub(super) const MAX_BYTES: usize = 12 * 1024 * 1024;

struct LruEntry<V> {
    value: V,
    last_used: u64,
    bytes: usize,
}

/// Pure, GPU-independent LRU store tracking entry counts and decoded byte usage.
pub(super) struct LruStore<V> {
    entries: HashMap<u64, LruEntry<V>>,
    clock: u64,
    total_bytes: usize,
    max_entries: usize,
    min_keep_entries: usize,
    max_bytes: usize,
}

impl<V> LruStore<V> {
    pub(super) fn new(max_entries: usize, min_keep_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            clock: 0,
            total_bytes: 0,
            max_entries,
            min_keep_entries,
            max_bytes,
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.clock = self.clock.wrapping_add(1);
        self.clock
    }

    pub(super) fn get_or_insert_with(&mut self, key: u64, create: impl FnOnce() -> V) -> &V {
        let tick = self.next_tick();
        let entry = self.entries.entry(key).or_insert_with(|| LruEntry {
            value: create(),
            last_used: tick,
            bytes: 0,
        });
        entry.last_used = tick;
        &entry.value
    }

    /// Records the decoded byte size for `key` on its first `0 -> N` transition.
    pub(super) fn record_bytes(&mut self, key: u64, bytes: usize) {
        if let Some(entry) = self.entries.get_mut(&key)
            && entry.bytes == 0
            && bytes > 0
        {
            entry.bytes = bytes;
            self.total_bytes = self.total_bytes.saturating_add(bytes);
        }
    }

    /// Returns true when either entry count or decoded byte budget exceeds configured limits.
    pub(super) fn needs_eviction(&self) -> bool {
        self.entries.len() > self.max_entries
            || (self.total_bytes > self.max_bytes && self.entries.len() > self.min_keep_entries)
    }

    /// Evicts least-recently-used entries over limits, never evicting any key in `protected`.
    pub(super) fn evict_over_limit(&mut self, protected: &HashSet<u64>) -> Vec<V> {
        let mut evicted = Vec::new();
        while self.needs_eviction() {
            let Some(victim_key) = self
                .entries
                .iter()
                .filter(|(k, _)| !protected.contains(k))
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some(victim) = self.entries.remove(&victim_key) {
                self.total_bytes = self.total_bytes.saturating_sub(victim.bytes);
                evicted.push(victim.value);
            }
        }
        evicted
    }

    /// Evicts least-recently-used entries down to `keep` (used outside paint passes).
    pub(super) fn trim_to(&mut self, keep: usize) -> Vec<V> {
        let mut evicted = Vec::new();
        while self.entries.len() > keep {
            let Some(victim_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some(victim) = self.entries.remove(&victim_key) {
                self.total_bytes = self.total_bytes.saturating_sub(victim.bytes);
                evicted.push(victim.value);
            }
        }
        evicted
    }

    pub(super) fn drain_all(&mut self) -> Vec<V> {
        self.total_bytes = 0;
        self.entries.drain().map(|(_, entry)| entry.value).collect()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(test)]
    fn contains_key(&self, key: u64) -> bool {
        self.entries.contains_key(&key)
    }
}

fn render_image_bytes(image: &RenderImage) -> usize {
    (0..image.frame_count())
        .filter_map(|i| image.as_bytes(i).map(<[u8]>::len))
        .sum::<usize>()
        .max(1)
}

/// Bounded LRU icon cache shared across process, connection, startup, and taskbar views.
pub(super) struct LruIconCache {
    store: LruStore<ImageCacheItem>,
    active_keys: HashSet<u64>,
    evict_scheduled: bool,
    self_handle: WeakEntity<Self>,
}

impl LruIconCache {
    pub(super) fn new(cx: &mut App) -> Entity<Self> {
        let entity = cx.new(|cx| Self {
            store: LruStore::new(MAX_ENTRIES, MIN_KEEP_ENTRIES, MAX_BYTES),
            active_keys: HashSet::new(),
            evict_scheduled: false,
            self_handle: cx.weak_entity(),
        });
        cx.observe_release(&entity, |cache, cx| {
            cache.active_keys.clear();
            for item in cache.store.drain_all() {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        entity
    }

    /// Evicts LRU entries past frame presentation while protecting every key painted in the frame.
    fn run_deferred_eviction(&mut self, cx: &mut App) {
        self.evict_scheduled = false;
        let active = std::mem::take(&mut self.active_keys);
        let mut dropped_any = false;
        for item in self.store.evict_over_limit(&active) {
            if let Some(Ok(image)) = item.get() {
                cx.drop_image(image, None);
                dropped_any = true;
            }
        }
        if dropped_any {
            crate::memory_tuning::trim_throttled(Duration::from_secs(5));
        }
    }

    /// Trims cached icons down to `keep` entries outside a paint pass and trims heap if dropped.
    pub(super) fn trim_to(&mut self, keep: usize, cx: &mut App) {
        self.active_keys.clear();
        let mut dropped_any = false;
        for item in self.store.trim_to(keep) {
            if let Some(Ok(image)) = item.get() {
                cx.drop_image(image, None);
                dropped_any = true;
            }
        }
        if dropped_any {
            crate::memory_tuning::trim_throttled(Duration::from_secs(5));
        }
    }
}

impl ImageCache for LruIconCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let key = hash(resource);
        self.active_keys.insert(key);
        let result = self
            .store
            .get_or_insert_with(key, || ImageCacheItem::new(resource, cx))
            .use_image(window);
        if let Some(Ok(ref image)) = result {
            self.store.record_bytes(key, render_image_bytes(image));
        }
        if !self.evict_scheduled {
            self.evict_scheduled = true;
            let weak = self.self_handle.clone();
            cx.defer(move |cx| {
                if let Some(entity) = weak.upgrade() {
                    entity.update(cx, |cache, cx| cache.run_deferred_eviction(cx));
                }
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_lru_above_max_entries_and_never_evicts_protected_keys() {
        let mut store = LruStore::new(3, 2, 10_000);
        store.get_or_insert_with(1, || "v1");
        store.get_or_insert_with(2, || "v2");
        store.get_or_insert_with(3, || "v3");
        // Touch key 1 so key 2 becomes the least-recently-used entry.
        store.get_or_insert_with(1, || "unreachable");
        store.get_or_insert_with(4, || "v4");

        let protected = HashSet::from([4]);
        let evicted = store.evict_over_limit(&protected);
        assert_eq!(evicted, vec!["v2"]);
        assert_eq!(store.len(), 3);
        assert!(store.contains_key(1));
        assert!(!store.contains_key(2));
        assert!(store.contains_key(3));
        assert!(store.contains_key(4));

        // Even when protected keys exceed max_entries, none of them are evicted,
        // while all older unprotected keys are evicted.
        let mut tall_frame = LruStore::new(2, 1, 10_000);
        tall_frame.get_or_insert_with(10, || "old1");
        tall_frame.get_or_insert_with(20, || "old2");
        tall_frame.get_or_insert_with(30, || "p1");
        tall_frame.get_or_insert_with(40, || "p2");
        tall_frame.get_or_insert_with(50, || "p3");
        tall_frame.get_or_insert_with(60, || "p4");
        let many_protected = HashSet::from([30, 40, 50, 60]);
        let evicted = tall_frame.evict_over_limit(&many_protected);
        assert_eq!(evicted, vec!["old1", "old2"]);
        assert_eq!(tall_frame.len(), 4);
        for k in [30, 40, 50, 60] {
            assert!(tall_frame.contains_key(k));
        }

        // Even when max_entries is 0, protected keys stay intact.
        let mut strict = LruStore::new(0, 0, 0);
        strict.get_or_insert_with(99, || "protected");
        let evicted = strict.evict_over_limit(&HashSet::from([99]));
        assert!(evicted.is_empty());
        assert_eq!(strict.len(), 1);
        assert!(strict.contains_key(99));
    }

    #[test]
    fn enforces_byte_budget_while_respecting_min_keep_entries_and_protected_keys() {
        let mut store = LruStore::new(10, 3, 100);
        for key in 1..=5 {
            store.get_or_insert_with(key, || key);
            store.record_bytes(key, 60);
        }
        assert_eq!(store.total_bytes(), 300);

        let evicted = store.evict_over_limit(&HashSet::from([5]));
        assert_eq!(evicted, vec![1, 2]);
        assert_eq!(store.len(), 3);
        assert_eq!(store.total_bytes(), 180);
        assert!(!store.contains_key(1));
        assert!(!store.contains_key(2));
        assert!(store.contains_key(3));
        assert!(store.contains_key(4));
        assert!(store.contains_key(5));

        // Even when protected keys exceed byte budget, none of them are evicted.
        let mut byte_overflow = LruStore::new(10, 1, 100);
        for key in 1..=4 {
            byte_overflow.get_or_insert_with(key, || key);
            byte_overflow.record_bytes(key, 80);
        }
        let protected = HashSet::from([2, 3, 4]);
        let evicted = byte_overflow.evict_over_limit(&protected);
        assert_eq!(evicted, vec![1]);
        assert_eq!(byte_overflow.len(), 3);
        assert_eq!(byte_overflow.total_bytes(), 240);
        for k in [2, 3, 4] {
            assert!(byte_overflow.contains_key(k));
        }
    }

    #[test]
    fn needs_eviction_reflects_entry_and_byte_limits() {
        let mut store = LruStore::new(4, 2, 100);
        assert!(!store.needs_eviction());

        store.get_or_insert_with(1, || 1);
        store.record_bytes(1, 200);
        // Above max_bytes, but len <= min_keep_entries (1 <= 2).
        assert!(!store.needs_eviction());

        store.get_or_insert_with(2, || 2);
        store.record_bytes(2, 200);
        // Still len <= min_keep_entries (2 <= 2).
        assert!(!store.needs_eviction());

        store.get_or_insert_with(3, || 3);
        // Now total_bytes > max_bytes and len > min_keep_entries.
        assert!(store.needs_eviction());

        let mut count_store = LruStore::new(2, 1, 10_000);
        count_store.get_or_insert_with(1, || 1);
        count_store.get_or_insert_with(2, || 2);
        assert!(!count_store.needs_eviction());
        count_store.get_or_insert_with(3, || 3);
        assert!(count_store.needs_eviction());
    }

    #[test]
    fn tracks_async_byte_updates_and_resets_bytes_on_trim_and_drain() {
        let mut store = LruStore::new(10, 2, 1_000);
        store.get_or_insert_with(10, || "a");
        store.get_or_insert_with(20, || "b");
        store.get_or_insert_with(30, || "c");
        assert_eq!(store.total_bytes(), 0);

        // First transition from 0 updates total_bytes; subsequent calls are ignored.
        store.record_bytes(10, 128);
        store.record_bytes(10, 999);
        store.record_bytes(20, 256);
        store.record_bytes(30, 512);
        assert_eq!(store.total_bytes(), 128 + 256 + 512);

        // Touch 10 so 20 is oldest.
        store.get_or_insert_with(10, || "unreachable");
        let trimmed = store.trim_to(2);
        assert_eq!(trimmed, vec!["b"]);
        assert_eq!(store.len(), 2);
        assert_eq!(store.total_bytes(), 128 + 512);

        let emptied = store.trim_to(0);
        assert_eq!(emptied.len(), 2);
        assert_eq!(store.len(), 0);
        assert_eq!(store.total_bytes(), 0);

        // Drain clears everything as well.
        store.get_or_insert_with(40, || "d");
        store.record_bytes(40, 64);
        assert_eq!(store.total_bytes(), 64);
        assert_eq!(store.drain_all(), vec!["d"]);
        assert_eq!(store.len(), 0);
        assert_eq!(store.total_bytes(), 0);
    }
}

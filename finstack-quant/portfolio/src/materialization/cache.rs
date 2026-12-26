//! Bounded, thread-safe cache for decoded instrument artifacts.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use finstack_quant_core::FxHashMap;
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies};

use crate::dependencies::MarketFactorKey;

const DEFAULT_MAX_ENTRIES: usize = 4_096;
const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CacheKey {
    content_hash: String,
    instrument_contract_version: u32,
    canonical_version: String,
}

impl CacheKey {
    pub(super) fn new(
        content_hash: String,
        instrument_contract_version: u32,
        canonical_version: &str,
    ) -> Self {
        Self {
            content_hash,
            instrument_contract_version,
            canonical_version: canonical_version.to_string(),
        }
    }
}

pub(super) struct CachedArtifact {
    pub(super) instrument: Arc<dyn Instrument>,
    pub(super) dependencies: MarketDependencies,
    pub(super) flattened_keys: Box<[MarketFactorKey]>,
}

struct LruNode {
    key: CacheKey,
    artifact: Arc<CachedArtifact>,
    encoded_bytes: usize,
    prev: Option<usize>,
    next: Option<usize>,
}

enum InFlightState {
    Pending,
    Ready(Arc<CachedArtifact>),
    Failed,
}

struct InFlightSlot {
    state: Mutex<InFlightState>,
    ready: Condvar,
}

impl InFlightSlot {
    fn new() -> Self {
        Self {
            state: Mutex::new(InFlightState::Pending),
            ready: Condvar::new(),
        }
    }
}

struct CacheState {
    entries: FxHashMap<CacheKey, usize>,
    nodes: Vec<Option<LruNode>>,
    free_slots: Vec<usize>,
    lru_head: Option<usize>,
    mru_tail: Option<usize>,
    encoded_bytes: usize,
    decode_count: usize,
    in_flight: FxHashMap<CacheKey, Arc<InFlightSlot>>,
}

impl CacheState {
    fn new() -> Self {
        Self {
            entries: FxHashMap::default(),
            nodes: Vec::new(),
            free_slots: Vec::new(),
            lru_head: None,
            mru_tail: None,
            encoded_bytes: 0,
            decode_count: 0,
            in_flight: FxHashMap::default(),
        }
    }

    fn move_to_mru(&mut self, idx: usize) {
        if self.mru_tail == Some(idx) {
            return;
        }
        let Some(Some(node)) = self.nodes.get(idx) else {
            return;
        };
        let prev = node.prev;
        let next = node.next;

        if let Some(prev_idx) = prev {
            if let Some(Some(prev_node)) = self.nodes.get_mut(prev_idx) {
                prev_node.next = next;
            }
        } else {
            self.lru_head = next;
        }
        if let Some(next_idx) = next
            && let Some(Some(next_node)) = self.nodes.get_mut(next_idx)
        {
            next_node.prev = prev;
        }

        let old_tail = self.mru_tail;
        if let Some(tail_idx) = old_tail {
            if let Some(Some(tail_node)) = self.nodes.get_mut(tail_idx) {
                tail_node.next = Some(idx);
            }
        } else {
            self.lru_head = Some(idx);
        }

        if let Some(Some(node)) = self.nodes.get_mut(idx) {
            node.prev = old_tail;
            node.next = None;
        }
        self.mru_tail = Some(idx);
    }

    fn insert_mru(&mut self, key: CacheKey, artifact: Arc<CachedArtifact>, encoded_bytes: usize) {
        let old_tail = self.mru_tail;
        let node = LruNode {
            key: key.clone(),
            artifact,
            encoded_bytes,
            prev: old_tail,
            next: None,
        };
        let idx = if let Some(slot) = self.free_slots.pop() {
            if let Some(cell) = self.nodes.get_mut(slot) {
                *cell = Some(node);
                slot
            } else {
                let new_idx = self.nodes.len();
                self.nodes.push(Some(node));
                new_idx
            }
        } else {
            let new_idx = self.nodes.len();
            self.nodes.push(Some(node));
            new_idx
        };

        if let Some(tail_idx) = old_tail {
            if let Some(Some(tail_node)) = self.nodes.get_mut(tail_idx) {
                tail_node.next = Some(idx);
            }
        } else {
            self.lru_head = Some(idx);
        }
        self.mru_tail = Some(idx);
        self.encoded_bytes = self.encoded_bytes.saturating_add(encoded_bytes);
        self.entries.insert(key, idx);
    }

    fn evict_lru(&mut self) -> bool {
        let Some(head_idx) = self.lru_head else {
            return false;
        };
        let Some(node) = self.nodes.get_mut(head_idx).and_then(Option::take) else {
            self.lru_head = None;
            self.mru_tail = None;
            return false;
        };
        self.free_slots.push(head_idx);
        self.lru_head = node.next;
        if let Some(next_idx) = node.next {
            if let Some(Some(next_node)) = self.nodes.get_mut(next_idx) {
                next_node.prev = None;
            }
        } else {
            self.mru_tail = None;
        }
        self.entries.remove(&node.key);
        self.encoded_bytes = self.encoded_bytes.saturating_sub(node.encoded_bytes);
        true
    }
}

enum LookupOutcome {
    Hit(Arc<CachedArtifact>),
    Wait(Arc<InFlightSlot>),
    Decode(Option<Arc<InFlightSlot>>),
}

struct InFlightGuard<'a> {
    cache: &'a InstrumentArtifactCache,
    key: &'a CacheKey,
    slot: Arc<InFlightSlot>,
    completed: bool,
}

impl InFlightGuard<'_> {
    fn complete_ready(mut self, artifact: Arc<CachedArtifact>) {
        self.completed = true;
        let mut state = lock_mutex(&self.slot.state);
        *state = InFlightState::Ready(artifact);
        self.slot.ready.notify_all();
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        {
            let mut state = lock_mutex(&self.cache.state);
            remove_in_flight_if_same(&mut state.in_flight, self.key, &self.slot);
        }
        let mut slot_state = lock_mutex(&self.slot.state);
        *slot_state = InFlightState::Failed;
        self.slot.ready.notify_all();
    }
}

fn remove_in_flight_if_same(
    in_flight: &mut FxHashMap<CacheKey, Arc<InFlightSlot>>,
    key: &CacheKey,
    slot: &Arc<InFlightSlot>,
) {
    let matches = in_flight
        .get(key)
        .is_some_and(|existing| Arc::ptr_eq(existing, slot));
    if matches {
        in_flight.remove(key);
    }
}

/// Shared content-addressed cache for decoded instrument artifacts.
///
/// Entries are keyed by canonical content hash, instrument contract version,
/// and canonicalization version. The least-recently-used entry is evicted in
/// O(1) time when either the entry or encoded-byte budget would be exceeded.
/// Returned [`Arc`] values remain valid after eviction.
///
/// Cache misses are decoded outside the global cache lock using per-key
/// single-flight coordination, so distinct keys decode concurrently while
/// concurrent requests for the same key share a single decode. If a thread
/// panics while holding a standard-library lock, later operations recover the
/// protected state from the poisoned lock rather than failing permanently.
pub struct InstrumentArtifactCache {
    state: Mutex<CacheState>,
    max_entries: usize,
    max_bytes: usize,
}

impl InstrumentArtifactCache {
    /// Create a cache with a caller-selected entry budget.
    ///
    /// The encoded-byte budget remains the bounded 64 MiB default. A capacity
    /// of zero disables retention while preserving correct materialization.
    ///
    /// # Arguments
    ///
    /// * `max_entries` - Maximum number of decoded artifacts retained.
    ///
    /// # Returns
    ///
    /// An empty thread-safe cache with the requested entry budget.
    #[must_use]
    pub fn with_capacity(max_entries: usize) -> Self {
        Self::with_limits(max_entries, DEFAULT_MAX_BYTES)
    }

    /// Create a cache with explicit entry and encoded-byte budgets.
    ///
    /// # Arguments
    ///
    /// * `max_entries` - Maximum number of decoded artifacts retained.
    /// * `max_bytes` - Maximum sum of source-envelope bytes represented by
    ///   retained artifacts.
    ///
    /// # Returns
    ///
    /// An empty thread-safe cache with both requested budgets.
    #[must_use]
    pub fn with_limits(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            state: Mutex::new(CacheState::new()),
            max_entries,
            max_bytes,
        }
    }

    /// Return the current number of retained decoded artifacts.
    ///
    /// # Returns
    ///
    /// Entry count bounded by the cache's configured capacity.
    #[must_use]
    pub fn len(&self) -> usize {
        lock_mutex(&self.state).entries.len()
    }

    /// Return whether the cache currently retains no decoded artifacts.
    ///
    /// # Returns
    ///
    /// `true` when [`Self::len`] is zero.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Return the cumulative number of successful cache-miss decodes.
    ///
    /// This instrumentation distinguishes unique semantic decodes from
    /// position count and allows callers to verify warm-cache behavior.
    ///
    /// # Returns
    ///
    /// Successful artifact decodes performed by this cache instance.
    #[must_use]
    pub fn decode_count(&self) -> usize {
        lock_mutex(&self.state).decode_count
    }

    pub(super) fn get_or_decode<F>(
        &self,
        key: CacheKey,
        decode: F,
    ) -> crate::Result<(Arc<CachedArtifact>, bool)>
    where
        F: FnOnce() -> crate::Result<(CachedArtifact, usize)>,
    {
        loop {
            let outcome = {
                let mut state = lock_mutex(&self.state);
                if let Some(&idx) = state.entries.get(&key) {
                    if let Some(Some(node)) = state.nodes.get(idx) {
                        let artifact = Arc::clone(&node.artifact);
                        state.move_to_mru(idx);
                        LookupOutcome::Hit(artifact)
                    } else {
                        state.entries.remove(&key);
                        LookupOutcome::Decode(None)
                    }
                } else if self.max_entries == 0 || self.max_bytes == 0 {
                    LookupOutcome::Decode(None)
                } else if let Some(slot) = state.in_flight.get(&key) {
                    LookupOutcome::Wait(Arc::clone(slot))
                } else {
                    let slot = Arc::new(InFlightSlot::new());
                    state.in_flight.insert(key.clone(), Arc::clone(&slot));
                    LookupOutcome::Decode(Some(slot))
                }
            };

            match outcome {
                LookupOutcome::Hit(artifact) => return Ok((artifact, true)),
                LookupOutcome::Wait(slot) => {
                    let mut guard = lock_mutex(&slot.state);
                    loop {
                        match &*guard {
                            InFlightState::Pending => {
                                guard = wait_condvar(&slot.ready, guard);
                            }
                            InFlightState::Ready(artifact) => {
                                return Ok((Arc::clone(artifact), true));
                            }
                            InFlightState::Failed => break,
                        }
                    }
                }
                LookupOutcome::Decode(slot) => {
                    let mut guard = slot.map(|slot| InFlightGuard {
                        cache: self,
                        key: &key,
                        slot,
                        completed: false,
                    });

                    let (artifact, encoded_bytes) = decode()?;
                    let artifact = Arc::new(artifact);

                    {
                        let mut state = lock_mutex(&self.state);
                        state.decode_count = state.decode_count.saturating_add(1);
                        if let Some(ref active) = guard {
                            remove_in_flight_if_same(&mut state.in_flight, &key, &active.slot);
                        }
                        if self.max_entries > 0
                            && self.max_bytes > 0
                            && encoded_bytes <= self.max_bytes
                        {
                            if let Some(&idx) = state.entries.get(&key) {
                                state.move_to_mru(idx);
                            } else {
                                while state.entries.len() >= self.max_entries
                                    || state.encoded_bytes > self.max_bytes - encoded_bytes
                                {
                                    if !state.evict_lru() {
                                        break;
                                    }
                                }
                                state.insert_mru(key.clone(), Arc::clone(&artifact), encoded_bytes);
                            }
                        }
                    }

                    if let Some(active) = guard.take() {
                        active.complete_ready(Arc::clone(&artifact));
                    }
                    return Ok((artifact, false));
                }
            }
        }
    }
}

impl Default for InstrumentArtifactCache {
    fn default() -> Self {
        Self::with_limits(DEFAULT_MAX_ENTRIES, DEFAULT_MAX_BYTES)
    }
}

fn lock_mutex<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    match lock.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn wait_condvar<'a, T>(condvar: &Condvar, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    match condvar.wait(guard) {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier, mpsc};
    use std::thread;
    use std::time::Duration;

    use super::{CacheKey, CachedArtifact, InstrumentArtifactCache};
    use crate::Error;
    use finstack_quant_core::FxHashMap;
    use finstack_quant_valuations::instruments::Instrument;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    fn sample_artifact(id: &str) -> CachedArtifact {
        let mut dep = Deposit::example().expect("example deposit");
        dep.id = id.into();
        let instrument: Arc<dyn Instrument> = Arc::new(dep);
        let dependencies = instrument.market_dependencies().expect("deps");
        let flattened_keys = crate::dependencies::flatten_dependencies(&dependencies)
            .into_iter()
            .collect();
        CachedArtifact {
            instrument,
            dependencies,
            flattened_keys,
        }
    }

    fn key(name: &str) -> CacheKey {
        CacheKey::new(format!("sha256:{name}"), 1, "c1")
    }

    #[test]
    fn same_hash_with_different_version_axes_misses() {
        let baseline = CacheKey::new("sha256:same".to_string(), 1, "c1");
        let mut entries = FxHashMap::default();
        entries.insert(baseline, ());

        assert!(!entries.contains_key(&CacheKey::new("sha256:same".to_string(), 2, "c1")));
        assert!(!entries.contains_key(&CacheKey::new("sha256:same".to_string(), 1, "c2")));
    }

    #[test]
    fn poisoned_std_lock_recovers_for_reads_and_writes() {
        let cache = Arc::new(InstrumentArtifactCache::default());
        let poisoner = Arc::clone(&cache);
        let result = thread::spawn(move || {
            let _guard = poisoner
                .state
                .lock()
                .expect("lock starts healthy before deliberate poison");
            panic!("deliberately poison cache lock");
        })
        .join();
        assert!(result.is_err());

        assert!(cache.is_empty());
        super::lock_mutex(&cache.state).decode_count = 7;
        assert_eq!(cache.decode_count(), 7);

        let (artifact, hit) = cache
            .get_or_decode(key("recovered"), || Ok((sample_artifact("DEP-R"), 64)))
            .expect("cache operations recover after poison");
        assert!(!hit);
        assert_eq!(artifact.instrument.id(), "DEP-R");
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.decode_count(), 8);
    }

    #[test]
    fn lru_hit_promotes_entry_to_mru_before_eviction() {
        let cache = InstrumentArtifactCache::with_capacity(2);
        let (_, hit_a) = cache
            .get_or_decode(key("A"), || Ok((sample_artifact("A"), 100)))
            .expect("decode A");
        let (_, hit_b) = cache
            .get_or_decode(key("B"), || Ok((sample_artifact("B"), 100)))
            .expect("decode B");
        assert!(!hit_a && !hit_b);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.decode_count(), 2);

        // Hit A to promote it to MRU (LRU order becomes [B, A]).
        let (a_hit, hit_a2) = cache
            .get_or_decode(key("A"), || panic!("A must hit"))
            .expect("hit A");
        assert!(hit_a2);
        assert_eq!(a_hit.instrument.id(), "A");
        assert_eq!(cache.decode_count(), 2);

        // Insert C -> evicts LRU = B, retains A and C.
        let (_, hit_c) = cache
            .get_or_decode(key("C"), || Ok((sample_artifact("C"), 100)))
            .expect("decode C");
        assert!(!hit_c);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.decode_count(), 3);

        // A must still hit; B must miss and re-decode.
        let (_, hit_a3) = cache
            .get_or_decode(key("A"), || panic!("A must remain cached"))
            .expect("A hit after C");
        assert!(hit_a3);
        assert_eq!(cache.decode_count(), 3);

        let (_, hit_b2) = cache
            .get_or_decode(key("B"), || Ok((sample_artifact("B"), 100)))
            .expect("re-decode B");
        assert!(!hit_b2);
        assert_eq!(cache.decode_count(), 4);
    }

    #[test]
    fn zero_capacity_and_oversized_entries_do_not_retain_or_evict() {
        let zero_cache = InstrumentArtifactCache::with_capacity(0);
        let (_, hit1) = zero_cache
            .get_or_decode(key("Z"), || Ok((sample_artifact("Z"), 64)))
            .expect("first decode");
        let (_, hit2) = zero_cache
            .get_or_decode(key("Z"), || Ok((sample_artifact("Z"), 64)))
            .expect("second decode");
        assert!(!hit1 && !hit2);
        assert!(zero_cache.is_empty());
        assert_eq!(zero_cache.len(), 0);
        assert_eq!(zero_cache.decode_count(), 2);

        let bounded = InstrumentArtifactCache::with_limits(4, 100);
        bounded
            .get_or_decode(key("SMALL"), || Ok((sample_artifact("SMALL"), 60)))
            .expect("small decode");
        assert_eq!(bounded.len(), 1);

        let (_, hit_big) = bounded
            .get_or_decode(key("BIG"), || Ok((sample_artifact("BIG"), 250)))
            .expect("oversized decode succeeds");
        assert!(!hit_big);
        assert_eq!(bounded.len(), 1);
        assert_eq!(bounded.decode_count(), 2);

        // SMALL must NOT have been evicted by oversized BIG.
        let (_, hit_small) = bounded
            .get_or_decode(key("SMALL"), || panic!("SMALL must stay cached"))
            .expect("small still cached");
        assert!(hit_small);
        assert_eq!(bounded.decode_count(), 2);
    }

    #[test]
    fn decode_error_does_not_poison_cache_or_increment_decode_count() {
        let cache = InstrumentArtifactCache::with_capacity(4);
        let err = cache
            .get_or_decode(key("BAD"), || Err(Error::invalid_input("decode failed")))
            .err()
            .expect("error propagates");
        assert!(err.to_string().contains("decode failed"));
        assert!(cache.is_empty());
        assert_eq!(cache.decode_count(), 0);
        assert!(super::lock_mutex(&cache.state).in_flight.is_empty());

        let (artifact, hit) = cache
            .get_or_decode(key("BAD"), || Ok((sample_artifact("GOOD"), 64)))
            .expect("retry succeeds cleanly");
        assert!(!hit);
        assert_eq!(artifact.instrument.id(), "GOOD");
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.decode_count(), 1);

        let (_, hit2) = cache
            .get_or_decode(key("BAD"), || panic!("must hit"))
            .expect("subsequent hit");
        assert!(hit2);
        assert_eq!(cache.decode_count(), 1);
    }

    #[test]
    fn concurrent_distinct_keys_decode_in_parallel_without_holding_global_lock() {
        let cache = Arc::new(InstrumentArtifactCache::with_capacity(8));
        // Pre-populate K0 so we can also prove cache hits do not block on decodes.
        cache
            .get_or_decode(key("K0"), || Ok((sample_artifact("K0"), 64)))
            .expect("pre-populate K0");

        let (k1_entered_tx, k1_entered_rx) = mpsc::channel();
        let (k2_entered_tx, k2_entered_rx) = mpsc::channel();
        let (release_k1_tx, release_k1_rx) = mpsc::channel();
        let (release_k2_tx, release_k2_rx) = mpsc::channel();

        let c1 = Arc::clone(&cache);
        let t1 = thread::spawn(move || {
            c1.get_or_decode(key("K1"), || {
                k1_entered_tx.send(()).expect("signal K1 entered");
                release_k1_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("release K1");
                Ok((sample_artifact("K1"), 64))
            })
        });

        let c2 = Arc::clone(&cache);
        let t2 = thread::spawn(move || {
            c2.get_or_decode(key("K2"), || {
                k2_entered_tx.send(()).expect("signal K2 entered");
                release_k2_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("release K2");
                Ok((sample_artifact("K2"), 64))
            })
        });

        // Both K1 and K2 must enter decode concurrently without deadlock.
        k1_entered_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("K1 must enter decode");
        k2_entered_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("K2 must enter decode while K1 is still decoding (no global lock held)");

        // While both K1 and K2 are paused inside decode(), a hit on K0 must succeed immediately.
        let (k0, k0_hit) = cache
            .get_or_decode(key("K0"), || panic!("K0 must hit immediately"))
            .expect("K0 hit while K1/K2 decode");
        assert!(k0_hit);
        assert_eq!(k0.instrument.id(), "K0");

        release_k1_tx.send(()).expect("unblock K1");
        release_k2_tx.send(()).expect("unblock K2");
        let (a1, h1) = t1.join().expect("t1 join").expect("K1 ok");
        let (a2, h2) = t2.join().expect("t2 join").expect("K2 ok");
        assert!(!h1 && !h2);
        assert_eq!(a1.instrument.id(), "K1");
        assert_eq!(a2.instrument.id(), "K2");
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.decode_count(), 3);
    }

    #[test]
    fn concurrent_same_key_single_flight_and_failed_or_panicking_leader_handover() {
        // Part A: 8 barrier-synchronized threads request the same key -> 1 decode, 7 hits, shared Arc.
        let cache = Arc::new(InstrumentArtifactCache::with_capacity(8));
        let barrier = Arc::new(Barrier::new(8));
        let misses = Arc::new(AtomicUsize::new(0));
        let hits = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let cache = Arc::clone(&cache);
                let barrier = Arc::clone(&barrier);
                let misses = Arc::clone(&misses);
                let hits = Arc::clone(&hits);
                thread::spawn(move || {
                    barrier.wait();
                    let (artifact, hit) = cache
                        .get_or_decode(key("SHARED"), || Ok((sample_artifact("SHARED"), 64)))
                        .expect("shared decode");
                    if hit {
                        hits.fetch_add(1, Ordering::Relaxed);
                    } else {
                        misses.fetch_add(1, Ordering::Relaxed);
                    }
                    artifact
                })
            })
            .collect();
        let artifacts: Vec<_> = handles
            .into_iter()
            .map(|h| h.join().expect("worker join"))
            .collect();
        assert_eq!(cache.decode_count(), 1);
        assert_eq!(cache.len(), 1);
        assert_eq!(misses.load(Ordering::Relaxed), 1);
        assert_eq!(hits.load(Ordering::Relaxed), 7);
        for artifact in &artifacts[1..] {
            assert!(Arc::ptr_eq(&artifacts[0], artifact));
        }

        // Part B: Leader returns Err -> waiting follower wakes cleanly and succeeds on its own decode.
        let err_cache = Arc::new(InstrumentArtifactCache::with_capacity(4));
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let c1 = Arc::clone(&err_cache);
        let leader = thread::spawn(move || {
            c1.get_or_decode(key("HANDOVER-ERR"), || {
                entered_tx.send(()).expect("leader entered");
                release_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("leader release");
                Err(Error::invalid_input("leader failed"))
            })
        });
        entered_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("leader entered decode");

        let c2 = Arc::clone(&err_cache);
        let follower = thread::spawn(move || {
            c2.get_or_decode(key("HANDOVER-ERR"), || {
                Ok((sample_artifact("FOLLOWER-OK"), 64))
            })
        });
        // Give follower a moment to register on the in-flight slot before releasing leader.
        thread::sleep(Duration::from_millis(20));
        release_tx.send(()).expect("release leader");

        assert!(leader.join().expect("leader join").is_err());
        let (follower_artifact, follower_hit) = follower
            .join()
            .expect("follower join")
            .expect("follower ok");
        assert!(!follower_hit);
        assert_eq!(follower_artifact.instrument.id(), "FOLLOWER-OK");
        assert_eq!(err_cache.len(), 1);
        assert_eq!(err_cache.decode_count(), 1);
        assert!(super::lock_mutex(&err_cache.state).in_flight.is_empty());

        // Part C: Leader panics inside decode() -> waiting follower wakes cleanly and succeeds.
        let panic_cache = Arc::new(InstrumentArtifactCache::with_capacity(4));
        let (p_entered_tx, p_entered_rx) = mpsc::channel();
        let (p_release_tx, p_release_rx) = mpsc::channel();
        let pc1 = Arc::clone(&panic_cache);
        let panicking_leader = thread::spawn(move || {
            let _ = pc1.get_or_decode(key("HANDOVER-PANIC"), || {
                p_entered_tx.send(()).expect("panic leader entered");
                p_release_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("panic leader release");
                panic!("deliberate decode panic");
            });
        });
        p_entered_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("panic leader entered decode");

        let pc2 = Arc::clone(&panic_cache);
        let panic_follower = thread::spawn(move || {
            pc2.get_or_decode(key("HANDOVER-PANIC"), || {
                Ok((sample_artifact("RECOVERED-OK"), 64))
            })
        });
        thread::sleep(Duration::from_millis(20));
        p_release_tx.send(()).expect("release panicking leader");

        assert!(panicking_leader.join().is_err());
        let (recovered, rec_hit) = panic_follower
            .join()
            .expect("follower must not deadlock or panic")
            .expect("follower succeeds after leader panic");
        assert!(!rec_hit);
        assert_eq!(recovered.instrument.id(), "RECOVERED-OK");
        assert_eq!(panic_cache.len(), 1);
        assert_eq!(panic_cache.decode_count(), 1);
        assert!(super::lock_mutex(&panic_cache.state).in_flight.is_empty());
    }
}

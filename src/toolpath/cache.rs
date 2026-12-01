//! Per-operation cache (`OpKey`, bounded LRU `Cache`) for `Strategy::prepare` and `Strategy::plan`.
//!
//! `OpKey` hashes everything a strategy's `prepare` and `plan` read (except the tool's starting position
//! `from`, which keys the plan memo beside `OpKey`). `stale::stale_ops` builds on the exact same key so
//! the UI's "updating" marks and cache invalidation cannot disagree.
use crate::model::{Machine, ProjectData, Units};
use super::strategy::{Planned, Prepared};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::Hasher;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Default memory budget for cached `Prepared` operation geometry (256 MB).
pub const DEFAULT_PREP_MAX_BYTES: usize = 256 * 1024 * 1024;
/// Default memory budget for memoised `Planned` operation toolpaths (128 MB).
pub const DEFAULT_PLAN_MAX_BYTES: usize = 128 * 1024 * 1024;

/// 128-bit in-process content key for one operation's `prepare` inputs. Never leaves the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpKey([u64; 2]);

/// Streams bytes directly into two independent deterministic 64-bit hashers (SipHash-1-3 and FNV-1a)
/// without allocating an intermediate JSON buffer.
struct DualHashWriter {
    sip: DefaultHasher,
    fnv: u64,
}

impl DualHashWriter {
    fn new() -> Self {
        Self { sip: DefaultHasher::new(), fnv: 0xcbf2_9ce4_8422_2325 }
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.sip.write(bytes);
        let mut h = self.fnv;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.fnv = h;
    }

    fn finish(self) -> OpKey {
        OpKey([self.sip.finish(), self.fnv])
    }
}

impl Write for DualHashWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.feed(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}

fn write_json<T: serde::Serialize>(w: &mut DualHashWriter, val: &T) {
    let _ = serde_json::to_writer(&mut *w, val);
    w.feed(&[0xff]);
}

/// Computes the [`OpKey`] for operation `k` in `data` under normalized `machine` and output `units`.
///
/// Covers every input that `Strategy::prepare` and `Strategy::plan` read (apart from the tool's start
/// position `from`, which is paired with `OpKey` in the plan memo):
/// - operation index `k`, output `units`, active locale (for translated notes)
/// - `OpParams` with `preset` cleared (the preset link is only a name)
/// - the cut parts of shapes used by the operation (`stale::cut_part`, plus loop indices when manual tabs exist)
/// - the operation's tools (`main`, `second`, `detail`) after `Machine::hold`
/// - stock dimensions `(w, h, t)`, job `(safe, air)`, machine limits and rigidity
/// - relief height map for `"relief"` and `"photo"` operations
pub fn op_key(data: &ProjectData, machine: &Machine, k: usize, units: Units) -> OpKey {
    let expanded = crate::arrays::expand(data);
    let data = expanded.as_ref();
    let mut w = DualHashWriter::new();
    let Some(o) = data.ops.get(k) else {
        write_json(&mut w, &(k, "missing"));
        return w.finish();
    };
    write_json(&mut w, &(k, matches!(units, Units::Imperial), crate::i18n::language()));
    let mut params = o.p.clone();
    params.preset = None;
    write_json(&mut w, &params);

    let has_manual_tabs = o.p.tab_pts.is_some();
    for (idx, l) in data.loops.iter().enumerate() {
        if !l.uses_operation(o.id) { continue; }
        let idx_tag = has_manual_tabs.then_some(idx);
        write_json(&mut w, &(idx_tag, crate::stale::cut_part(l)));
    }
    w.feed(&[0xfe]);

    let held = |id: &str| data.tools.iter().find(|t| t.id == id).map(|t| machine.hold(t));
    let main = held(&o.p.tool);
    let second = o.p.second_tool().and_then(held);
    let detail = o.p.detail_tool().and_then(held);
    write_json(&mut w, &(main, second, detail));

    write_json(&mut w, &(
        data.stock.w,
        data.stock.h,
        data.stock.t,
        data.job.safe,
        data.job.air,
        machine.rpm_min,
        machine.rpm_max,
        machine.feed_max,
        machine.plunge_max,
        &machine.rigid,
    ));

    if matches!(o.p.kind.as_str(), "relief" | "photo") {
        if let Some(rel) = &data.relief {
            write_json(&mut w, &(true, rel.nx, rel.ny, rel.res, rel.zmax, rel.x, rel.y, rel.scale, rel.edge));
            w.feed(rel.hm.as_bytes());
            w.feed(&[0xfd]);
        } else {
            write_json(&mut w, &false);
        }
    }

    w.finish()
}

/// Bit-exact representation of a 3D starting point `[f64; 3]`, used beside `OpKey` in the plan memo.
#[inline]
fn from_bits(from: [f64; 3]) -> [u64; 3] {
    [from[0].to_bits(), from[1].to_bits(), from[2].to_bits()]
}

struct LruMap<K, V> {
    entries: HashMap<K, (u64, usize, V)>,
    tick: u64,
    bytes: usize,
    max_bytes: usize,
}

impl<K: Eq + std::hash::Hash + Copy, V: Clone> LruMap<K, V> {
    fn new(max_bytes: usize) -> Self {
        Self { entries: HashMap::new(), tick: 0, bytes: 0, max_bytes }
    }

    fn get(&mut self, key: &K) -> Option<V> {
        let entry = self.entries.get_mut(key)?;
        self.tick += 1;
        entry.0 = self.tick;
        Some(entry.2.clone())
    }

    fn insert(&mut self, key: K, bytes: usize, val: V) {
        if self.max_bytes == 0 || bytes > self.max_bytes {
            return;
        }
        if let Some((_, old_bytes, _)) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(old_bytes);
        }
        while self.bytes + bytes > self.max_bytes {
            let Some((&oldest, _)) = self.entries.iter().min_by_key(|(_, (t, _, _))| *t) else { break };
            if let Some((_, b, _)) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(b);
            }
        }
        self.tick += 1;
        self.bytes += bytes;
        self.entries.insert(key, (self.tick, bytes, val));
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}

/// Counters and memory usage reported by [`Cache::stats`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub prepare_hits: usize,
    pub prepare_runs: usize,
    pub plan_hits: usize,
    pub plan_runs: usize,
    pub prep_entries: usize,
    pub prep_bytes: usize,
    pub plan_entries: usize,
    pub plan_bytes: usize,
}

struct CacheState {
    prep: LruMap<OpKey, Arc<Prepared>>,
    plan: LruMap<(OpKey, [u64; 3]), Arc<Planned>>,
}

struct CacheInner {
    enabled: bool,
    state: Mutex<CacheState>,
    prepare_hits: AtomicUsize,
    prepare_runs: AtomicUsize,
    plan_hits: AtomicUsize,
    plan_runs: AtomicUsize,
}

/// Thread-safe, cloneable handle to the per-operation `prepare` + `plan` cache.
#[derive(Clone)]
pub struct Cache(Arc<CacheInner>);

impl Default for Cache {
    fn default() -> Self { Self::new() }
}

fn env_no_cache() -> bool {
    std::env::var_os("PUTIACNC_NO_CACHE").is_some_and(|v| !v.is_empty() && v != "0")
}

impl Cache {
    /// Creates a cache with the default memory budgets (256 MB prepared, 128 MB plans),
    /// disabled when `PUTIACNC_NO_CACHE=1` is set in the environment.
    pub fn new() -> Self {
        if env_no_cache() {
            Self::disabled()
        } else {
            Self::with_budget(DEFAULT_PREP_MAX_BYTES, DEFAULT_PLAN_MAX_BYTES)
        }
    }

    /// Creates an enabled cache with explicit byte budgets (ignores `PUTIACNC_NO_CACHE`).
    pub fn with_budget(prep_max_bytes: usize, plan_max_bytes: usize) -> Self {
        Self(Arc::new(CacheInner {
            enabled: prep_max_bytes > 0 || plan_max_bytes > 0,
            state: Mutex::new(CacheState {
                prep: LruMap::new(prep_max_bytes),
                plan: LruMap::new(plan_max_bytes),
            }),
            prepare_hits: AtomicUsize::new(0),
            prepare_runs: AtomicUsize::new(0),
            plan_hits: AtomicUsize::new(0),
            plan_runs: AtomicUsize::new(0),
        }))
    }

    /// Creates a disabled cache that stores nothing while still recording run counts.
    pub fn disabled() -> Self {
        Self(Arc::new(CacheInner {
            enabled: false,
            state: Mutex::new(CacheState {
                prep: LruMap::new(0),
                plan: LruMap::new(0),
            }),
            prepare_hits: AtomicUsize::new(0),
            prepare_runs: AtomicUsize::new(0),
            plan_hits: AtomicUsize::new(0),
            plan_runs: AtomicUsize::new(0),
        }))
    }

    pub fn is_enabled(&self) -> bool { self.0.enabled }

    pub fn clear(&self) {
        if let Ok(mut s) = self.0.state.lock() {
            s.prep.clear();
            s.plan.clear();
        }
    }

    /// Resets hit/run counters while keeping cached entries intact.
    pub fn reset_counts(&self) {
        self.0.prepare_hits.store(0, Ordering::Relaxed);
        self.0.prepare_runs.store(0, Ordering::Relaxed);
        self.0.plan_hits.store(0, Ordering::Relaxed);
        self.0.plan_runs.store(0, Ordering::Relaxed);
    }

    pub fn stats(&self) -> CacheStats {
        let (prep_entries, prep_bytes, plan_entries, plan_bytes) = self.0.state.lock()
            .map(|s| (s.prep.entries.len(), s.prep.bytes, s.plan.entries.len(), s.plan.bytes))
            .unwrap_or((0, 0, 0, 0));
        CacheStats {
            prepare_hits: self.0.prepare_hits.load(Ordering::Relaxed),
            prepare_runs: self.0.prepare_runs.load(Ordering::Relaxed),
            plan_hits: self.0.plan_hits.load(Ordering::Relaxed),
            plan_runs: self.0.plan_runs.load(Ordering::Relaxed),
            prep_entries,
            prep_bytes,
            plan_entries,
            plan_bytes,
        }
    }

    pub(super) fn get_prep(&self, key: OpKey) -> Option<Arc<Prepared>> {
        if !self.0.enabled { return None; }
        let hit = self.0.state.lock().ok()?.prep.get(&key);
        if hit.is_some() {
            self.0.prepare_hits.fetch_add(1, Ordering::Relaxed);
        }
        hit
    }

    pub(super) fn record_prep_run(&self) {
        self.0.prepare_runs.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn insert_prep(&self, key: OpKey, prep: Arc<Prepared>) {
        if !self.0.enabled { return; }
        if let Ok(mut s) = self.0.state.lock() {
            s.prep.insert(key, prep.bytes, prep);
        }
    }

    pub(super) fn get_plan(&self, key: OpKey, from: [f64; 3]) -> Option<Arc<Planned>> {
        if !self.0.enabled { return None; }
        let hit = self.0.state.lock().ok()?.plan.get(&(key, from_bits(from)));
        if hit.is_some() {
            self.0.plan_hits.fetch_add(1, Ordering::Relaxed);
        }
        hit
    }

    pub(super) fn record_plan_run(&self) {
        self.0.plan_runs.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn insert_plan(&self, key: OpKey, from: [f64; 3], planned: Arc<Planned>) {
        if !self.0.enabled || !planned.produced { return; }
        let bytes = planned.estimated_bytes();
        if let Ok(mut s) = self.0.state.lock() {
            s.plan.insert((key, from_bits(from)), bytes, planned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lru_evicts_least_recently_used_and_respects_budget() {
        let mut lru: LruMap<u32, u32> = LruMap::new(100);
        lru.insert(1, 40, 10);
        lru.insert(2, 40, 20);
        // touch 1 so 2 becomes the least recently used
        assert_eq!(lru.get(&1), Some(10));
        lru.insert(3, 40, 30);
        assert_eq!(lru.get(&2), None, "2 should have been evicted");
        assert_eq!(lru.get(&1), Some(10));
        assert_eq!(lru.get(&3), Some(30));
        assert!(lru.bytes <= 100);
        // an oversized item is skipped rather than clearing valid entries
        lru.insert(4, 150, 40);
        assert_eq!(lru.get(&4), None);
        assert_eq!(lru.get(&1), Some(10));
    }
}

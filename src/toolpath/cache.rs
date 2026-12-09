//! Per-operation cache (`OpKey`, bounded LRU `Cache`) for `Strategy::prepare` and `Strategy::plan`.
//!
//! `OpKey` hashes everything a strategy's `prepare` and `plan` read (except the tool's starting position
//! `from`, which keys the plan memo beside `OpKey`). `stale::stale_ops` builds on the exact same key so
//! the UI's "updating" marks and cache invalidation cannot disagree.
use crate::opkind::OpKind;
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
/// - `OpParams` with `preset` and `tab_pts` cleared (the preset link is only a name; manual tabs are keyed with their
///   shape below), plus whether manual tabs are on at all
/// - the cut parts of shapes used by the operation (`stale::cut_part`), each paired with the `(u, v)` of the tabs
///   anchored to that shape when manual tabs exist (never a shape id or a tab's `s`)
/// - the operation's tools (`main`, `second`, `detail`) after `Machine::hold`
/// - stock dimensions `(w, h, t)`, job `(safe, air)`, machine limits and rigidity
/// - relief height map for `"relief"` and `"photo"` operations
pub fn op_key(data: &ProjectData, machine: &Machine, k: usize, units: Units) -> OpKey {
    let expanded = crate::expand::cutting(data);
    let data = expanded.as_ref();
    let mut w = DualHashWriter::new();
    let Some(o) = data.ops.get(k) else {
        write_json(&mut w, &(k, "missing"));
        return w.finish();
    };
    write_json(&mut w, &(k, matches!(units, Units::Imperial), crate::i18n::language()));
    let mut params = o.p.clone();
    params.preset = None;
    params.tab_pts = None;
    write_json(&mut w, &params);

    // `None` (evenly spaced tabs) differs from `Some(vec![])` (manual placement with no tab placed yet)
    write_json(&mut w, &o.p.tab_pts.is_some());
    for l in data.loops.iter().filter(|l| l.uses_operation(o.id)) {
        let tabs = o.p.tab_pts.as_ref().map(|v| {
            v.iter().filter(|t| t.s == l.id).map(|t| (t.u, t.v)).collect::<Vec<_>>()
        });
        write_json(&mut w, &(crate::stale::cut_part(l), tabs));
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

    if matches!(o.p.kind, OpKind::Relief | OpKind::Photo) {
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

/// Computes the motion- and obstacle-dependency key for operation `k`'s `plan` cache entry.
///
/// Strategies whose planning depends on machine motion parameters or fixture/envelope
/// obstacles (`OpKind::VCarve`) hash rapid speed, axis top speeds, acceleration, junction
/// deviation, time correction, machine work envelope, holder settings, and project clamps
/// here so edits invalidate only the affected plan while keeping position-free `Prepared`
/// geometry warm and leaving unrelated operations cached.
pub(super) fn plan_motion_key(data: &ProjectData, machine: &Machine, k: usize) -> OpKey {
    let Some(o) = data.ops.get(k) else {
        return OpKey([0, 0]);
    };
    if o.p.kind != OpKind::VCarve {
        return OpKey([0, 0]);
    }
    let mut w = DualHashWriter::new();
    write_json(&mut w, &(
        machine.rapid,
        machine.tsc,
        machine.rate,
        machine.rate_y,
        machine.rate_z,
        machine.accel,
        machine.accel_y,
        machine.accel_z,
        machine.junction,
        machine.x,
        machine.y,
        machine.z,
        machine.holder,
        machine.holder_on,
        data.machine.as_ref().map(|m| (m.x, m.y, m.z, m.holder, m.holder_on)),
        &data.clamps,
    ));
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
    plan: LruMap<(OpKey, OpKey, [u64; 3]), Arc<Planned>>,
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

    pub(super) fn get_plan(&self, key: OpKey, motion_key: OpKey, from: [f64; 3]) -> Option<Arc<Planned>> {
        if !self.0.enabled { return None; }
        let hit = self.0.state.lock().ok()?.plan.get(&(key, motion_key, from_bits(from)));
        if hit.is_some() {
            self.0.plan_hits.fetch_add(1, Ordering::Relaxed);
        }
        hit
    }

    pub(super) fn record_plan_run(&self) {
        self.0.plan_runs.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn insert_plan(&self, key: OpKey, motion_key: OpKey, from: [f64; 3], planned: Arc<Planned>) {
        if !self.0.enabled || !planned.produced { return; }
        let bytes = planned.estimated_bytes();
        if let Ok(mut s) = self.0.state.lock() {
            s.plan.insert((key, motion_key, from_bits(from)), bytes, planned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GridArray, Operation, TabPt};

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

    /// A profile operation on a 10 x 4 rectangle at (10, 10) (shape id 1), plus an unrelated shape (id 2).
    fn tab_project(tabs: Option<Vec<TabPt>>) -> ProjectData {
        let mut d = crate::shapes::blank_project().data;
        let tool = d.tools.iter().find(|t| t.shape == "flat").unwrap().id.clone();
        let mut p = crate::shapes::default_op_params(&tool);
        p.kind = OpKind::Outside;
        p.tabs = true;
        p.tab_pts = tabs;
        d.ops.push(Operation { name: String::new(), id: 1, p });
        let mut cut = crate::shapes::new_rect([10.0, 10.0], [20.0, 14.0], 0.0, 1);
        cut.id = 1;
        d.loops.push(cut);
        let mut other = crate::shapes::new_rect([40.0, 40.0], [50.0, 44.0], 0.0, 0);
        other.id = 2;
        d.loops.push(other);
        d
    }

    fn tab(u: f64, v: f64) -> TabPt { TabPt { s: 1, u, v } }

    fn key(d: &ProjectData) -> OpKey { op_key(d, &Machine::default(), 0, Units::Metric) }

    #[test]
    fn op_key_is_id_and_order_invariant_with_manual_tabs() {
        let base = tab_project(Some(vec![tab(0.25, 0.5)]));
        let k = key(&base);

        let mut reordered = base.clone();
        reordered.loops.swap(0, 1);
        assert_eq!(key(&reordered), k, "reordering shapes");

        let mut deleted = base.clone();
        deleted.loops.retain(|l| l.id != 2);
        assert_eq!(key(&deleted), k, "deleting an unrelated shape");

        let mut added = base.clone();
        let mut extra = crate::shapes::new_rect([60.0, 60.0], [70.0, 64.0], 0.0, 0);
        extra.id = 3;
        added.loops.push(extra);
        assert_eq!(key(&added), k, "adding an unrelated shape");

        // an unrelated live array, and its copy count
        let mut arrayed = base.clone();
        arrayed.loops[1].arr = Some(1);
        arrayed.arrays.push(GridArray { id: 1, cols: 3, rows: 2, ..GridArray::default() });
        assert_eq!(key(&arrayed), k, "an unrelated live array");
        arrayed.arrays[0].cols = 5;
        arrayed.arrays[0].rows = 4;
        assert_eq!(key(&arrayed), k, "an unrelated live array's copy count");

        // the shape and its tab renamed together: ids never enter the key
        let mut renamed = base.clone();
        renamed.loops[0].id = 99;
        renamed.ops[0].p.tab_pts.as_mut().unwrap()[0].s = 99;
        assert_eq!(key(&renamed), k, "renaming the shape and its tab id");
    }

    #[test]
    fn op_key_tracks_the_operations_manual_tabs() {
        let base = tab_project(Some(vec![tab(0.25, 0.5), tab(0.75, 0.5)]));
        let k = key(&base);

        let mut moved = base.clone();
        moved.ops[0].p.tab_pts.as_mut().unwrap()[0].u = 0.3;
        assert_ne!(key(&moved), k, "moving a tab");

        let mut added = base.clone();
        added.ops[0].p.tab_pts.as_mut().unwrap().push(tab(0.5, 0.0));
        assert_ne!(key(&added), k, "adding a tab");

        let mut removed = base.clone();
        removed.ops[0].p.tab_pts.as_mut().unwrap().pop();
        assert_ne!(key(&removed), k, "removing a tab");
    }

    #[test]
    fn op_key_tells_none_from_empty_manual_tabs() {
        let auto = tab_project(None);
        let empty = tab_project(Some(vec![]));
        assert_ne!(key(&auto), key(&empty), "None (auto) differs from Some(vec![]) (manual, none placed)");
    }

    /// Two profile operations: one on shape 1 (at x=10..20), one on shape 2 (at x=40..50) with manual tabs.
    /// `tabs_first` places the manual-tab op at index 0 so its starting position `from` is unaffected when the
    /// other op changes (testing both `prepare_hits` and `plan_hits`); `false` places it at index 1 so the
    /// edited op precedes it in `ops` (testing `op_key` invariance and `prepare_hits` even when `from` moves).
    fn two_op_manual_tab_project(tabs_first: bool) -> ProjectData {
        let mut d = crate::shapes::blank_project().data;
        d.stock.w = 200.0;
        d.stock.h = 150.0;
        let tool = d.tools.iter().find(|t| t.shape == "flat").unwrap().id.clone();
        let mut p_plain = crate::shapes::default_op_params(&tool);
        p_plain.kind = OpKind::Outside;
        let mut p_tabs = crate::shapes::default_op_params(&tool);
        p_tabs.kind = OpKind::Outside;
        p_tabs.tabs = true;
        p_tabs.tab_pts = Some(vec![TabPt { s: 2, u: 0.5, v: 0.0 }, TabPt { s: 2, u: 0.5, v: 1.0 }]);
        if tabs_first {
            d.ops.push(Operation { name: String::new(), id: 2, p: p_tabs });
            d.ops.push(Operation { name: String::new(), id: 1, p: p_plain });
        } else {
            d.ops.push(Operation { name: String::new(), id: 1, p: p_plain });
            d.ops.push(Operation { name: String::new(), id: 2, p: p_tabs });
        }
        let mut s1 = crate::shapes::new_rect([10.0, 10.0], [20.0, 20.0], 0.0, 1);
        s1.id = 1;
        let mut s2 = crate::shapes::new_rect([40.0, 10.0], [50.0, 20.0], 0.0, 2);
        s2.id = 2;
        d.loops = vec![s1, s2];
        d.sid = 2;
        d
    }

    #[test]
    fn editing_op1_or_array1_keeps_op2_manual_tab_cache_warm() {
        use crate::toolpath::{generate_cached_with, Cancel};
        let post = crate::post::for_machine(&Machine::default()).unwrap();
        let props = std::collections::BTreeMap::new();

        for (tabs_first, tab_op_idx) in [(true, 0usize), (false, 1usize)] {
            // 1. Plain shapes: adding, reordering, or deleting shapes of the other op keeps the manual-tab op cached.
            let mut base = two_op_manual_tab_project(tabs_first);
            let cache = Cache::new();
            generate_cached_with(&base, Units::Metric, &*post, &props, &cache, &Cancel::never()).unwrap();

            let mut added = base.clone();
            let mut extra = crate::shapes::new_rect([10.0, 30.0], [20.0, 40.0], 0.0, 1);
            extra.id = 3;
            added.loops.insert(0, extra);
            added.sid = 3;
            assert_eq!(
                op_key(&added, &Machine::default(), tab_op_idx, Units::Metric),
                op_key(&base, &Machine::default(), tab_op_idx, Units::Metric)
            );
            cache.reset_counts();
            generate_cached_with(&added, Units::Metric, &*post, &props, &cache, &Cancel::never()).unwrap();
            let s = cache.stats();
            assert!(s.prepare_hits >= 1, "manual-tab op should hit prepare cache after adding other op's shape: {s:?}");
            if tabs_first {
                assert!(s.plan_hits >= 1, "manual-tab op should also hit plan cache when its `from` is unchanged: {s:?}");
            }

            let mut reordered = added.clone();
            reordered.loops.reverse();
            assert_eq!(
                op_key(&reordered, &Machine::default(), tab_op_idx, Units::Metric),
                op_key(&base, &Machine::default(), tab_op_idx, Units::Metric)
            );
            cache.reset_counts();
            generate_cached_with(&reordered, Units::Metric, &*post, &props, &cache, &Cancel::never()).unwrap();
            let s = cache.stats();
            assert!(s.prepare_hits >= 1, "manual-tab op should hit prepare cache after reordering shapes: {s:?}");
            if tabs_first {
                assert!(s.plan_hits >= 1, "manual-tab op should hit plan cache after reordering shapes: {s:?}");
            }

            let mut deleted = added.clone();
            deleted.loops.retain(|l| l.id != 1);
            assert_eq!(
                op_key(&deleted, &Machine::default(), tab_op_idx, Units::Metric),
                op_key(&base, &Machine::default(), tab_op_idx, Units::Metric)
            );
            cache.reset_counts();
            generate_cached_with(&deleted, Units::Metric, &*post, &props, &cache, &Cancel::never()).unwrap();
            let s = cache.stats();
            assert!(s.prepare_hits >= 1, "manual-tab op should hit prepare cache after deleting other op's shape: {s:?}");
            if tabs_first {
                assert!(s.plan_hits >= 1, "manual-tab op should hit plan cache after deleting other op's shape: {s:?}");
            }

            // 2. Live arrays: growing live array 1's copy count keeps the manual-tab op on live array 2 cached.
            base.loops[0].arr = Some(1);
            base.loops[1].arr = Some(2);
            base.arrays.push(GridArray { id: 1, cols: 2, rows: 1, sx: 5.0, sy: 5.0, ..GridArray::default() });
            base.arrays.push(GridArray { id: 2, cols: 2, rows: 1, sx: 5.0, sy: 5.0, ..GridArray::default() });
            let cache = Cache::new();
            generate_cached_with(&base, Units::Metric, &*post, &props, &cache, &Cancel::never()).unwrap();

            let mut grown = base.clone();
            grown.arrays[0].cols = 3;
            grown.arrays[0].rows = 2;
            assert_eq!(
                op_key(&crate::expand::cutting(&grown), &Machine::default(), tab_op_idx, Units::Metric),
                op_key(&crate::expand::cutting(&base), &Machine::default(), tab_op_idx, Units::Metric),
                "changing live array 1's copy count must not change manual-tab op's key"
            );
            cache.reset_counts();
            generate_cached_with(&grown, Units::Metric, &*post, &props, &cache, &Cancel::never()).unwrap();
            let s = cache.stats();
            assert!(s.prepare_hits >= 1, "manual-tab op on live array 2 should hit prepare cache when array 1 grows: {s:?}");
            if tabs_first {
                assert!(s.plan_hits >= 1, "manual-tab op on live array 2 should hit plan cache when array 1 grows: {s:?}");
            }
        }
    }
}

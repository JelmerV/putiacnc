//! Baseline of today's snapshot undo history (extensible-architecture phase 0, acceptance row H4).
//!
//! `History` keeps a whole `ProjectData` clone per undo step (`src/history.rs`), capped at 60 steps. The typed edit
//! journal (extensible-architecture phases 1-2, R3.1) must beat this on retained memory for fixed-size edits and must not
//! regress single-edit latency. This file pins the two facts the journal replaces and, when asked, measures them:
//!
//! - `snapshot_history_is_capped_and_whole_project` (runs in CI): the cap and the whole-project snapshot.
//! - `history_baseline` (`#[ignore]`, release only): apply/undo/redo/continuous-frame latency and estimated retained
//!   bytes at 1k, 10k and 100k simple shapes. Run it with
//!   `cargo test --locked --release --test integration history_memory:: -- --ignored --nocapture`
//!   and copy the table into the phase log. It is a measurement, not a gate: it asserts nothing about time.
//!
//! The byte estimate counts what a snapshot copies: each shape's struct, its point, operation-id and name buffers.
//! It omits allocator overhead and the small fixed fields (stock, job, tools, operations), so it is a lower bound.
//! Shared pictures (`Relief::hm`, `Backdrop::img`) are `Arc<str>` and are not copied by a snapshot.
use patiocnc_core::document::Document;
use patiocnc_core::history::Scope;
use patiocnc_core::model::{LoopData, ProjectData};
use patiocnc_core::shapes;
use std::time::{Duration, Instant};

fn project_with(n: usize) -> Document {
    let mut file = shapes::blank_project();
    let cols = 1000usize;
    file.data.loops = (0..n)
        .map(|i| {
            let (x, y) = ((i % cols) as f64 * 12.0, (i / cols) as f64 * 12.0);
            shapes::new_rect([x, y], [x + 10.0, y + 10.0], 0.0, None)
        })
        .collect();
    Document::new(file, String::new())
}

fn loop_bytes(l: &LoopData) -> usize {
    std::mem::size_of::<LoopData>()
        + l.pts.capacity() * std::mem::size_of::<i64>()
        + l.ops.capacity() * std::mem::size_of::<i64>()
        + l.name.capacity()
}

/// Lower-bound heap estimate of one whole-project snapshot (see the module comment for what it omits).
fn snapshot_bytes(d: &ProjectData) -> usize {
    std::mem::size_of::<ProjectData>() + d.loops.iter().map(loop_bytes).sum::<usize>()
}

fn retained_history_bytes(doc: &Document) -> usize {
    let h = doc.history();
    h.undo
        .iter()
        .chain(h.redo.iter())
        .map(|e| snapshot_bytes(&e.snap))
        .sum()
}

fn nudge(d: &mut ProjectData, k: usize, dx: i64) {
    let l = &mut d.loops[k];
    for x in l.pts.iter_mut().step_by(2) {
        *x += dx;
    }
}

#[test]
fn snapshot_history_is_capped_and_whole_project() {
    let n = 50;
    let mut doc = project_with(n);
    for i in 0..70 {
        doc.edit(Some("nudge"), |d| nudge(d, i % n, 1000));
    }
    let h = doc.history();
    assert_eq!(
        h.undo.len(),
        60,
        "characterization: the snapshot history keeps at most 60 undo steps"
    );
    assert!(
        h.undo.iter().all(|e| e.snap.loops.len() == n),
        "characterization: every undo step holds a whole-project snapshot"
    );
    // A continuous gesture is one step however many frames it has.
    for _ in 0..5 {
        doc.edit_continuous(Some("drag"), |d| nudge(d, 0, 10));
    }
    doc.end_continuous();
    assert_eq!(doc.history().undo.len(), 60);
    assert_eq!(
        doc.history().undo.last().and_then(|e| e.label.as_deref()),
        Some("drag")
    );
}

fn stats(mut v: Vec<Duration>) -> (f64, f64) {
    v.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let median = ms(v[v.len() / 2]);
    let p95 = ms(v[((v.len() as f64 * 0.95).ceil() as usize)
        .saturating_sub(1)
        .min(v.len() - 1)]);
    (median, p95)
}

#[test]
#[ignore = "measurement: run in release with --ignored --nocapture"]
fn history_baseline() {
    println!(
        "| shapes | edit median/p95 ms | undo median/p95 ms | redo median/p95 ms | continuous frame median/p95 ms | \
         saved-copy ms | one snapshot (est. MiB) | retained after 60 edits (est. MiB) |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    for &n in &[1_000usize, 10_000, 100_000] {
        let mut doc = project_with(n);
        let samples = if n >= 100_000 { 20 } else { 60 };
        let (mut edits, mut undos, mut redos, mut frames) = (vec![], vec![], vec![], vec![]);
        for i in 0..samples {
            let t = Instant::now();
            doc.edit(Some("nudge"), |d| nudge(d, i % n, 1000));
            edits.push(t.elapsed());
        }
        let retained = retained_history_bytes(&doc);
        for _ in 0..samples {
            let t = Instant::now();
            doc.undo(Scope::All);
            undos.push(t.elapsed());
        }
        for _ in 0..samples {
            let t = Instant::now();
            doc.redo(Scope::All);
            redos.push(t.elapsed());
        }
        for _ in 0..samples {
            let t = Instant::now();
            doc.edit_continuous(Some("drag"), |d| nudge(d, 0, 10));
            frames.push(t.elapsed());
        }
        doc.end_continuous();
        let t = Instant::now();
        doc.capture_saved_data();
        let saved = t.elapsed().as_secs_f64() * 1e3;
        let one = snapshot_bytes(doc.data()) as f64 / (1024.0 * 1024.0);
        let (em, ep) = stats(edits);
        let (um, up) = stats(undos);
        let (rm, rp) = stats(redos);
        let (fm, fp) = stats(frames);
        println!(
            "| {n} | {em:.3} / {ep:.3} | {um:.3} / {up:.3} | {rm:.3} / {rp:.3} | {fm:.3} / {fp:.3} | {saved:.3} | {one:.2} | {:.2} |",
            retained as f64 / (1024.0 * 1024.0)
        );
    }
}

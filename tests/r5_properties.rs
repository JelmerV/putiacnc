//! Independent R5.2 property, boundary, and operational robustness regression tests.
//!
//! Deterministic seeded PRNG (no external dependency), bounded execution, explicit tolerances,
//! and reproducible failure diagnostics naming the exact failing seed.
//!
//! Coverage:
//! - Geometry: transform/inverse round-trips, mirror & winding semantics, bounding-box containment,
//!   translation invariance, degenerate/empty/near-overflow integer coordinates, integer Boolean
//!   identities (`clip`), and hit-test equivalence oracle (`shapes::pick_where`, `parts::pick_feature`).
//! - Project & parser boundaries: save/load round-trips with shared ops/layers/arrays/Parts,
//!   malformed/extreme JSON & duplicate/dangling references, hostile SVG & DXF inputs.
//! - Operational robustness: deterministic repeated execution, pre-cancelled and mid-flight
//!   cancellation without partial output, empty inputs, and cache recovery after rejected inputs.

use putiacnc_core::cleanup;
use putiacnc_core::clip::{self, BoolKind};
use putiacnc_core::dxf;
use putiacnc_core::expand;
use putiacnc_core::ids;
use putiacnc_core::model::{
    Clamp, GridArray, Layer, LoopData, Machine, Operation, PartDef, PartInstance, ProjectData,
    Units,
};
use putiacnc_core::opkind::OpKind;
use putiacnc_core::parts;
use putiacnc_core::sample::{fill_kind, Kind as SampleKind};
use putiacnc_core::shapes::{self, S};
use putiacnc_core::svg;
use putiacnc_core::toolpath::{self, Cache, Cancel, GenError};
use putiacnc_core::{generate, load_project, replay, save_project, verify};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Deterministic SplitMix64-seeded xorshift PRNG for reproducible property cases.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        let mut r = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..4 {
            r.next();
        }
        r
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn f(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }

    fn i(&mut self, a: usize, b: usize) -> usize {
        a + (self.next() % (b - a + 1) as u64) as usize
    }

    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }
}

fn signed_area_mm2(l: &LoopData) -> f64 {
    let pts: Vec<[f64; 2]> = shapes::iter_points(l).collect();
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut a = 0.0;
    for i in 0..n {
        let p = pts[i];
        let q = pts[(i + 1) % n];
        a += p[0] * q[1] - q[0] * p[1];
    }
    0.5 * a
}

fn random_star_poly(r: &mut Rng, cx: f64, cy: f64, rx: f64, ry: f64) -> LoopData {
    let n = r.i(4, 14);
    let pts: Vec<[f64; 2]> = (0..n)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            let rad = r.f(0.4, 1.0);
            [cx + rad * rx * a.cos(), cy + rad * ry * a.sin()]
        })
        .collect();
    shapes::new_poly(&pts, true, 0).expect("valid random polygon")
}

// -----------------------------------------------------------------------------
// 1. Geometry properties
// -----------------------------------------------------------------------------

#[test]
fn geometry_transform_inverse_and_translation_invariance() {
    for seed in 0..120u64 {
        let mut r = Rng::new(seed + 10_000);
        let orig = match seed % 4 {
            0 => shapes::new_rect(
                [r.f(-50.0, 50.0), r.f(-50.0, 50.0)],
                [r.f(60.0, 120.0), r.f(60.0, 120.0)],
                r.f(0.0, 4.0),
                0,
            ),
            1 => shapes::new_circle([r.f(-40.0, 80.0), r.f(-40.0, 80.0)], r.f(3.0, 30.0), 0),
            2 => {
                let (cx, cy, rx, ry) = (
                    r.f(-30.0, 50.0),
                    r.f(-30.0, 50.0),
                    r.f(5.0, 30.0),
                    r.f(5.0, 30.0),
                );
                random_star_poly(&mut r, cx, cy, rx, ry)
            }
            _ => shapes::new_poly(
                &[
                    [r.f(0.0, 40.0), r.f(0.0, 40.0)],
                    [r.f(45.0, 90.0), r.f(0.0, 40.0)],
                    [r.f(45.0, 90.0), r.f(45.0, 90.0)],
                ],
                false,
                0,
            )
            .expect("open poly"),
        };

        // Bounding-box containment for every vertex.
        let bb = shapes::bbox(&orig).expect("non-empty bbox");
        for pt in shapes::iter_points(&orig) {
            assert!(
                pt[0] >= bb[0] - 1e-12
                    && pt[0] <= bb[2] + 1e-12
                    && pt[1] >= bb[1] - 1e-12
                    && pt[1] <= bb[3] + 1e-12,
                "seed {seed}: point {pt:?} outside bbox {bb:?}"
            );
        }

        // Exact translate(+d) then translate(-d) round-trip.
        let dx = (r.f(-200.0, 200.0) * 1000.0).round() / 1000.0;
        let dy = (r.f(-200.0, 200.0) * 1000.0).round() / 1000.0;
        let mut shifted = orig.clone();
        shapes::translate(&mut shifted, dx, dy);
        let bb_s = shapes::bbox(&shifted).expect("shifted bbox");
        for (got, want) in [
            (bb_s[0], bb[0] + dx),
            (bb_s[1], bb[1] + dy),
            (bb_s[2], bb[2] + dx),
            (bb_s[3], bb[3] + dy),
        ] {
            assert!(
                (got - want).abs() <= 0.002,
                "seed {seed}: bbox translation drift got={got} want={want}"
            );
        }

        // Distance & containment translation invariance.
        let probe = [r.f(-100.0, 150.0), r.f(-100.0, 150.0)];
        let d0 = shapes::dist_to_loop(&orig, probe);
        let d1 = shapes::dist_to_loop(&shifted, [probe[0] + dx, probe[1] + dy]);
        assert!(
            (d0 - d1).abs() <= 0.002,
            "seed {seed}: dist invariance d0={d0} d1={d1}"
        );
        if d0 > 0.05 {
            assert_eq!(
                shapes::point_in_loop(&orig, probe),
                shapes::point_in_loop(&shifted, [probe[0] + dx, probe[1] + dy]),
                "seed {seed}: containment invariance failed for probe {probe:?}"
            );
        }

        shapes::translate(&mut shifted, -dx, -dy);
        assert_eq!(
            shifted.pts, orig.pts,
            "seed {seed}: translate(+d) then translate(-d) must be integer-exact"
        );

        // Rotate(+deg) then rotate(-deg) round-trip within 2x integer quantization (0.002 mm).
        let (cx, cy, deg) = (r.f(-50.0, 100.0), r.f(-50.0, 100.0), r.f(-360.0, 360.0));
        let mut rot = orig.clone();
        shapes::rotate_about(&mut rot, cx, cy, deg);
        shapes::rotate_about(&mut rot, cx, cy, -deg);
        for (a, b) in shapes::iter_points(&orig).zip(shapes::iter_points(&rot)) {
            let err = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!(
                err <= 0.003,
                "seed {seed}: rotate round-trip error {err:.6} mm (deg={deg})"
            );
        }

        // Part placement to_world / to_local & shape_world / shape_local round-trip.
        let inst = PartInstance {
            id: 1,
            part: 1,
            x: r.f(-150.0, 150.0),
            y: r.f(-150.0, 150.0),
            rot_deg: r.f(0.0, 360.0),
            mirror: r.chance(0.5),
            ..PartInstance::default()
        };
        let w = parts::to_world(&inst, probe);
        let back = parts::to_local(&inst, w);
        assert!(
            (back[0] - probe[0]).hypot(back[1] - probe[1]) < 1e-9,
            "seed {seed}: to_world/to_local drift {probe:?} -> {back:?}"
        );

        let mut with_start = orig.clone();
        if with_start.closed() {
            with_start.start = Some(r.f(0.05, 0.95));
        }
        let placed = parts::shape_world(&inst, &with_start);
        let unplaced = parts::shape_local(&inst, &placed);
        assert_eq!(unplaced.pts.len(), with_start.pts.len());
        assert_eq!(unplaced.closed(), with_start.closed());
        for (a, b) in shapes::iter_points(&with_start).zip(shapes::iter_points(&unplaced)) {
            let err = (a[0] - b[0]).hypot(a[1] - b[1]);
            assert!(
                err <= 0.003,
                "seed {seed}: shape_world/shape_local vertex drift {err:.6} mm"
            );
        }
        if let (Some(f0), Some(f1)) = (with_start.start, unplaced.start) {
            if let (Some(p0), Some(p1)) = (
                shapes::point_at_fraction(&with_start, f0),
                shapes::point_at_fraction(&unplaced, f1),
            ) {
                assert!(
                    (p0[0] - p1[0]).hypot(p0[1] - p1[1]) <= 0.02,
                    "seed {seed}: start point drift after round-trip: {p0:?} vs {p1:?}"
                );
            }
        }
    }
}

#[test]
fn geometry_mirror_winding_and_part_placement_semantics() {
    for seed in 0..80u64 {
        let mut r = Rng::new(seed + 20_000);
        let orig = random_star_poly(&mut r, 30.0, 40.0, 18.0, 12.0);
        let area0 = signed_area_mm2(&orig);
        assert!(area0.abs() > 1.0, "seed {seed}: non-degenerate polygon");

        // Single mirror_x preserves signed area sign (vertex order is reversed so climb/conv stays valid).
        let mut mx = orig.clone();
        let axis = r.f(-20.0, 80.0);
        shapes::mirror_x(&mut mx, axis);
        let area_mx = signed_area_mm2(&mx);
        assert!(
            area_mx.signum() == area0.signum() && (area_mx.abs() - area0.abs()).abs() < 0.05,
            "seed {seed}: mirror_x area/winding mismatch: orig={area0} mirrored={area_mx}"
        );

        // Mirroring twice restores vertices within integer rounding (<= 0.002 mm).
        shapes::mirror_x(&mut mx, axis);
        for (a, b) in shapes::iter_points(&orig).zip(shapes::iter_points(&mx)) {
            assert!(
                (a[0] - b[0]).hypot(a[1] - b[1]) <= 0.002,
                "seed {seed}: double mirror_x drift: {a:?} vs {b:?}"
            );
        }

        // Single mirror_y also preserves winding sign and area magnitude.
        let mut my = orig.clone();
        shapes::mirror_y(&mut my, axis);
        let area_my = signed_area_mm2(&my);
        assert!(
            area_my.signum() == area0.signum() && (area_my.abs() - area0.abs()).abs() < 0.05,
            "seed {seed}: mirror_y area/winding mismatch: orig={area0} mirrored={area_my}"
        );

        // Part mirror_placement twice is an exact identity on placement parameters.
        let mut inst = PartInstance {
            id: 1,
            part: 1,
            x: r.f(-100.0, 100.0),
            y: r.f(-100.0, 100.0),
            rot_deg: parts::canonical_rot(r.f(0.0, 360.0)),
            mirror: r.chance(0.5),
            ..PartInstance::default()
        };
        let inst0 = inst.clone();
        let lr = r.chance(0.5);
        parts::mirror_placement(&mut inst, lr, axis);
        parts::mirror_placement(&mut inst, lr, axis);
        assert_eq!(inst.mirror, inst0.mirror, "seed {seed}");
        assert!(
            (inst.x - inst0.x).abs() < 1e-9 && (inst.y - inst0.y).abs() < 1e-9,
            "seed {seed}"
        );
        let drot = (inst.rot_deg - inst0.rot_deg).rem_euclid(360.0);
        assert!(
            drot < 1e-6 || (360.0 - drot) < 1e-6,
            "seed {seed}: rot {drot}"
        );
    }
}

#[test]
fn geometry_integer_boolean_identities_and_determinism() {
    let region_area = |ps: &[clip::Path]| -> f64 {
        ps.iter().map(|p| clip::area(p)).sum::<f64>().abs() / (S * S)
    };
    for seed in 0..60u64 {
        let mut r = Rng::new(seed + 30_000);
        let a = shapes::new_rect(
            [r.f(0.0, 40.0), r.f(0.0, 40.0)],
            [r.f(50.0, 90.0), r.f(50.0, 90.0)],
            0.0,
            0,
        )
        .path();
        let b = shapes::new_rect(
            [r.f(20.0, 60.0), r.f(20.0, 60.0)],
            [r.f(70.0, 110.0), r.f(70.0, 110.0)],
            0.0,
            0,
        )
        .path();
        let pa = vec![a];
        let pb = vec![b];

        let u_ab = clip::boolean(BoolKind::Union, &pa, &pb);
        let u_ba = clip::boolean(BoolKind::Union, &pb, &pa);
        let i_ab = clip::boolean(BoolKind::Intersect, &pa, &pb);
        let i_ba = clip::boolean(BoolKind::Intersect, &pb, &pa);
        let d_ab = clip::boolean(BoolKind::Difference, &pa, &pb);

        // Determinism: identical call produces identical integer point vectors.
        assert_eq!(
            u_ab,
            clip::boolean(BoolKind::Union, &pa, &pb),
            "seed {seed}"
        );

        let aa = region_area(&pa);
        let ab = region_area(&pb);
        let au = region_area(&u_ab);
        let ai = region_area(&i_ab);
        let ad = region_area(&d_ab);

        // Commutativity and inclusion-exclusion within 0.05 mm².
        assert!(
            (au - region_area(&u_ba)).abs() < 1e-3,
            "seed {seed}: union commutativity"
        );
        assert!(
            (ai - region_area(&i_ba)).abs() < 1e-3,
            "seed {seed}: intersection commutativity"
        );
        assert!(
            ((au + ai) - (aa + ab)).abs() < 0.05,
            "seed {seed}: inclusion-exclusion failed: U={au} I={ai} A={aa} B={ab}"
        );
        assert!(
            ((ad + ai) - aa).abs() < 0.05,
            "seed {seed}: difference identity failed: D={ad} I={ai} A={aa}"
        );
    }
}

#[test]
fn geometry_degenerate_empty_and_overflow_coordinates_never_panic() {
    let cases: Vec<LoopData> = vec![
        LoopData::default(),
        LoopData {
            c: 1,
            pts: vec![1000],
            ..Default::default()
        }, // odd-length slice
        LoopData {
            c: 1,
            pts: vec![1000, 2000],
            ..Default::default()
        }, // 1 point
        LoopData {
            c: 1,
            pts: vec![0, 0, 0, 0, 0, 0],
            ..Default::default()
        }, // zero-area closed
        LoopData {
            c: 0,
            pts: vec![5000, 5000, 5000, 5000],
            ..Default::default()
        }, // zero-length open
        LoopData {
            c: 1,
            pts: vec![i64::MAX / 4, 0, i64::MAX / 4, i64::MAX / 4, 0, i64::MAX / 4],
            ..Default::default()
        },
        LoopData {
            c: 1,
            pts: vec![i64::MIN / 4, i64::MIN / 4, 0, i64::MIN / 4, 0, 0],
            ..Default::default()
        },
    ];
    for (idx, l) in cases.iter().enumerate() {
        let _ = shapes::bbox(l);
        let _ = shapes::iter_points(l).count();
        let _ = shapes::corner_count(l);
        let _ = shapes::dist_to_loop(l, [0.0, 0.0]);
        let _ = shapes::dist_to_loop(l, [f64::NAN, 0.0]);
        let _ = shapes::dist_to_loop(l, [1e200, -1e200]);
        let _ = shapes::point_in_loop(l, [0.0, 0.0]);
        let _ = shapes::point_in_loop(l, [f64::INFINITY, f64::NEG_INFINITY]);
        let _ = shapes::touches_box(l, [-10.0, -10.0, 10.0, 10.0]);
        let _ = shapes::inside_box(l, [-10.0, -10.0, 10.0, 10.0]);
        let _ = shapes::nearest_on_loop(l, [0.0, 0.0]);
        let _ = shapes::point_at_fraction(l, 0.5);
        let _ = shapes::point_at_fraction(l, f64::NAN);
        let _ = shapes::fraction_at(l, [0.0, 0.0]);
        let p = l.path();
        let _ = clip::simplify_even_odd(std::slice::from_ref(&p));
        let _ = clip::offset(std::slice::from_ref(&p), 1000.0, 10.0);
        assert!(idx < 100);
    }
    let _ = shapes::pick(&cases, [0.0, 0.0], 1.0);
    let _ = shapes::pick(&cases, [f64::NAN, 0.0], 1.0);
    let _ = cleanup::clean(
        &cases,
        None,
        cleanup::Options {
            join: true,
            duplicates: true,
            tiny: true,
            tol: 0.05,
        },
    );
}

/// Independent brute-force reference oracle for `shapes::pick_where` and `parts::pick_feature`.
fn naive_pick(loops: &[LoopData], p: [f64; 2], tol: f64) -> Option<usize> {
    if !p[0].is_finite() || !p[1].is_finite() {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for (i, l) in loops.iter().enumerate() {
        let d = shapes::dist_to_loop(l, p);
        if d <= tol && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    if let Some((i, _)) = best {
        return Some(i);
    }
    let mut inner: Option<(usize, f64)> = None;
    for (i, l) in loops.iter().enumerate() {
        if shapes::point_in_loop(l, p) {
            if let Some(b) = shapes::bbox(l) {
                let area = (b[2] - b[0]) * (b[3] - b[1]);
                if inner.is_none_or(|(_, a)| area < a) {
                    inner = Some((i, area));
                }
            }
        }
    }
    inner.map(|(i, _)| i)
}

#[test]
fn hittest_pruning_matches_naive_oracle_on_dense_and_arrayed_parts() {
    let mut r = Rng::new(42_4242);
    let mut loops = Vec::with_capacity(200);
    for i in 0..200usize {
        let x = r.f(0.0, 180.0);
        let y = r.f(0.0, 180.0);
        let w = r.f(2.0, 35.0);
        let h = r.f(2.0, 35.0);
        let mut lp = match i % 3 {
            0 => shapes::new_rect([x, y], [x + w, y + h], 0.0, 0),
            1 => shapes::new_circle([x + w / 2.0, y + h / 2.0], w.min(h) / 2.0, 0),
            _ => shapes::new_poly(&[[x, y], [x + w, y + h]], false, 0).expect("line"),
        };
        lp.id = (i + 1) as u64;
        loops.push(lp);
    }
    for k in 0..100usize {
        let p = [r.f(-5.0, 210.0), r.f(-5.0, 210.0)];
        let tol = if k % 5 == 0 { 3.5 } else { 0.8 };
        assert_eq!(
            shapes::pick(&loops, p, tol),
            naive_pick(&loops, p, tol),
            "probe {k} at {p:?} tol={tol}"
        );
    }

    // Parts + live-arrayed instances + hidden instances/shapes oracle.
    let mut d = shapes::blank_project().data;
    d.loops.clear();
    let mut outer = shapes::new_rect([-15.0, -10.0], [15.0, 10.0], 2.0, 0);
    outer.id = 101;
    let mut hole = shapes::new_circle([0.0, 0.0], 4.0, 0);
    hole.id = 102;
    let mut hidden = shapes::new_rect([-5.0, -5.0], [5.0, 5.0], 0.0, 0);
    hidden.id = 103;
    hidden.hide = true;
    d.parts.push(PartDef {
        id: 100,
        name: "Bracket".into(),
        loops: vec![outer, hole, hidden],
        groups: vec![],
        tabs: vec![],
    });
    d.arrays.push(GridArray {
        id: 1,
        cols: 3,
        rows: 2,
        sx: 12.0,
        sy: 12.0,
        mir_col_x: true,
        ..GridArray::default()
    });
    for idx in 0..24usize {
        d.instances.push(PartInstance {
            id: 200 + idx as u64,
            part: 100,
            x: 30.0 + (idx % 6) as f64 * 40.0,
            y: 30.0 + (idx / 6) as f64 * 35.0,
            rot_deg: (idx % 8) as f64 * 45.0,
            mirror: idx % 2 == 1,
            hide: idx % 7 == 0,
            lock: false,
            skip: idx % 5 == 0,
            arr: if idx == 0 { Some(1) } else { None },
            name: String::new(),
        });
    }
    let shown = expand::for_display(&d);
    let keep: Vec<usize> = shown
        .refs
        .iter()
        .enumerate()
        .filter(|(_, rf)| rf.instance.is_some())
        .map(|(k, _)| k)
        .collect();
    let expanded_loops: Vec<LoopData> = keep.iter().map(|&k| shown.shapes[k].clone()).collect();

    for k in 0..80usize {
        let p = [r.f(0.0, 260.0), r.f(0.0, 180.0)];
        let tol = 1.2;
        let expected = naive_pick(&expanded_loops, p, tol).and_then(|hit| {
            let rf = &shown.refs[keep[hit]];
            Some((rf.shape, rf.instance?))
        });
        assert_eq!(
            parts::pick_feature(&d, p, tol),
            expected,
            "part probe {k} at {p:?}"
        );
    }
}

// -----------------------------------------------------------------------------
// 2. Project, parser, and hostile boundary tests
// -----------------------------------------------------------------------------

#[test]
fn project_save_load_roundtrip_preserves_complex_data_and_gcode() {
    let mut pf = shapes::blank_project();
    pf.name = "R5 roundtrip".into();
    let d = &mut pf.data;
    d.stock.w = 240.0;
    d.stock.h = 160.0;
    d.stock.t = 12.0;
    d.job.safe = 5.0;
    d.machine = Some(Machine {
        id: "m1".into(),
        name: "Test".into(),
        post: Some("builtin:grbl".into()),
        x: 300.0,
        y: 200.0,
        z: 60.0,
        safe: Some(5.0),
        ..Machine::default()
    });
    d.layers.push(Layer {
        id: 2,
        name: "Pockets".into(),
        color: "#2266cc".into(),
        hidden: false,
        locked: false,
    });
    d.clamps.push(Clamp {
        x: 200.0,
        y: 120.0,
        w: 20.0,
        h: 15.0,
        height: 18.0,
    });
    d.loops.clear();
    let tool = d.tools[0].id.clone();
    let mut p1 = shapes::default_op_params(&tool);
    p1.kind = OpKind::Outside;
    p1.depth = 4.0;
    let mut p2 = shapes::default_op_params(&tool);
    p2.kind = OpKind::Pocket;
    p2.depth = 3.0;
    p2.layers = vec![2];
    d.ops.push(Operation {
        name: "Cut".into(),
        id: 1,
        p: p1,
    });
    d.ops.push(Operation {
        name: "Clear".into(),
        id: 2,
        p: p2,
    });

    // Shared shape in both op 1 and op 2, plus a live array shape on layer 2, plus a Part instance.
    let mut shared = shapes::new_rect([15.0, 15.0], [55.0, 55.0], 3.0, 1);
    shared.id = 10;
    shared.add_operation(2);
    d.loops.push(shared);

    let mut arrayed = shapes::new_circle([80.0, 35.0], 8.0, 0);
    arrayed.id = 11;
    arrayed.lay = Some(2);
    arrayed.arr = Some(1);
    d.loops.push(arrayed);
    d.arrays.push(GridArray {
        id: 1,
        cols: 2,
        rows: 2,
        sx: 6.0,
        sy: 6.0,
        ..GridArray::default()
    });

    let mut part_rect = shapes::new_rect([-10.0, -10.0], [10.0, 10.0], 0.0, 1);
    part_rect.id = 101;
    d.parts.push(PartDef {
        id: 100,
        name: "Tile".into(),
        loops: vec![part_rect],
        groups: vec![],
        tabs: vec![],
    });
    d.instances.push(PartInstance {
        id: 200,
        part: 100,
        x: 160.0,
        y: 50.0,
        rot_deg: 45.0,
        mirror: true,
        ..PartInstance::default()
    });

    let out1 = generate(&pf.data, Units::Metric).expect("initial generate");
    let saved = save_project(&pf).expect("save project");
    let loaded = load_project(&saved).expect("load project");

    assert_eq!(loaded.name, pf.name);
    assert_eq!(loaded.data.loops.len(), pf.data.loops.len());
    assert_eq!(loaded.data.ops.len(), pf.data.ops.len());
    assert_eq!(loaded.data.layers.len(), pf.data.layers.len());
    assert_eq!(loaded.data.arrays.len(), pf.data.arrays.len());
    assert_eq!(loaded.data.parts.len(), pf.data.parts.len());
    assert_eq!(loaded.data.instances.len(), pf.data.instances.len());
    assert_eq!(loaded.data.clamps.len(), pf.data.clamps.len());
    assert_eq!(loaded.data.loops[0].ops, vec![1, 2], "shared ops preserved");

    let out2 = generate(&loaded.data, Units::Metric).expect("reloaded generate");
    assert_eq!(
        out1.lines, out2.lines,
        "save/load round-trip must preserve exact G-code"
    );
    let tr = verify::trace(&out2.lines);
    assert!(
        tr.hazards.is_empty(),
        "unexpected hazards: {:?}",
        tr.hazards
    );
}

#[test]
fn malformed_json_and_duplicate_or_dangling_references_fail_safely() {
    // Malformed payloads must return Err cleanly, never panic.
    for bad in [
        "",
        "{",
        "null",
        "[]",
        r#"{"data": "not-an-object"}"#,
        r#"{"data": {"stock": {"w": "wide"}}}"#,
        r#"{"data": {"loops": [{"pts": [1e999]}]}}"#,
    ] {
        assert!(
            load_project(bad).is_err(),
            "expected Err for malformed payload: {bad:?}"
        );
    }

    // Duplicate IDs + dangling operation/layer/part/array references must normalize without panicking.
    let mut d = shapes::blank_project().data;
    d.machine = Some(Machine {
        post: Some("builtin:grbl".into()),
        ..Machine::default()
    });
    let mut a = shapes::new_rect([10.0, 10.0], [30.0, 30.0], 0.0, 999);
    a.id = 7;
    a.lay = Some(999);
    a.arr = Some(888);
    let mut b = shapes::new_rect([40.0, 10.0], [60.0, 30.0], 0.0, 0);
    b.id = 7; // duplicate ID!
    d.loops = vec![a, b];
    d.instances.push(PartInstance {
        id: 7, // collides with shape id AND points to missing Part 555!
        part: 555,
        ..PartInstance::default()
    });
    ids::normalize(&mut d);
    let all = ids::all_ids(&d);
    let unique: BTreeSet<u64> = all.iter().copied().collect();
    assert_eq!(
        all.len(),
        unique.len(),
        "ids::normalize must eliminate all duplicate IDs"
    );

    let exp = expand::for_cutting(&d);
    assert!(exp.data.loops.iter().all(|l| l.id > 0));
    let _ = generate(&d, Units::Metric); // ok or clean Err, never panic
}

#[test]
fn hostile_svg_and_dxf_inputs_stay_bounded_and_never_panic() {
    let hostile_svgs: &[&[u8]] = &[
        b"",
        b"not xml at all",
        b"<svg><path d=\"M 0 0 L 1e309 1e309 Z\"/></svg>",
        b"<svg width=\"100mm\" height=\"100mm\"><path d=\"M NaN NaN C 1 2 3 4 5 6 Z\"/></svg>",
        b"<svg width=\"0\" height=\"0\"><rect width=\"-5\" height=\"-5\"/></svg>",
        b"<svg viewBox=\"0 0 100 100\"><g transform=\"matrix(1e200,0,0,1e200,0,0)\"><rect width=\"10\" height=\"10\"/></g></svg>",
    ];
    for (i, data) in hostile_svgs.iter().enumerate() {
        let t0 = Instant::now();
        if let Ok(imp) = svg::import(data) {
            assert!(
                imp.width_mm.is_finite() && imp.height_mm.is_finite(),
                "svg {i}"
            );
        }
        assert!(t0.elapsed() < Duration::from_secs(2), "svg {i} too slow");
    }

    // Cyclic DXF INSERT blocks, binary DXF rejection, huge bulges/splines, truncated records.
    let cyclic_dxf = concat!(
        "0\nSECTION\n2\nBLOCKS\n",
        "0\nBLOCK\n2\nA\n10\n0\n20\n0\n",
        "0\nINSERT\n2\nB\n10\n1\n20\n1\n",
        "0\nENDBLK\n",
        "0\nBLOCK\n2\nB\n10\n0\n20\n0\n",
        "0\nINSERT\n2\nA\n10\n1\n20\n1\n",
        "0\nLINE\n10\n0\n20\n0\n11\n10\n21\n0\n",
        "0\nENDBLK\n",
        "0\nENDSEC\n",
        "0\nSECTION\n2\nENTITIES\n",
        "0\nINSERT\n2\nA\n10\n0\n20\n0\n",
        "0\nLWPOLYLINE\n70\n1\n10\n0\n20\n0\n42\n1e300\n10\n10\n20\n0\n42\n-1e300\n",
        "0\nSPLINE\n71\n99\n10\n0\n20\n0\n10\n10\n20\n10\n40\n0\n40\n1\n",
        "0\nENDSEC\n0\nEOF\n",
    );
    let hostile_dxfs: &[&[u8]] = &[
        b"",
        b"AutoCAD Binary DXF\r\n\x1a\x00garbage",
        b"not-an-int\nvalue\n",
        b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n",
        cyclic_dxf.as_bytes(),
    ];
    for (i, data) in hostile_dxfs.iter().enumerate() {
        let t0 = Instant::now();
        if let Ok(imp) = dxf::import(data) {
            assert!(
                imp.width_mm.is_finite() && imp.height_mm.is_finite(),
                "dxf {i}"
            );
        }
        assert!(t0.elapsed() < Duration::from_secs(2), "dxf {i} too slow");
    }
}

// -----------------------------------------------------------------------------
// 3. Operational robustness: determinism, empty inputs, cancellation & recovery
// -----------------------------------------------------------------------------

fn sample_with_machine(kind: SampleKind) -> ProjectData {
    let mut pf = shapes::blank_project();
    pf.data.job.safe = 5.0;
    pf.data.machine = Some(Machine {
        id: "m".into(),
        name: "Test".into(),
        post: Some("builtin:grbl".into()),
        x: 300.0,
        y: 200.0,
        z: 60.0,
        safe: Some(5.0),
        ..Machine::default()
    });
    fill_kind(&mut pf.data, false, kind).expect("fill sample");
    pf.data
}

#[test]
fn operational_cancellation_never_publishes_partial_output() {
    let data = Arc::new(sample_with_machine(SampleKind::ShapedRelief));

    // Pre-cancelled token must fail immediately with Cancelled and never emit partial G-code.
    let pre = Cancel::new();
    pre.cancel();
    let cache = Cache::new();
    let t0 = Instant::now();
    let res = toolpath::generate_cached(&data, Units::Metric, &cache, &pre);
    assert!(
        matches!(res, Err(GenError::Cancelled)),
        "expected Cancelled, got {res:?}"
    );
    assert!(
        t0.elapsed() < Duration::from_millis(50),
        "pre-cancel took {:?}",
        t0.elapsed()
    );

    // Mid-flight cancellation on worker thread.
    let cancel = Cancel::new();
    let w_cancel = cancel.clone();
    let w_data = Arc::clone(&data);
    let handle = std::thread::spawn(move || {
        let c = Cache::new();
        toolpath::generate_cached(&w_data, Units::Metric, &c, &w_cancel)
    });
    std::thread::sleep(Duration::from_millis(5));
    let t_sig = Instant::now();
    cancel.cancel();
    match handle.join().expect("worker did not panic") {
        Err(GenError::Cancelled) => {
            assert!(
                t_sig.elapsed() < Duration::from_secs(2),
                "mid-flight cancellation took {:?}",
                t_sig.elapsed()
            );
        }
        Ok(out) => {
            // If it completed before the cancel signal arrived, it must be a complete, valid program.
            assert!(verify::trace(&out.lines).hazards.is_empty());
        }
        Err(other) => panic!("unexpected error during cancellation: {other:?}"),
    }
}

#[test]
fn operational_empty_inputs_and_recovery_after_rejected_input() {
    // 1. Empty project with an operation but no shapes produces controlled output (no panic, no NaN).
    let mut empty = shapes::blank_project().data;
    empty.loops.clear();
    empty.machine = Some(Machine {
        post: Some("builtin:grbl".into()),
        ..Machine::default()
    });
    let tool = empty.tools[0].id.clone();
    empty.ops.push(Operation {
        name: "Empty op".into(),
        id: 1,
        p: shapes::default_op_params(&tool),
    });
    if let Ok(out) = generate(&empty, Units::Metric) {
        assert!(out.time_min.is_finite() && out.cut_len_mm.is_finite());
        let rp = replay::replay(&out.lines, &empty);
        assert!(rp.moves.iter().all(|m| m.dt.is_finite()));
    }

    // 2. Shared cache recovers cleanly after a rejected invalid project and produces identical output.
    let valid = sample_with_machine(SampleKind::NamePlate);
    let mut bad = valid.clone();
    bad.tools[0].dia = 1e300; // absurd tool diameter -> must fail closed

    let cache = Cache::new();
    let never = Cancel::never();
    let baseline = toolpath::generate_cached(&valid, Units::Metric, &Cache::new(), &never)
        .expect("baseline valid generate");

    assert!(
        toolpath::generate_cached(&bad, Units::Metric, &cache, &never).is_err(),
        "invalid tool diameter must be rejected"
    );

    let after_cold = toolpath::generate_cached(&valid, Units::Metric, &cache, &never)
        .expect("cache recovers cleanly after rejected input");
    let after_warm = toolpath::generate_cached(&valid, Units::Metric, &cache, &never)
        .expect("warm cached generate after recovery");

    assert_eq!(
        after_cold.lines, baseline.lines,
        "post-rejection cold output matches baseline"
    );
    assert_eq!(
        after_warm.lines, baseline.lines,
        "post-rejection warm output matches baseline"
    );
}

#[test]
fn resource_budgets_cap_grid_arrays_and_number_expressions() {
    // 1. Live grid array cell count is strictly bounded by arrays::MAX_CELLS even for hostile dimensions.
    let huge = GridArray {
        id: 1,
        cols: u32::MAX,
        rows: u32::MAX,
        sx: 10.0,
        sy: 10.0,
        ..GridArray::default()
    };
    assert_eq!(huge.cell_count(), putiacnc_core::arrays::MAX_CELLS);
    let cells = putiacnc_core::arrays::cells(&huge, [0.0, 0.0, 10.0, 10.0]);
    assert_eq!(cells.len(), putiacnc_core::arrays::MAX_CELLS - 1);

    // 2. Number expression parser enforces length (>4096), depth (>=64), and finiteness budgets without panicking.
    let deep = format!("{}1{}", "(".repeat(80), ")".repeat(80));
    let long = "1+".repeat(2500) + "1";
    for bad in [
        deep.as_str(),
        long.as_str(),
        "1/0",
        "1e308*1e308",
        "0/0",
        "",
    ] {
        assert!(
            putiacnc_core::number::evaluate(bad).is_none(),
            "hostile expression must return None: len={}",
            bad.len()
        );
    }
    assert_eq!(putiacnc_core::number::evaluate("(80-2*6)/2"), Some(34.0));
}

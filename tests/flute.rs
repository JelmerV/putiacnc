//! Flute operations, read back from the G-code text: the depth follows the profile along the path, passes go down one pass depth at
//! a time, and a pattern lifts and swings the tool as it says. The text is read here on its own (no generator code).
use putiacnc_core::model::ProjectFile;
use putiacnc_core::{generate, load_project, verify, Units};

fn project() -> ProjectFile {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/flute_column.project.json");
    load_project(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn word(l: &str, c: char) -> Option<f64> { l.split_whitespace().find(|w| w.starts_with(c)).and_then(|w| w[1..].parse().ok()) }

/// The feed moves of the program as (x, y, z, line), with the comment lines that start each section kept as markers (`None`).
fn moves(lines: &[String]) -> Vec<Option<([f64; 3], String)>> {
    let mut at = [0.0, 0.0, 0.0];
    let mut out = vec![];
    for l in lines {
        if l.starts_with('(') { out.push(None); continue; }
        if !(l.starts_with("G0") || l.starts_with("G1")) { continue; }
        for (i, c) in ['X', 'Y', 'Z'].into_iter().enumerate() { if let Some(v) = word(l, c) { at[i] = v; } }
        if l.starts_with("G1") { out.push(Some((at, l.clone()))); }
    }
    out
}

/// The text between the comment that starts with `from` and the next comment that starts with `until` (or the end).
fn section<'a>(lines: &'a [String], from: &str, until: &str) -> &'a [String] {
    let a = lines.iter().position(|l| l.starts_with(from)).unwrap_or_else(|| panic!("no {from}"));
    let b = lines[a + 1..].iter().position(|l| l.starts_with(until)).map_or(lines.len(), |i| a + 1 + i);
    &lines[a..b]
}

fn zs(lines: &[String]) -> Vec<f64> { moves(lines).into_iter().flatten().map(|(p, _)| p[2]).collect() }

#[test]
fn the_program_passes_the_export_checks() {
    let out = generate(&project().data, Units::Metric).unwrap();
    assert!(verify::hazards(&out.lines).is_empty(), "{:?}", verify::hazards(&out.lines));
    assert!(out.notes.iter().any(|n| n.contains("groove is 6 mm wide")), "{:?}", out.notes);
}

#[test]
fn a_tapered_flute_comes_in_from_the_surface_and_goes_to_the_depth_in_capped_passes() {
    let l = generate(&project().data, Units::Metric).unwrap().lines;
    let op1 = section(&l, "(Operation 1", "(Operation 2");
    let low = zs(op1).into_iter().fold(f64::MAX, f64::min);
    assert!((low + 4.0).abs() < 1e-9, "the depth: {low}");
    // 4 mm with passes of at most 2.5 mm: two passes of 2 mm, the first never below -2
    let p1 = section(op1, "(Pass 1)", "(Pass 2)");
    assert!((zs(p1).into_iter().fold(f64::MAX, f64::min) + 2.0).abs() < 1e-9);
    // the round taper starts at the surface, at the start of the line, and is already well down 5 mm in
    let pts: Vec<[f64; 3]> = moves(p1).into_iter().flatten().map(|(p, _)| p).collect();
    assert!(pts[0][2].abs() < 1e-9 && (pts[0][0] - 20.0).abs() < 1e-9, "{:?}", pts[0]);
    let p2 = section(op1, "(Pass 2)", "(Pass 3)");
    let deep: Vec<[f64; 3]> = moves(p2).into_iter().flatten().map(|(p, _)| p).collect();
    let near = |x: f64| deep.iter().filter(|p| (p[0] - x).abs() < 0.13).map(|p| p[2]).fold(f64::MAX, f64::min);
    assert!(near(25.0) < -2.9 && near(25.0) > -3.6, "a round end, 5 mm into a 25 mm taper of 4 mm: {}", near(25.0));
    // alternate passes: the second pass starts where the first ended (no travel back), at the far end of the line, at the surface
    assert!((deep[0][0] - 180.0).abs() < 1e-9 && deep[0][2].abs() < 1e-9, "{:?}", deep[0]);
    assert!(!p2.iter().any(|x| x.starts_with("G0 X")), "no rapid along the line between the passes");
}

#[test]
fn a_move_down_keeps_to_the_plunge_feed_along_z() {
    let l = generate(&project().data, Units::Metric).unwrap().lines;
    let mut prev: Option<[f64; 3]> = None;
    for (p, line) in moves(&l).into_iter().flatten() {
        if let (Some(a), Some(f)) = (prev, word(&line, 'F')) {
            let dz = p[2] - a[2];
            let len = ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2) + dz * dz).sqrt();
            if dz < -1e-6 && len > 1e-6 { assert!(f * -dz / len <= 300.0 + 0.5, "Z falls faster than the plunge feed: {line}"); }
        }
        prev = Some(p);
    }
}

#[test]
fn a_stitch_crosses_the_line_lifted_and_cuts_at_its_far_points() {
    let l = generate(&project().data, Units::Metric).unwrap().lines;
    let op2 = section(&l, "(Operation 2", "(Operation 3");
    let pts: Vec<[f64; 3]> = moves(op2).into_iter().flatten().map(|(p, _)| p).collect();
    // along the bottom edge of the rectangle (y = 10), the tool weaves 3 mm to either side
    let bottom: Vec<&[f64; 3]> = pts.iter().filter(|p| p[0] > 45.0 && p[0] < 155.0 && p[1] < 20.0).collect();
    let (lo, hi) = bottom.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
    assert!((lo - 7.0).abs() < 1e-3 && (hi - 13.0).abs() < 1e-3, "y from {lo} to {hi}");
    for p in &bottom {
        let off = (p[1] - 10.0).abs();
        if off < 0.05 { assert!(p[2] > 0.0, "lifted out of the stock where it crosses the line: {p:?}"); }
        if off > 2.95 { assert!((p[2] + 1.5).abs() < 0.01, "full depth at the far points: {p:?}"); }
    }
}

#[test]
fn a_constant_flute_on_a_straight_line_is_one_move_per_pass() {
    let mut f = project();
    f.data.ops.truncate(1);
    f.data.loops.retain(|l| l.ops.contains(&1));
    f.data.loops.truncate(1);
    f.data.ops[0].p.flute = Some(putiacnc_core::flute::Flute { profile: putiacnc_core::flute::Profile::Constant, ..Default::default() });
    let l = generate(&f.data, Units::Metric).unwrap().lines;
    let cuts = l.iter().filter(|x| x.starts_with("G1 X") || x.starts_with("G1 Y")).count();
    assert_eq!(cuts, 2, "two passes, one move each:\n{}", l.join("\n"));
}

#[test]
fn a_rise_taller_than_the_groove_lifts_the_tool_out_of_the_stock() {
    let mut f = project();
    f.data.ops.truncate(1);
    f.data.ops[0].p.flute = Some(putiacnc_core::flute::Flute {
        profile: putiacnc_core::flute::Profile::Constant,
        rise: Some(putiacnc_core::flute::Wave { shape: putiacnc_core::flute::Shape::Square, amp: 10.0, len: 5.0, phase: 0.0 }),
        ..Default::default()
    });
    // a square rise of 10 mm on a 4 mm groove: lifted half the time, cutting the other half
    let out = generate(&f.data, Units::Metric).unwrap();
    assert!(zs(&out.lines).iter().any(|z| *z > 0.0) && zs(&out.lines).iter().any(|z| (*z + 4.0).abs() < 1e-9));
    f.data.ops[0].p.depth = 0.01;
    f.data.ops[0].p.flute = Some(putiacnc_core::flute::Flute { profile: putiacnc_core::flute::Profile::Ramp { start: 0.0, curve: putiacnc_core::flute::Curve::Linear }, ..Default::default() });
    let out = generate(&f.data, Units::Metric).unwrap();
    assert!(zs(&out.lines).iter().all(|z| *z >= -0.01 - 1e-9));
}

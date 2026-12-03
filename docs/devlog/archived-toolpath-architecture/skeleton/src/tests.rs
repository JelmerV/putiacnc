use crate::context::*;
use crate::diag::Diagnostics;
use crate::geom::{Contour, GeometrySet, Vertex};
use crate::lower::{lower, JobFrame, PlannedOp};
use crate::post::{MinimalGrbl, PostProcessor};
use crate::strategies::{self, vcarve_mat::{AxisPoint, MedialAxis}};
use crate::strategy::StrategyError;
use crate::toolpath::ToolRole;
use putiacnc_core::model::{Machine, Units};
use putiacnc_core::post::Post;

/// The medial axis of the 40 × 20 mm rectangle at the origin, written out: a centre line at r = 10 and four corner bisectors.
struct RectAxis;
impl MedialAxis for RectAxis {
    fn branches(&self, _: &[Contour], _: f64) -> Result<Vec<Vec<AxisPoint>>, String> {
        let a = |x: f64, y: f64, r: f64| AxisPoint { p: [x, y], r };
        Ok(vec![
            vec![a(10.0, 10.0, 10.0), a(30.0, 10.0, 10.0)],
            vec![a(0.0, 0.0, 0.0), a(10.0, 10.0, 10.0)],
            vec![a(0.0, 20.0, 0.0), a(10.0, 10.0, 10.0)],
            vec![a(40.0, 0.0, 0.0), a(30.0, 10.0, 10.0)],
            vec![a(40.0, 20.0, 0.0), a(30.0, 10.0, 10.0)],
        ])
    }
}

fn tool(id: &str, shape: ToolShape, dia: f64, angle: f64) -> ToolSpec {
    ToolSpec { id: id.into(), shape, dia, angle, tip_radius: 0.0, flute: 0.0, stepover: 40.0, pass_depth: 3.0, feed: 1200.0, plunge: 300.0, rpm: 18000.0 }
}

fn ctx(primary: ToolSpec, depth: f64) -> MachiningContext {
    MachiningContext {
        op_index: 0, stock: StockBox { w: 100.0, h: 100.0, t: 20.0 }, heights: Heights { safe: 5.0, hop: 1.0 }, depth, pass_depth: primary.pass_depth,
        tools: ToolSet { primary: Some(primary), ..ToolSet::default() }, direction: CutDirection::Climb, tolerance: 0.01, cancel: CancelToken::default(),
    }
}

fn rect() -> GeometrySet {
    let c = Contour::polyline(&[[0.0, 0.0], [40.0, 0.0], [40.0, 20.0], [0.0, 20.0]], true);
    GeometrySet { closed: vec![crate::geom::ShapeRef { id: crate::geom::ShapeId(0), contour: c, start: None }], ..GeometrySet::default() }
}

fn frame() -> JobFrame { JobFrame { units: Units::Metric, wcs: "G54", zero: [0.0, 0.0], safe: 5.0 } }

/// The feasibility proof: a new strategy, picked by its kind from the operation's JSON, planned, lowered by the shared emitter,
/// written by an unchanged built-in post, and read back by the core's independent checker.
#[test]
fn vcarve_mat_goes_through_the_existing_post_and_checker() {
    let reg = strategies::builtin(RectAxis);
    let c = ctx(tool("v90", ToolShape::VBit, 25.4, 90.0), 12.0);
    // the operation as the project file stores it (OpParams' flat object): keys the strategy does not use are ignored
    let op = serde_json::json!({ "type": "vcarve_mat", "depth": 12.0, "tool": "v90", "dir": "climb" });
    let mut diag = Diagnostics::default();
    let tp = reg.get(op["type"].as_str().unwrap()).unwrap().plan_value(&c, &rect(), &op, &mut diag).unwrap();
    assert_eq!(tp.passes.len(), 5);
    assert!(diag.items.is_empty(), "{diag:?}");
    // five branches, three plunges: branches meeting at a junction are cut without lifting. The axis has six vertices of odd degree
    // (four corners, two junctions), so three continuous cuts is the fewest possible
    let plunges = tp.passes.iter().flat_map(|p| &p.steps).filter(|s| matches!(s, crate::toolpath::Step::Plunge { .. })).count();
    assert_eq!(plunges, 3);

    let prog = lower(&frame(), &[PlannedOp { kind: "vcarve_mat", ctx: &c, air_lift: 0.0, toolpath: tp }]).unwrap();
    let machine = Machine::default();
    let post = putiacnc_core::post::for_machine(&machine).unwrap();
    let props = Default::default();
    let r = post.render(&prog, &putiacnc_core::post::PostCtx { machine: &machine, props: &props, safe_z: 5.0 }).unwrap();
    let text = r.lines.join("\n");
    if std::env::var_os("SHOW").is_some() { println!("{text}"); }
    assert!(text.contains("Z-10"), "{text}");
    let deepest = r.lines.iter().filter_map(|l| l.split_whitespace().find_map(|w| w.strip_prefix('Z')?.parse::<f64>().ok())).fold(f64::MAX, f64::min);
    assert!((deepest + 10.0).abs() < 1e-9, "deepest Z {deepest}\n{text}");

    // the independent read-back (`verify` + `crosscheck`) agrees move for move with the program
    let rb = post.read_back(Units::Metric);
    let mut cc = putiacnc_core::crosscheck::Checker::new(&prog.events, &r.source, &rb, putiacnc_core::crosscheck::Tol::new(&rb, 1.0));
    putiacnc_core::verify::read(&r.lines, &rb, &mut |f| cc.fact(f));
    cc.finish().unwrap();

    // the same program through the minimal hand-written post
    let m = MinimalGrbl::default().render(&prog).unwrap();
    assert_eq!(m.lines.len(), m.source.len());
    assert!(m.lines.iter().any(|l| l.starts_with("G1") && l.contains("Z-10")), "{}", m.lines.join("\n"));
}

#[test]
fn air_cut_is_applied_once_for_every_strategy() {
    let reg = strategies::builtin(RectAxis);
    let c = ctx(tool("v90", ToolShape::VBit, 25.4, 90.0), 12.0);
    let tp = reg.get("vcarve_mat").unwrap().plan_value(&c, &rect(), &serde_json::json!({}), &mut Diagnostics::default()).unwrap();
    let prog = lower(&frame(), &[PlannedOp { kind: "vcarve_mat", ctx: &c, air_lift: 22.0, toolpath: tp }]).unwrap();
    let lowest = prog.events.iter().filter_map(|e| match e { putiacnc_core::program::Event::Feed { to, .. } => to.z(), _ => None }).fold(f64::MAX, f64::min);
    assert!((lowest - 12.0).abs() < 1e-9, "the deepest cut is 10 mm below the top, lifted 22 mm: {lowest}");
}

#[test]
fn a_wrong_tool_is_refused_by_the_registry_not_the_strategy() {
    let reg = strategies::builtin(RectAxis);
    let c = ctx(tool("e6", ToolShape::Flat, 6.0, 0.0), 5.0);
    let e = reg.get("vcarve_mat").unwrap().plan_value(&c, &rect(), &serde_json::json!({}), &mut Diagnostics::default()).unwrap_err();
    assert!(matches!(e, StrategyError::WrongTool { role: ToolRole::Primary, shape: ToolShape::Flat, .. }), "{e:?}");
    assert!(matches!(reg.get("trochoid3d"), Err(StrategyError::UnknownKind(_))));
}

#[test]
fn depth_beyond_the_cone_is_a_structured_warning() {
    let reg = strategies::builtin(RectAxis);
    let c = ctx(tool("v90", ToolShape::VBit, 12.0, 90.0), 12.0);
    let mut diag = Diagnostics::default();
    reg.get("vcarve_mat").unwrap().plan_value(&c, &rect(), &serde_json::json!({}), &mut diag).unwrap();
    let d = &diag.items[0];
    assert_eq!(d.code, "vcarve.depth_capped");
    assert!(matches!(d.args.as_slice(), [(k, crate::diag::Arg::Length(v))] if k == "depth" && (v - 6.0).abs() < 1e-9), "{:?}", d.args);
}

#[test]
fn the_registry_describes_strategies_as_data() {
    let reg = strategies::builtin(RectAxis);
    let ids: Vec<&str> = reg.descriptors().map(|d| d.id).collect();
    assert_eq!(ids, ["drill", "vcarve_mat"]);
    let v = reg.get("vcarve_mat").unwrap();
    assert_eq!(v.descriptor().params[0].key, "flat");
    assert_eq!(v.default_params(), serde_json::json!({}));
}

#[test]
fn drill_pecks_to_depth_at_points_and_centres() {
    let reg = strategies::builtin(RectAxis);
    let mut c = ctx(tool("d3", ToolShape::Flat, 3.0, 0.0), 6.0);
    c.pass_depth = 2.0;
    let mut g = rect();
    g.points.push([50.0, 50.0]);
    let tp = reg.get("drill").unwrap().plan_value(&c, &g, &serde_json::json!({ "drillDwell": 0.5 }), &mut Diagnostics::default()).unwrap();
    let plunges: Vec<f64> = tp.passes[0].steps.iter().filter_map(|s| match s { crate::toolpath::Step::Plunge { z } => Some(*z), _ => None }).collect();
    assert_eq!(plunges, [-2.0, -4.0, -6.0, -2.0, -4.0, -6.0]);
}

#[test]
fn cancelling_stops_a_plan() {
    let reg = strategies::builtin(RectAxis);
    let c = ctx(tool("v90", ToolShape::VBit, 25.4, 90.0), 12.0);
    c.cancel.cancel();
    let e = reg.get("vcarve_mat").unwrap().plan_value(&c, &rect(), &serde_json::json!({}), &mut Diagnostics::default()).unwrap_err();
    assert_eq!(e, StrategyError::Cancelled);
}

#[test]
fn geometry_comes_from_the_project_and_keeps_arcs() {
    let mut p = putiacnc_core::shapes::blank_project();
    let op = 7;
    p.data.loops = vec![
        putiacnc_core::shapes::new_rect([0.0, 0.0], [40.0, 20.0], 0.0, op),
        putiacnc_core::shapes::new_rect([0.0, 0.0], [40.0, 20.0], 0.0, op),
        putiacnc_core::shapes::new_point([5.0, 5.0], op),
        putiacnc_core::shapes::new_rect([0.0, 0.0], [10.0, 10.0], 0.0, 99),
    ];
    let g = GeometrySet::from_project(&p.data, op);
    assert_eq!((g.closed.len(), g.points.len()), (1, 1), "the duplicate outline once, the other operation's shape not at all");
    assert!((g.closed[0].contour.signed_area().abs() - 800.0).abs() < 1e-6);
    assert!(g.kernel_paths(0.01)[0].iter().all(|q| q[0] % 1000 == 0));
    // a circle of radius 10 as two half-circle arcs (bulge 1): exact area, and flattened within the tolerance
    let circle = Contour { verts: vec![Vertex { p: [10.0, 0.0], bulge: 1.0 }, Vertex { p: [-10.0, 0.0], bulge: 1.0 }], closed: true };
    assert!((circle.signed_area() - std::f64::consts::PI * 100.0).abs() < 1e-9);
    let flat = circle.flatten(0.01);
    assert!(flat.iter().all(|q| (q[0].hypot(q[1]) - 10.0).abs() < 1e-9) && flat.len() > 60);
}

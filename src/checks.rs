//! Checks on a finished toolpath: things that would hurt the machine, the tool or the work. Some read the
//! moves and the settings alone (too deep for the tool, outside the machine); the others replay the moves on
//! the height-field simulation and look at what the tool touches (a rapid through material, a shank rubbing
//! the walls, a clamp in the way).
use crate::clip::{self, Path};
use crate::i18n::{tr, tr_f, tr_n, tr_nf};
use crate::model::{ProjectData, Stock, Tool};
use crate::opkind::OpKind;
use crate::shapes::S;
use crate::sim::Sim;
use crate::toolpath::{inside_eo, Output, ShapeKind, ToolGeo};

/// How far (mm) the cutter may stray from the line before it counts as cutting past the design.
const TOL: f64 = 0.2;

/// Where a flat cutter's centre may not be, for one operation.
enum Guard {
    /// Outside profile: the centre must stay out of every part (own and other operations') grown by the cutter radius.
    Keep(Vec<Vec<Path>>),
    /// Inside profile or pocket: the centre must stay within the shape shrunk by the cutter radius.
    Stay(Vec<Path>),
}

/// Even-odd test against closed paths, looking only at the paths whose bounding box holds the point.
fn inside_zone(z: &[Path], x: f64, y: f64) -> bool {
    let (xi, yi) = ((x * S) as i64, (y * S) as i64);
    let near: Vec<Path> = z
        .iter()
        .filter(|p| {
            let (mut x0, mut x1, mut y0, mut y1) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
            for q in p.iter() {
                x0 = x0.min(q[0]);
                x1 = x1.max(q[0]);
                y0 = y0.min(q[1]);
                y1 = y1.max(q[1]);
            }
            xi >= x0 && xi <= x1 && yi >= y0 && yi <= y1
        })
        .cloned()
        .collect();
    inside_eo(&near, x, y)
}

impl Guard {
    fn violates(&self, x: f64, y: f64) -> bool {
        match self {
            Guard::Keep(zones) => zones.iter().any(|z| inside_zone(z, x, y)),
            Guard::Stay(safe) => !inside_zone(safe, x, y),
        }
    }
}

fn region_of(data: &ProjectData, op: usize) -> Vec<Path> {
    let Some(o) = data.ops.get(op) else {
        return vec![];
    };
    let closed: Vec<Path> = data
        .loops
        .iter()
        .filter(|l| {
            l.uses_operation(o.id)
                && l.closed()
                && l.pts.len() / 2 > 2
                && !crate::shapes::is_point(l)
        })
        .map(|l| l.path())
        .collect();
    clip::simplify_even_odd(&closed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    TooDeep,
    Spoilboard,
    OutOfArea,
    ZTravel,
    RapidCut,
    Shank,
    Clamp,
    Holder,
    TooSmall,
    Overcut,
    Setting,
    // properties of the drawing, found without a toolpath (`drawing`, shown in Design)
    OutsideStock,
    StockExceedsMachine,
    NoOperation,
    OpenContour,
    EmptyOperation,
    AllSkipped,
}

impl Kind {
    /// The findings that name clamps (`Finding::clamps`): the cutter or the holder runs into one.
    pub fn about_clamps(self) -> bool {
        matches!(self, Kind::Clamp | Kind::Holder)
    }
    /// The findings of [`drawing`]: about the drawing, not the toolpath.
    pub fn about_drawing(self) -> bool {
        matches!(
            self,
            Kind::OutsideStock
                | Kind::StockExceedsMachine
                | Kind::NoOperation
                | Kind::OpenContour
                | Kind::EmptyOperation
                | Kind::AllSkipped
        )
    }
    pub fn title(self) -> &'static str {
        match self {
            Kind::TooDeep => tr("Deeper than the cutting length"),
            Kind::Spoilboard => tr("Cuts into the table"),
            Kind::OutOfArea => tr("Outside the machine"),
            Kind::ZTravel => tr("Not enough Z travel"),
            Kind::RapidCut => tr("Rapid move through material"),
            Kind::Shank => tr("Shank rubbing the walls"),
            Kind::Clamp => tr("Tool hits a clamp"),
            Kind::Holder => tr("Tool holder hits a clamp"),
            Kind::TooSmall => tr("Shape smaller than the tool"),
            Kind::Overcut => tr("Tool cuts past the design"),
            Kind::Setting => tr("Check the settings"),
            Kind::OutsideStock => tr("Shapes outside the stock"),
            Kind::StockExceedsMachine => tr("Stock larger than the machine"),
            Kind::NoOperation => tr("Shapes without an operation"),
            Kind::OpenContour => tr("Open shapes in an operation"),
            Kind::EmptyOperation => tr("Operations without shapes"),
            Kind::AllSkipped => tr("Parts that are not cut"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub kind: Kind,
    /// Index of the operation, when it belongs to one.
    pub op: Option<usize>,
    /// The first move that does it, and where the tool tip is then (mm, stock coordinates, z up from the top).
    pub mv: Option<usize>,
    pub at: [f64; 3],
    /// How many moves do it (1 for settings that are not about a move).
    pub count: usize,
    pub msg: String,
    /// For clamp findings: which clamps (indices into the project's list) the tool runs into.
    pub clamps: Vec<usize>,
}

pub fn tool_of(d: &ProjectData, op: usize, which: usize) -> Option<&Tool> {
    let o = d.ops.get(op)?;
    let id = match which {
        0 => o.p.tool.as_str(),
        1 => o.p.second_tool()?,
        _ => o.p.detail_tool()?,
    };
    d.tools.iter().find(|t| t.id == id)
}

fn op_name(d: &ProjectData, op: usize) -> String {
    let kind = d
        .ops
        .get(op)
        .map(|o| match o.p.kind {
            OpKind::Outside => tr("Profile outside"),
            OpKind::Inside => tr("Profile inside"),
            OpKind::Online => tr("Profile on the line"),
            OpKind::Pocket => tr("Pocket"),
            OpKind::VCarve => tr("V-carve"),
            OpKind::Drill => tr("Drill"),
            OpKind::Inlay => tr("Inlay pocket"),
            OpKind::Plug => tr("Inlay plug"),
            OpKind::Relief => tr("3D relief"),
            OpKind::Photo => tr("Photo V-carve"),
            OpKind::Draw => tr("Draw (pen)"),
            OpKind::Flute => tr("Flute"),
        })
        .unwrap_or(tr("Operation"));
    tr_f(
        "Operation {n} ({kind})",
        &[("n", &(op + 1)), ("kind", &kind)],
    )
}

/// The tool holder as far as it is known: its radius and how far the tool tip sticks out below it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holder {
    pub r: f64,
    pub stick: f64,
}

/// The holder of the tool in this slot of an operation (`which`: 0 its tool, 1 its second tool, 2 its detail tool), when both the machine's holder diameter and the
/// tool's stick-out are known.
pub fn holder_of(d: &ProjectData, op: usize, which: usize) -> Option<Holder> {
    let m = d.machine.as_ref().filter(|m| m.holder_on)?;
    let dia = m.holder.filter(|v| *v > 0.0)?;
    let stick = tool_of(d, op, which)?.stick;
    if stick > 0.0 {
        Some(Holder {
            r: dia / 2.0,
            stick,
        })
    } else {
        None
    }
}

/// What of the tool is in a clamp's way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Cutter,
    Holder,
}

/// Whether a tool whose tip is at `at` (x, y and z up from the stock's top) is in the way of the clamp: the cutter (radius `r`) when
/// the tip is lower than the clamp's top, otherwise the holder when its underside is.
pub fn clamp_contact(
    c: &crate::model::Clamp,
    at: [f64; 3],
    r: f64,
    h: Option<Holder>,
) -> Option<Part> {
    clamp_contact_seg(c, at, at, r, h)
}

/// The same for a straight move from `a` to `b`.
pub fn clamp_contact_seg(
    c: &crate::model::Clamp,
    a: [f64; 3],
    b: [f64; 3],
    r: f64,
    h: Option<Holder>,
) -> Option<Part> {
    let low = a[2].min(b[2]);
    if low <= c.height && seg_near_rect([a[0], a[1]], [b[0], b[1]], c, r) {
        return Some(Part::Cutter);
    }
    let h = h?;
    if low + h.stick <= c.height && seg_near_rect([a[0], a[1]], [b[0], b[1]], c, h.r) {
        return Some(Part::Holder);
    }
    None
}

/// Where along the move from `a` to `b` the tool first touches the clamp (the start of the move if it is already in contact there).
pub fn clamp_first_contact(
    c: &crate::model::Clamp,
    a: [f64; 3],
    b: [f64; 3],
    r: f64,
    h: Option<Holder>,
) -> [f64; 3] {
    let at = |t: f64| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    if clamp_contact_seg(c, a, a, r, h).is_some() {
        return a;
    }
    // a longer piece of the move touches whenever a shorter one does, so the first touch is found by halving
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..30 {
        let mid = 0.5 * (lo + hi);
        if clamp_contact_seg(c, a, at(mid), r, h).is_some() {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    at(hi)
}

/// Does the segment from a to b come within r of the rectangle?
fn seg_near_rect(a: [f64; 2], b: [f64; 2], c: &crate::model::Clamp, r: f64) -> bool {
    let (x0, y0, x1, y1) = (c.x - r, c.y - r, c.x + c.w + r, c.y + c.h + r);
    // clip the segment to the grown rectangle (Liang-Barsky); the corners are cut square, a little cautious
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    for (p, q) in [
        (-dx, a[0] - x0),
        (dx, x1 - a[0]),
        (-dy, a[1] - y0),
        (dy, y1 - a[1]),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return false;
                }
                t1 = t1.min(t);
            }
        }
    }
    t0 <= t1
}

pub fn run(data: &ProjectData, out: &Output) -> Vec<Finding> {
    let expanded = crate::expand::cutting(data);
    let data = expanded.as_ref();
    let mut found: Vec<Finding> = Vec::new();
    let t_stock = data.stock.t;

    // ---- from the settings and the moves alone ----
    // how deep each operation goes with its cutting moves
    let mut deepest: Vec<Option<(f64, usize)>> = vec![None; data.ops.len()];
    let mut lowest: Option<(f64, usize)> = None;
    for (i, m) in out.moves.iter().enumerate() {
        if !m.cut || data.ops.get(m.op).is_some_and(|o| o.p.kind == OpKind::Draw) {
            continue;
        }
        let z = m.from[2].min(m.to[2]);
        if let Some(d) = deepest.get_mut(m.op) {
            if d.is_none_or(|(v, _)| z < v) {
                *d = Some((z, i));
            }
        }
        if lowest.is_none_or(|(v, _)| z < v) {
            lowest = Some((z, i));
        }
    }
    for (op, d) in deepest.iter().enumerate() {
        let Some((z, i)) = *d else { continue };
        let Some(t) = tool_of(data, op, 0) else {
            continue;
        };
        if t.flute > 0.0 && -z > t.flute + 0.01 {
            let m = &out.moves[i];
            found.push(Finding { clamps: vec![], kind: Kind::TooDeep, op: Some(op), mv: Some(i), at: m.to, count: 1,
                msg: tr_f("{op} cuts {d} mm deep, but the {tool} has a cutting length of {flute} mm: the shank would rub the work.", &[("op", &op_name(data, op)), ("d", &format!("{:.1}", -z)), ("tool", &if t.name.is_empty() { tr("tool") } else { &t.name }), ("flute", &format!("{:.1}", t.flute))]) });
        }
    }
    if let Some((z, i)) = lowest {
        if -z > t_stock + 0.5 {
            let m = &out.moves[i];
            found.push(Finding { clamps: vec![], kind: Kind::Spoilboard, op: Some(m.op), mv: Some(i), at: m.to, count: 1,
                msg: tr_f("{op} goes {d} mm below the bottom of the stock: that cuts into the table or spoilboard (a through cut needs 0.1 to 0.3 mm).", &[("op", &op_name(data, m.op)), ("d", &format!("{:.1}", -z - t_stock))]) });
        }
    }
    if let Some(mc) = &data.machine {
        // the stock's lower-left corner is the machine's origin, as the drawn work area shows
        let bad: Vec<usize> = out
            .moves
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                [m.from, m.to].iter().any(|p| {
                    p[0] < -0.01 || p[1] < -0.01 || p[0] > mc.x + 0.01 || p[1] > mc.y + 0.01
                })
            })
            .map(|(i, _)| i)
            .collect();
        if let Some(&i) = bad.first() {
            let m = &out.moves[i];
            found.push(Finding {
                clamps: vec![],
                kind: Kind::OutOfArea,
                op: Some(m.op),
                mv: Some(i),
                at: m.to,
                count: bad.len(),
                msg: tr_f(
                    "{op} moves outside the machine's work area ({x} × {y} mm).",
                    &[
                        ("op", &op_name(data, m.op)),
                        ("x", &format!("{:.0}", mc.x)),
                        ("y", &format!("{:.0}", mc.y)),
                    ],
                ),
            });
        }
        if mc.z > 0.0 && t_stock + data.job.safe > mc.z + 1e-6 {
            found.push(Finding { clamps: vec![], kind: Kind::ZTravel, op: None, mv: None, at: [0.0, 0.0, 0.0], count: 1,
                msg: tr_f("The stock ({t} mm) plus the safe height ({safe} mm) is more than the machine's Z travel ({z} mm).", &[("t", &format!("{:.1}", t_stock)), ("safe", &format!("{:.1}", data.job.safe)), ("z", &format!("{:.1}", mc.z))]) });
        }
    }

    // ---- against the drawing ----
    let n_ops = data.ops.len();
    let kinds: Vec<&str> = (0..n_ops).map(|op| data.ops[op].p.kind.as_str()).collect();
    let regions: Vec<Vec<Path>> = (0..n_ops)
        .map(|op| {
            if matches!(kinds[op], "outside" | "inside" | "pocket") {
                region_of(data, op)
            } else {
                vec![]
            }
        })
        .collect();
    // shapes narrower than the cutter give no toolpath at all (a cone is skipped: it still cuts, shallower)
    for op in 0..n_ops {
        if !matches!(kinds[op], "inside" | "pocket") || regions[op].is_empty() {
            continue;
        }
        let Some(t) = tool_of(data, op, 0) else {
            continue;
        };
        let g = ToolGeo::new(t);
        if g.cone {
            continue;
        }
        let r = match g.shape {
            ShapeKind::Ball | ShapeKind::Arc => g.r_at(data.ops[op].p.depth),
            _ => g.r,
        };
        if r <= 0.0 {
            continue;
        }
        let id = data.ops[op].id;
        let loops: Vec<Path> = data
            .loops
            .iter()
            .filter(|l| {
                l.uses_operation(id)
                    && l.closed()
                    && l.pts.len() / 2 > 2
                    && !crate::shapes::is_point(l)
            })
            .map(|l| l.path())
            .collect();
        let small = loops
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                let others: Vec<Path> = loops
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| j != i)
                    .map(|(_, q)| q.clone())
                    .collect();
                let nested = inside_eo(&others, p[0][0] as f64 / S, p[0][1] as f64 / S);
                !nested
                    && clip::offset(&clip::simplify_even_odd(&[(*p).clone()]), -r * S, S * 0.01)
                        .is_empty()
            })
            .count();
        if small > 0 {
            found.push(Finding { clamps: vec![], kind: Kind::TooSmall, op: Some(op), mv: None, at: [0.0; 3], count: small,
                msg: crate::i18n::tr_nf(small as u64, "{op}: {n} shape is narrower than the {w} mm the {tool} cuts at this depth, so it is not cut at all. Use a smaller tool or remove it.", "{op}: {n} shapes are narrower than the {w} mm the {tool} cuts at this depth, so they are not cut at all. Use a smaller tool or remove them.", &[("op", &op_name(data, op)), ("w", &format!("{:.2}", r * 2.0)), ("tool", &if t.name.is_empty() { tr("tool") } else { &t.name })]) });
        }
    }
    // where a cutter's centre may not be, by operation and cutter radius at the surface (to 0.02 mm)
    let mut gcache: std::collections::HashMap<(usize, i64), Option<Guard>> =
        std::collections::HashMap::new();
    let mut guard_violated = |op: usize, rad: f64, x: f64, y: f64| -> bool {
        let g = gcache
            .entry((op, (rad * 50.0).round() as i64))
            .or_insert_with(|| {
                let reach = rad - TOL;
                if reach <= 0.0 {
                    return None;
                }
                match kinds[op] {
                    "outside" => Some(Guard::Keep(
                        (0..n_ops)
                            .filter(|&j| kinds[j] == "outside" && !regions[j].is_empty())
                            .map(|j| clip::offset(&regions[j], reach * S, S * 0.01))
                            .collect(),
                    )),
                    "inside" | "pocket" => {
                        let safe = clip::offset(&regions[op], -reach * S, S * 0.01);
                        if safe.is_empty() {
                            None
                        } else {
                            Some(Guard::Stay(safe))
                        }
                    }
                    _ => None,
                }
            });
        g.as_ref().is_some_and(|g| g.violates(x, y))
    };
    let mut over_done = vec![false; n_ops];

    // ---- by replaying the moves ----
    let mut sim = Sim::new(data, 250_000);
    let step = sim.cell.max(0.4);
    let mut seen: std::collections::HashMap<(Kind, usize), usize> =
        std::collections::HashMap::new();
    let mut note = |found: &mut Vec<Finding>,
                    kind: Kind,
                    i: usize,
                    at: [f64; 3],
                    msg: String,
                    clamp: Option<usize>| {
        let op = out.moves[i].op;
        let k = match seen.get(&(kind, op)) {
            Some(&k) => {
                found[k].count += 1;
                k
            }
            None => {
                seen.insert((kind, op), found.len());
                found.push(Finding {
                    clamps: vec![],
                    kind,
                    op: Some(op),
                    mv: Some(i),
                    at,
                    count: 1,
                    msg,
                });
                found.len() - 1
            }
        };
        if let Some(c) = clamp {
            if !found[k].clamps.contains(&c) {
                found[k].clamps.push(c);
            }
        }
    };
    for (i, m) in out.moves.iter().enumerate() {
        let slot = m.slot();
        let tool = tool_of(data, m.op, m.which());
        let r = sim.tool_radius(slot);
        let holder = holder_of(data, m.op, m.which());
        let len = ((m.to[0] - m.from[0]).powi(2)
            + (m.to[1] - m.from[1]).powi(2)
            + (m.to[2] - m.from[2]).powi(2))
        .sqrt();
        let n = ((len / step).ceil() as usize).max(1);
        let at = |k: usize| {
            let f = k as f64 / n as f64;
            [
                m.from[0] + (m.to[0] - m.from[0]) * f,
                m.from[1] + (m.to[1] - m.from[1]) * f,
                m.from[2] + (m.to[2] - m.from[2]) * f,
            ]
        };

        for (ci, c) in data.clamps.iter().enumerate() {
            match clamp_contact_seg(c, m.from, m.to, r, holder) {
                Some(Part::Cutter) => note(&mut found, Kind::Clamp, i, clamp_first_contact(c, m.from, m.to, r, holder), tr_f("{op} runs into a clamp at {x}, {y} mm.", &[("op", &op_name(data, m.op)), ("x", &format!("{:.0}", c.x)), ("y", &format!("{:.0}", c.y))]), Some(ci)),
                Some(Part::Holder) => note(&mut found, Kind::Holder, i, clamp_first_contact(c, m.from, m.to, r, holder), tr_f("{op}: the tool holder runs into a clamp at {x}, {y} mm ({stick} mm of the tool shows below it, the clamp stands {height} mm above the stock).", &[("op", &op_name(data, m.op)), ("x", &format!("{:.0}", c.x)), ("y", &format!("{:.0}", c.y)), ("stick", &format!("{:.0}", holder.map_or(0.0, |h| h.stick))), ("height", &format!("{:.0}", c.height))]), Some(ci)),
                None => {}
            }
        }
        if m.cut
            && m.which() == 0
            && !over_done.get(m.op).copied().unwrap_or(true)
            && m.from[2].min(m.to[2]) < -0.01
            && matches!(kinds[m.op], "outside" | "inside" | "pocket")
        {
            if let Some(g) = tool.map(ToolGeo::new) {
                for k in 0..=n {
                    let p = at(k);
                    if p[2] >= -0.01 {
                        continue;
                    }
                    // how far the cutting edge reaches at the stock surface with the tip at this depth
                    let rad = match g.shape {
                        ShapeKind::Flat | ShapeKind::Bull => g.r,
                        _ => g.r_at(-p[2]),
                    };
                    if !guard_violated(m.op, rad, p[0], p[1]) {
                        continue;
                    }
                    over_done[m.op] = true;
                    let why = if kinds[m.op] == "outside" {
                        tr("cuts into a part: shapes closer together than the tool's width, or overlapping")
                    } else {
                        tr("cuts outside its shape")
                    };
                    note(
                        &mut found,
                        Kind::Overcut,
                        i,
                        p,
                        tr_f(
                            "{op} {why} (by more than {tol} mm), first at {x}, {y} mm.",
                            &[
                                ("op", &op_name(data, m.op)),
                                ("why", &why),
                                ("tol", &TOL),
                                ("x", &format!("{:.1}", p[0])),
                                ("y", &format!("{:.1}", p[1])),
                            ],
                        ),
                        None,
                    );
                    break;
                }
            }
        }
        if !m.cut {
            if m.from[2].min(m.to[2]) < -0.02 && r > 0.0 {
                for k in 0..=n {
                    let p = at(k);
                    if p[2] >= -0.02 {
                        continue;
                    }
                    let ex = sim.inside_cutter(slot, p[0], p[1], p[2]);
                    if ex > 0.05 {
                        note(&mut found, Kind::RapidCut, i, p, tr_f("{op} has a rapid move through material ({ex} mm into the stock): the tool would crash. Check the safe height and the retracts.", &[("op", &op_name(data, m.op)), ("ex", &format!("{:.1}", ex))]), None);
                        break;
                    }
                }
            }
        } else if let Some(t) = tool {
            if t.flute > 0.0 && t.shank > t.dia + 0.01 && m.from[2].min(m.to[2]) + t.flute < 0.0 {
                for k in 0..=n {
                    let p = at(k);
                    let top = p[2] + t.flute;
                    if top >= 0.0 {
                        continue;
                    }
                    let ex = sim.above_in_ring(
                        p[0],
                        p[1],
                        r + sim.cell * 1.5 + 0.05,
                        t.shank / 2.0,
                        top,
                    );
                    if ex > 0.05 {
                        note(&mut found, Kind::Shank, i, p, tr_f("{op}: the {shank} mm shank of the {tool} would rub the walls ({ex} mm of material above its cutting length of {flute} mm).", &[("op", &op_name(data, m.op)), ("shank", &format!("{:.1}", t.shank)), ("tool", &if t.name.is_empty() { tr("tool") } else { &t.name }), ("ex", &format!("{:.1}", ex)), ("flute", &format!("{:.1}", t.flute))]), None);
                        break;
                    }
                }
            }
        }
        sim.advance(&out.moves, i + 1);
    }
    found
}

/// Aggregates clamp-hitting findings into `(clamp_index, operation_indices)` pairs.
pub fn clamp_hits(findings: &[(usize, Finding)]) -> Vec<(usize, Vec<usize>)> {
    let mut hits: Vec<(usize, Vec<usize>)> = vec![];
    for x in findings
        .iter()
        .filter(|(_, x)| x.kind.about_clamps())
        .map(|(_, x)| x)
    {
        for &c in &x.clamps {
            match hits.iter_mut().find(|h| h.0 == c) {
                Some(h) => h.1.extend(x.op),
                None => hits.push((c, x.op.into_iter().collect())),
            }
        }
    }
    hits
}

/// The shapes that reach beyond the stock (indices into `loops`): the generator's own test, which leaves out the shapes that only
/// surface operations use (they may run off the stock on purpose). Positions are in µm, as the loops store them.
pub fn shapes_outside_stock(d: &ProjectData) -> Vec<usize> {
    let s = S;
    let st = &d.stock;
    d.loops
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.ops.is_empty()
                || !l
                    .ops
                    .iter()
                    .all(|id| d.ops.iter().any(|o| o.id == *id && o.p.surf))
        })
        .filter(|(_, l)| {
            l.pts.chunks_exact(2).any(|p| {
                (p[0] as f64) < 0.0
                    || (p[1] as f64) < 0.0
                    || (p[0] as f64) > st.w * s
                    || (p[1] as f64) > st.h * s
            })
        })
        .map(|(i, _)| i)
        .collect()
}

/// The stock is larger than the machine's work area in any direction: the generator's own test.
pub fn stock_exceeds_machine(st: &Stock, m: &crate::model::Machine) -> bool {
    st.w > m.x + 1e-6 || st.h > m.y + 1e-6 || st.t > m.z + 1e-6
}

/// What is wrong with the drawing itself, found without a toolpath, for Design (cheap: run it per edit). The marks are at the
/// first point of the first shape concerned (mm, stock coordinates).
pub fn drawing(d: &ProjectData) -> Vec<Finding> {
    // a Part placed only by skipped instances is not cut at all: said once per Part, before the expansion drops it
    let all_skipped: Vec<&str> = d
        .parts
        .iter()
        .filter(|p| {
            let mut placed = d.instances.iter().filter(|i| i.part == p.id).peekable();
            placed.peek().is_some() && placed.all(|i| i.skip)
        })
        .map(|p| p.name.as_str())
        .collect();
    let skipped_finding = all_skipped.first().map(|name| Finding {
        kind: Kind::AllSkipped,
        op: None,
        mv: None,
        at: [0.0; 3],
        count: all_skipped.len(),
        clamps: vec![],
        msg: tr_nf(
            all_skipped.len() as u64,
            "Every instance of the part {part} is skipped, so it is not cut.",
            "Every instance of {n} parts (first {part}) is skipped, so they are not cut.",
            &[("part", name)],
        ),
    });
    // the shapes as they are cut: live-array copies and the shapes of placed Part instances count, skipped instances do not
    let cut = crate::expand::cutting(d);
    let d: &ProjectData = &cut;
    let mm = |l: &crate::model::LoopData| {
        l.pts
            .get(..2)
            .map_or([0.0; 3], |p| [p[0] as f64 / S, p[1] as f64 / S, 0.0])
    };
    let finding =
        |kind: Kind, op: Option<usize>, at: [f64; 3], count: usize, msg: String| Finding {
            kind,
            op,
            mv: None,
            at,
            count,
            msg,
            clamps: vec![],
        };
    let mut out = Vec::new();
    let outside = shapes_outside_stock(d);
    if let Some(&first) = outside.first() {
        out.push(finding(
            Kind::OutsideStock,
            None,
            mm(&d.loops[first]),
            outside.len(),
            tr_n(
                outside.len() as u64,
                "{n} shape reaches beyond the stock.",
                "{n} shapes reach beyond the stock.",
            ),
        ));
    }
    let machine = d.machine.clone().unwrap_or_default();
    if stock_exceeds_machine(&d.stock, &machine) {
        let f = |v: f64| crate::toolpath::num(crate::toolpath::to_fixed(v, 1));
        out.push(finding(
            Kind::StockExceedsMachine,
            None,
            [0.0; 3],
            1,
            tr_f(
                "The stock is larger than the machine work area ({x} × {y} × {z} mm).",
                &[
                    ("x", &f(machine.x)),
                    ("y", &f(machine.y)),
                    ("z", &f(machine.z)),
                ],
            ),
        ));
    }
    let unused: Vec<usize> = d
        .loops
        .iter()
        .enumerate()
        .filter(|(_, l)| !d.ops.iter().any(|o| l.uses_operation(o.id)))
        .map(|(i, _)| i)
        .collect();
    if let Some(&first) = unused.first() {
        out.push(finding(
            Kind::NoOperation,
            None,
            mm(&d.loops[first]),
            unused.len(),
            tr_n(
                unused.len() as u64,
                "{n} shape has no operation, so it is not cut.",
                "{n} shapes have no operation, so they are not cut.",
            ),
        ));
    }
    for (k, o) in d.ops.iter().enumerate() {
        let mine: Vec<&crate::model::LoopData> =
            d.loops.iter().filter(|l| l.uses_operation(o.id)).collect();
        if mine.is_empty() {
            out.push(finding(
                Kind::EmptyOperation,
                Some(k),
                [0.0; 3],
                1,
                tr_f("Operation {n} has no shapes.", &[("n", &(k + 1))]),
            ));
            continue;
        }
        // the generator skips open paths in every operation but Profile on-line and Drill
        let kind = o.p.kind;
        if kind == OpKind::Online || kind == OpKind::Drill {
            continue;
        }
        let open: Vec<&&crate::model::LoopData> = mine.iter().filter(|l| !l.closed()).collect();
        if let Some(first) = open.first() {
            out.push(finding(
                Kind::OpenContour,
                Some(k),
                mm(first),
                open.len(),
                tr_nf(
                    open.len() as u64,
                    "Operation {op}: {n} open shape is skipped (it needs closed shapes).",
                    "Operation {op}: {n} open shapes are skipped (it needs closed shapes).",
                    &[("op", &(k + 1))],
                ),
            ));
        }
    }
    out.extend(skipped_finding);
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{generate, shapes, Units};

    #[test]
    fn clamp_hits_groups_by_clamp_and_skips_non_clamp_findings() {
        let mk = |kind: Kind, op: Option<usize>, clamps: Vec<usize>| {
            (
                0usize,
                Finding {
                    kind,
                    op,
                    mv: Some(0),
                    at: [0.0; 3],
                    count: 1,
                    msg: String::new(),
                    clamps,
                },
            )
        };
        let findings = vec![
            mk(Kind::TooDeep, Some(0), vec![0]),
            mk(Kind::Clamp, Some(0), vec![1, 2]),
            mk(Kind::Holder, Some(1), vec![1]),
            mk(Kind::Clamp, None, vec![3]),
        ];
        assert_eq!(
            clamp_hits(&findings),
            vec![(1, vec![0, 1]), (2, vec![0]), (3, vec![])]
        );
    }

    fn proj(kind: &str, depth: f64) -> ProjectData {
        let mut f = shapes::blank_project();
        let d = &mut f.data;
        d.stock.w = 60.0;
        d.stock.h = 40.0;
        d.stock.t = 12.0;
        d.ops.push(crate::model::Operation {
            name: String::new(),
            id: crate::ids::OperationId::from_wire(1).unwrap(),
            p: shapes::default_op_params(&d.tools[0].id),
        });
        d.ops[0].p.kind = crate::opkind::OpKind::parse(kind).unwrap();
        d.ops[0].p.depth = depth;
        d.oid = 1;
        d.act = crate::ids::OperationId::from_wire(1);
        d.loops.push(shapes::new_rect(
            [15.0, 10.0],
            [45.0, 30.0],
            0.0,
            crate::ids::OperationId::from_wire(1),
        ));
        f.data
    }

    fn kinds(d: &ProjectData) -> Vec<Kind> {
        let o = generate(d, Units::Metric).unwrap();
        run(d, &o).iter().map(|f| f.kind).collect()
    }

    #[test]
    fn ordinary_jobs_raise_nothing() {
        for (k, depth) in [
            ("pocket", 3.0),
            ("outside", 12.2),
            ("inside", 5.0),
            ("online", 2.0),
        ] {
            let mut d = proj(k, depth);
            d.machine = None;
            assert_eq!(kinds(&d), vec![], "{k}");
        }
    }

    #[test]
    fn a_tool_that_is_too_short_for_the_depth_is_found() {
        let mut d = proj("pocket", 8.0);
        d.tools[0].flute = 5.0;
        assert!(kinds(&d).contains(&Kind::TooDeep));
        d.tools[0].flute = 12.0;
        assert!(!kinds(&d).contains(&Kind::TooDeep));
    }

    #[test]
    fn cutting_far_below_the_stock_is_found() {
        let d = proj("outside", 14.0);
        assert!(kinds(&d).contains(&Kind::Spoilboard));
    }

    #[test]
    fn the_first_touch_of_a_clamp_is_where_the_move_reaches_it() {
        let c = crate::model::Clamp {
            x: 10.0,
            y: 10.0,
            w: 10.0,
            h: 10.0,
            height: 20.0,
        };
        let p = clamp_first_contact(&c, [-50.0, 15.0, 5.0], [100.0, 15.0, 5.0], 3.0, None);
        assert!(
            (p[0] - 7.0).abs() < 1e-3 && (p[1] - 15.0).abs() < 1e-9,
            "{p:?}"
        );
        // already touching at the start of the move
        assert_eq!(
            clamp_first_contact(&c, [12.0, 15.0, 5.0], [100.0, 15.0, 5.0], 3.0, None),
            [12.0, 15.0, 5.0]
        );
    }

    #[test]
    fn work_outside_the_machine_area_is_found() {
        let mut d = proj("pocket", 3.0);
        let mut m = d
            .machine
            .clone()
            .unwrap_or_else(|| crate::machines::Machines::default().list[0].clone());
        m.x = 40.0;
        m.y = 100.0;
        d.machine = Some(m);
        assert!(kinds(&d).contains(&Kind::OutOfArea));
    }

    #[test]
    fn a_clamp_in_the_way_is_found_and_one_far_away_is_not() {
        let mut d = proj("pocket", 3.0);
        d.clamps.push(crate::model::Clamp {
            x: 40.0,
            y: 5.0,
            w: 10.0,
            h: 10.0,
            height: 20.0,
        });
        assert!(kinds(&d).contains(&Kind::Clamp));
        let hit = run(&d, &generate(&d, Units::Metric).unwrap());
        assert_eq!(
            hit.iter()
                .find(|f| f.kind == Kind::Clamp)
                .map(|f| f.clamps.clone()),
            Some(vec![0]),
            "the finding names the clamp"
        );
        d.clamps[0].x = 200.0;
        assert!(!kinds(&d).contains(&Kind::Clamp));
        // a clamp lower than the tool's path is passed over
        d.clamps[0].x = 40.0;
        d.clamps[0].height = -50.0;
        assert!(!kinds(&d).contains(&Kind::Clamp));
    }

    fn with_holder(d: &mut ProjectData, dia: f64, stick: f64) {
        let mut m = crate::machines::Machines::default().list[0].clone();
        m.holder = Some(dia);
        m.holder_on = true;
        d.machine = Some(m);
        d.tools[0].stick = stick;
    }

    #[test]
    fn the_holder_hits_a_tall_clamp_that_the_cutter_passes() {
        // the pocket is 15..45 mm wide; the clamp stands 7 mm beyond it, 20 mm high
        let mut d = proj("pocket", 3.0);
        d.clamps.push(crate::model::Clamp {
            x: 52.0,
            y: 15.0,
            w: 6.0,
            h: 10.0,
            height: 20.0,
        });
        assert!(
            !kinds(&d).contains(&Kind::Holder) && !kinds(&d).contains(&Kind::Clamp),
            "the cutter alone is nowhere near"
        );
        // a holder 40 mm across (20 mm out from the tool) with 10 mm of tool below it: its underside is at 15 mm when the tool travels at 5
        with_holder(&mut d, 40.0, 10.0);
        let o = generate(&d, Units::Metric).unwrap();
        let f = run(&d, &o);
        let h = f
            .iter()
            .find(|f| f.kind == Kind::Holder)
            .expect("the holder runs into the clamp");
        assert_eq!(h.clamps, vec![0]);
        assert!(
            !f.iter().any(|f| f.kind == Kind::Clamp),
            "the cutter still misses it"
        );
        assert!(h.msg.contains("holder"), "{}", h.msg);
        // a narrower holder does not reach it
        with_holder(&mut d, 10.0, 10.0);
        assert!(!kinds(&d).contains(&Kind::Holder));
        // a tool that sticks out far enough keeps the holder above the clamp
        with_holder(&mut d, 40.0, 40.0);
        assert!(!kinds(&d).contains(&Kind::Holder));
        // nothing known about the stick-out: not checked
        with_holder(&mut d, 40.0, 0.0);
        assert!(!kinds(&d).contains(&Kind::Holder));
        // the switch is off: nothing is checked, however big the holder, and the diameter is kept
        with_holder(&mut d, 40.0, 10.0);
        d.machine.as_mut().unwrap().holder_on = false;
        assert!(!kinds(&d).contains(&Kind::Holder));
        assert_eq!(d.machine.as_ref().unwrap().holder, Some(40.0));
        assert!(holder_of(&d, 0, 0).is_none());
    }

    #[test]
    fn a_wide_holder_hits_a_clamp_on_moves_where_the_cutter_does_not() {
        let mut d = proj("pocket", 3.0);
        d.clamps.push(crate::model::Clamp {
            x: 40.0,
            y: 5.0,
            w: 10.0,
            h: 10.0,
            height: 20.0,
        });
        with_holder(&mut d, 40.0, 10.0);
        let o = generate(&d, Units::Metric).unwrap();
        let f = run(&d, &o);
        // each move is reported once, for the first part that touches: the cutter where it does, the holder on the other moves
        let (c, h) = (
            f.iter().find(|f| f.kind == Kind::Clamp).unwrap(),
            f.iter().find(|f| f.kind == Kind::Holder).unwrap(),
        );
        assert!(c.mv != h.mv, "{:?} {:?}", c.mv, h.mv);
    }

    #[test]
    fn the_contact_of_one_position_follows_the_same_rule() {
        let c = crate::model::Clamp {
            x: 10.0,
            y: 10.0,
            w: 10.0,
            h: 10.0,
            height: 20.0,
        };
        let h = Some(Holder {
            r: 15.0,
            stick: 12.0,
        });
        // beside the clamp, tip low: the cutter (r 2) touches only when it is within 2 mm
        assert_eq!(
            clamp_contact(&c, [8.5, 15.0, 0.0], 2.0, h),
            Some(Part::Cutter)
        );
        assert_eq!(
            clamp_contact(&c, [7.0, 15.0, 0.0], 2.0, h),
            Some(Part::Holder),
            "the holder is 15 mm out, its underside at 12"
        );
        // the tip above the clamp's top by more than the stick-out: nothing
        assert_eq!(clamp_contact(&c, [7.0, 15.0, 9.0], 2.0, h), None);
        assert_eq!(
            clamp_contact(&c, [7.0, 15.0, 8.0], 2.0, h),
            Some(Part::Holder),
            "underside exactly at the clamp's top counts"
        );
        // without a holder only the cutter counts
        assert_eq!(clamp_contact(&c, [7.0, 15.0, 0.0], 2.0, None), None);
        // a move that passes the clamp is judged along its length
        assert_eq!(
            clamp_contact_seg(&c, [0.0, 15.0, 30.0], [30.0, 15.0, 30.0], 2.0, h),
            None
        );
        assert_eq!(
            clamp_contact_seg(&c, [0.0, 15.0, 5.0], [30.0, 15.0, 5.0], 2.0, h),
            Some(Part::Cutter)
        );
    }

    #[test]
    fn a_vcarve_over_a_clamp_is_found() {
        let mut d = proj("vcarve", 3.0);
        let v = d
            .tools
            .iter()
            .position(|t| {
                t.shape == "v"
                    || t.shape == "vbit"
                    || t.name.to_lowercase().contains("v-bit")
                    || t.name.contains("V")
            })
            .expect("a V-bit in the default tools");
        let id = d.tools[v].id.clone();
        d.ops[0].p.tool = id;
        d.clamps.push(crate::model::Clamp {
            x: 10.0,
            y: 5.0,
            w: 10.0,
            h: 10.0,
            height: 20.0,
        });
        // the V-carve proves every move between its cuts, the full retract included: with the clamp taller than
        // safe Z over its entry there is no legal move, so the clamp is reported as the operation's error
        let e = generate(&d, Units::Metric).map(|_| ()).unwrap_err();
        assert!(
            e.contains("clamp 1"),
            "a V-carve through a clamp is reported: {e}"
        );
        d.clamps.push(crate::model::Clamp {
            x: 80.0,
            y: 80.0,
            w: -1.0,
            h: 5.0,
            height: 5.0,
        });
        let e = generate(&d, Units::Metric).map(|_| ()).unwrap_err();
        assert!(e.contains("clamp 2") && e.contains("invalid"), "{e}");
    }

    #[test]
    fn a_rapid_through_the_stock_is_found() {
        let d = proj("pocket", 3.0);
        let mut o = generate(&d, Units::Metric).unwrap();
        // make a sideways rapid at 2 mm depth across the uncut stock
        let i = o.moves.iter().position(|m| m.cut).unwrap();
        let mut bad = o.moves[i].clone();
        bad.cut = false;
        bad.from = [2.0, 2.0, -2.0];
        bad.to = [8.0, 2.0, -2.0];
        o.moves.insert(0, bad);
        let f = run(&d, &o);
        assert!(f.iter().any(|f| f.kind == Kind::RapidCut), "{f:?}");
    }

    #[test]
    fn a_narrow_neck_rubbing_the_walls_is_found() {
        let mut d = proj("pocket", 8.0);
        // a 3 mm cutter with a 12 mm shank, 4 mm of cutting length, in a pocket 8 mm deep
        d.tools[0].dia = 3.0;
        d.tools[0].flute = 4.0;
        d.tools[0].shank = 12.0;
        assert!(kinds(&d).contains(&Kind::Shank));
        d.tools[0].shank = 0.0;
        assert!(!kinds(&d).contains(&Kind::Shank));
    }

    #[test]
    fn parts_too_close_for_a_second_operation_are_a_gouge() {
        let mut d = proj("outside", 3.0);
        d.machine = None;
        // a second part 1 mm from the first, cut by its own operation with the same 3 mm tool
        d.ops.push(crate::model::Operation {
            name: String::new(),
            id: crate::ids::OperationId::from_wire(2).unwrap(),
            p: d.ops[0].p.clone(),
        });
        d.oid = 2;
        d.loops.push(shapes::new_rect(
            [46.0, 10.0],
            [56.0, 30.0],
            0.0,
            crate::ids::OperationId::from_wire(2),
        ));
        assert!(kinds(&d).contains(&Kind::Overcut));
        // a clear gap is fine
        d.loops.pop();
        d.loops.push(shapes::new_rect(
            [55.0, 10.0],
            [58.0, 30.0],
            0.0,
            crate::ids::OperationId::from_wire(2),
        ));
        assert!(!kinds(&d).contains(&Kind::Overcut));
    }

    #[test]
    fn a_shape_narrower_than_the_tool_is_reported() {
        let mut d = proj("pocket", 2.0);
        d.machine = None;
        d.loops.push(shapes::new_rect(
            [5.0, 5.0],
            [7.0, 7.0],
            0.0,
            crate::ids::OperationId::from_wire(1),
        ));
        let o = generate(&d, Units::Metric).unwrap();
        let f = run(&d, &o);
        let small = f
            .iter()
            .find(|f| f.kind == Kind::TooSmall)
            .expect("reported");
        assert_eq!(small.count, 1);
        // islands inside a pocket are not "too small"
        d.loops.pop();
        d.loops.push(shapes::new_rect(
            [25.0, 15.0],
            [27.0, 17.0],
            0.0,
            crate::ids::OperationId::from_wire(1),
        ));
        assert!(!kinds(&d).contains(&Kind::TooSmall));
    }

    fn with_tool(d: &mut ProjectData, shape: &str, dia: f64) {
        d.tools[0].shape = shape.into();
        d.tools[0].dia = dia;
        if shape == "vbit" {
            d.tools[0].angle = 60.0;
        }
    }

    #[test]
    fn ball_and_v_bits_are_checked_against_the_drawing_too() {
        for (shape, dia) in [("ball", 3.0), ("vbit", 6.0)] {
            // two parts closer together than the cutter reaches at depth
            let mut d = proj("outside", 3.0);
            d.machine = None;
            with_tool(&mut d, shape, dia);
            d.ops.push(crate::model::Operation {
                name: String::new(),
                id: crate::ids::OperationId::from_wire(2).unwrap(),
                p: d.ops[0].p.clone(),
            });
            d.oid = 2;
            d.loops.push(shapes::new_rect(
                [46.0, 10.0],
                [56.0, 30.0],
                0.0,
                crate::ids::OperationId::from_wire(2),
            ));
            assert!(kinds(&d).contains(&Kind::Overcut), "{shape} close");
            d.loops.pop();
            d.loops.push(shapes::new_rect(
                [55.0, 10.0],
                [58.0, 30.0],
                0.0,
                crate::ids::OperationId::from_wire(2),
            ));
            assert!(!kinds(&d).contains(&Kind::Overcut), "{shape} apart");
        }
        // a ball nose too wide for a narrow pocket at that depth
        let mut d = proj("pocket", 2.5);
        d.machine = None;
        with_tool(&mut d, "ball", 6.0);
        d.loops.push(shapes::new_rect(
            [5.0, 5.0],
            [7.0, 7.0],
            0.0,
            crate::ids::OperationId::from_wire(1),
        ));
        assert!(kinds(&d).contains(&Kind::TooSmall));
        // ordinary jobs with these tools stay quiet
        for (shape, dia, k) in [
            ("ball", 3.0, "pocket"),
            ("vbit", 6.0, "pocket"),
            ("ball", 3.0, "outside"),
            ("vbit", 6.0, "inside"),
        ] {
            let mut d = proj(k, 2.0);
            d.machine = None;
            with_tool(&mut d, shape, dia);
            assert_eq!(kinds(&d), vec![], "{shape} {k}");
        }
    }
}

#[cfg(test)]
mod drawing_tests {
    use super::*;

    fn project() -> ProjectData {
        crate::load_project(include_str!(
            "../tests/data/two_ops_toolchange.project.json"
        ))
        .unwrap()
        .data
    }

    fn kinds(d: &ProjectData) -> Vec<Kind> {
        drawing(d).into_iter().map(|f| f.kind).collect()
    }

    #[test]
    fn a_tidy_drawing_has_no_findings() {
        assert!(drawing(&project()).is_empty(), "{:?}", drawing(&project()));
    }

    #[test]
    fn each_kind_is_found() {
        let mut d = project();
        // a shape off the stock's right edge
        let w = (d.stock.w * S) as i64;
        for p in d.loops[0].pts.chunks_exact_mut(2) {
            p[0] += w;
        }
        assert_eq!(kinds(&d), vec![Kind::OutsideStock]);

        let mut d = project();
        let mut m = d.machine.clone().unwrap_or_default();
        m.x = d.stock.w - 1.0;
        d.machine = Some(m);
        assert_eq!(
            kinds(&d),
            vec![Kind::StockExceedsMachine],
            "the generator's own test"
        );

        let mut d = project();
        d.loops[0].ops.clear();
        let f = drawing(&d);
        assert_eq!(
            f.iter().map(|f| f.kind).collect::<Vec<_>>(),
            vec![Kind::NoOperation, Kind::EmptyOperation]
        );
        assert_eq!(f[1].op, Some(0), "the pocket lost its only shape");

        let mut d = project();
        let pocket = d.ops[0].id;
        let k = d
            .loops
            .iter()
            .position(|l| l.uses_operation(pocket))
            .unwrap();
        d.loops[k].c = 0;
        let f = drawing(&d);
        assert_eq!(
            f.iter().map(|f| (f.kind, f.op)).collect::<Vec<_>>(),
            vec![(Kind::OpenContour, Some(0))]
        );
        assert!(f[0].msg.contains("Operation 1"), "{}", f[0].msg);
    }

    #[test]
    fn the_generator_says_the_same_about_the_stock() {
        let mut d = project();
        let mut m = d.machine.clone().unwrap_or_default();
        m.y = d.stock.h - 1.0;
        d.machine = Some(m);
        let out = crate::toolpath::generate(&d, crate::model::Units::Metric).unwrap();
        assert!(out
            .notes
            .iter()
            .any(|n| n.code == crate::toolpath::NoteCode::StockExceedsMachine));
        assert!(kinds(&d).contains(&Kind::StockExceedsMachine));
    }
}

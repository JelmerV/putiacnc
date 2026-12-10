//! Tests of the post engine: the built-in packages (their whole text for each kind of event), the template rules
//! (each handler, word mode, number format, the motion group, `?` lines, filters, comment styles), every load error, the render
//! errors, the lint of the built-ins and the TX-35 manifest of the spec.
use super::ToolNumbers;
use super::*;
use crate::model::Units;
use crate::program::{ArcTo, CommentKind, DwellWhy, Event, Meta, Program, ToolRef, Xyz};
use std::sync::LazyLock;

static MACHINE: LazyLock<Machine> = LazyLock::new(Machine::default);
static NO_PROPS: LazyLock<BTreeMap<String, PropValue>> = LazyLock::new(BTreeMap::new);
fn ctx() -> PostCtx<'static> {
    PostCtx {
        machine: &MACHINE,
        props: &NO_PROPS,
        safe_z: 5.0,
    }
}

fn render_with(p: &Package, prog: &Program) -> Rendered {
    p.render(prog, &ctx()).unwrap_or_else(|e| panic!("{e}"))
}
fn render(d: Dialect, prog: &Program) -> Rendered {
    render_with(builtin(d), prog)
}
/// Property values for a test (a machine's `post_props`).
fn props(kv: &[(&str, PropValue)]) -> BTreeMap<String, PropValue> {
    kv.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}
fn render_props(p: &Package, prog: &Program, props: &BTreeMap<String, PropValue>) -> Rendered {
    p.render(
        prog,
        &PostCtx {
            machine: &MACHINE,
            props,
            safe_z: 5.0,
        },
    )
    .unwrap_or_else(|e| panic!("{e}"))
}
/// The built-in with arcs over the whole program (its `arcs` property on).
fn render_arcs(d: Dialect, prog: &Program) -> Rendered {
    render_props(builtin(d), prog, &props(&[(ARCS, PropValue::Bool(true))]))
}
/// The well-known properties, for a test package that wants them.
const MACHINE_PROPS: &str = "[properties]\nline_numbers = { type = \"bool\", default = false }\narcs = { type = \"bool\", default = false }\nstart_code = { type = \"text\", default = \"\" }\nend_code = { type = \"text\", default = \"\" }\n";
fn text(d: Dialect, prog: &Program) -> String {
    render(d, prog).lines.join("\n")
}

/// A package from a manifest body (after a 3-line [post] header, so the body starts on line 4).
fn pkg(body: &str) -> Package {
    Package::load(
        "t.toml",
        &format!("[post]\nformat_version = 1\nname = \"T\"\n{body}"),
    )
    .unwrap_or_else(|e| panic!("{e}"))
}
fn load_err(body: &str) -> PostError {
    Package::load(
        "t.toml",
        &format!("[post]\nformat_version = 1\nname = \"T\"\n{body}"),
    )
    .unwrap_err()
}

fn tool(n: u16, name: &str) -> Event {
    Event::ToolChange {
        tool: Box::new(ToolRef {
            id: format!("t{n}"),
            name: name.into(),
            number: n,
            length_offset: None,
            from: crate::program::NumberFrom::FirstUse,
            dia: 3.175,
            shape: "flat".into(),
        }),
    }
}
fn c(text: &str, kind: CommentKind) -> Event {
    Event::Comment {
        text: text.into(),
        kind,
    }
}
fn rapid(x: Option<f64>, y: Option<f64>, z: Option<f64>) -> Event {
    Event::Rapid {
        to: Xyz::new(x, y, z),
    }
}
fn feed(x: Option<f64>, y: Option<f64>, z: Option<f64>, f: Option<f64>) -> Event {
    Event::Feed {
        to: Xyz::new(x, y, z),
        feed: f.unwrap_or(800.0),
        write_feed: f.is_some(),
    }
}
fn stop(m: &str) -> Event {
    Event::Stop {
        message: m.into(),
        optional: false,
    }
}

/// A small two-tool program as the generator would make it for the dialect's capabilities: a stop for the operator before the tool
/// change unless the controller changes tools, and stops instead of spindle commands when the operator runs the spindle.
fn program(d: Dialect, units: Units) -> Program {
    use CommentKind::*;
    let caps = builtin(d).caps();
    let manual = caps.tool_change == ToolChangeMode::Manual;
    let by_hand = caps.spindle == SpindleCtl::Manual;
    let mut ev = vec![
        c("PatioCNC - test", Info),
        c(
            "Stock 100 x 50 x 12 mm; XY0 = lower-left corner of stock, Z0 = top surface",
            Info,
        ),
        Event::Setup,
    ];
    let start_at = ev.len();
    ev.push(rapid(None, None, Some(5.0)));
    ev.push(tool(1, "1/8\u{2033} flat (end) mill"));
    ev.push(if by_hand {
        stop("Start the spindle at 18000 rpm, then resume")
    } else {
        Event::SpindleOn { rpm: 18000.0 }
    });
    if !by_hand {
        ev.push(Event::Dwell {
            seconds: 2.0,
            why: DwellWhy::SpinUp,
        });
    }
    ev.extend([
        c("Operation 1: outside, tool 3.175 mm", Operation),
        rapid(Some(10.0), Some(-2.5), None),
        rapid(None, None, Some(0.5)),
        feed(None, None, Some(0.0), Some(250.0)),
        c("Pass 1", Pass),
        feed(None, None, None, Some(800.0)),
        feed(Some(20.0), None, Some(-1.0), None),
        feed(Some(12.7), Some(0.0004), None, None),
        rapid(None, None, Some(5.0)),
    ]);
    if !by_hand {
        ev.push(Event::SpindleOff);
    }
    if manual {
        ev.push(stop("Change tool to 6 mm, then touch off Z0 and resume"));
    }
    ev.push(tool(2, "6 mm"));
    ev.push(Event::Dwell {
        seconds: 0.13,
        why: DwellWhy::Requested,
    });
    if !by_hand {
        ev.push(Event::SpindleOff);
    }
    ev.push(Event::ProgramEnd {
        park: Some(Xyz::new(Some(0.0), Some(0.0), None)),
    });
    Program {
        meta: Meta {
            units,
            wcs: caps.wcs_name(2),
            start_at,
            ..Meta::default()
        },
        events: ev,
    }
}

// ---------- the built-ins: the text of each event ----------

#[test]
fn grbl_metric() {
    let want = "\
(PatioCNC - test)
(Stock 100 x 50 x 12 mm; XY0 = lower-left corner of stock, Z0 = top surface)
G21 G90 G17 G94 G56
G0 Z5
(Tool: 1/8in flat -end- mill)
M3 S18000
G4 P2
(Operation 1: outside, tool 3.175 mm)
G0 X10 Y-2.5
G0 Z0.5
G1 Z0 F250
(Pass 1)
G1 F800
G1 X20 Z-1
G1 X12.7 Y0
G0 Z5
M5
M0 ; Change tool to 6 mm, then touch off Z0 and resume
(Tool: 6 mm)
G4 P0.13
M5
G0 X0 Y0
M2";
    for d in [Dialect::Grbl, Dialect::GrblHal, Dialect::FluidNc] {
        assert_eq!(text(d, &program(d, Units::Metric)), want, "{d:?}");
    }
}

#[test]
fn grbl_imperial() {
    let t = text(Dialect::Grbl, &program(Dialect::Grbl, Units::Imperial));
    let lines: Vec<&str> = t.lines().collect();
    assert_eq!(lines[2], "G20 G90 G17 G94 G56");
    assert_eq!(lines[3], "G0 Z0.1969");
    // 4 decimals, feeds with 2, and a value that rounds to nothing is written as 0
    assert_eq!(
        &lines[8..15],
        &[
            "G0 X0.3937 Y-0.0984",
            "G0 Z0.0197",
            "G1 Z0 F9.84",
            "(Pass 1)",
            "G1 F31.5",
            "G1 X0.7874 Z-0.0394",
            "G1 X0.5 Y0"
        ]
    );
    assert_eq!(&lines[lines.len() - 2..], &["G0 X0 Y0", "M2"]);
    // comment and message texts are not converted: they are final text
    assert!(
        t.contains("(Operation 1: outside, tool 3.175 mm)")
            && t.contains("M0 ; Change tool to 6 mm,")
    );
}

#[test]
fn mach_metric() {
    let want = "\
(PatioCNC - test)
(Stock 100 x 50 x 12 mm; XY0 = lower-left corner of stock, Z0 = top surface)
G21 G90 G17 G94
G40 G49 G80
G56
G0 Z5
T1 M6 (Tool 1: 1/8in flat -end- mill)
M3 S18000
G4 P2
(Operation 1: outside, tool 3.175 mm)
G0 X10 Y-2.5
G0 Z0.5
G1 Z0 F250
(Pass 1)
G1 F800
G1 X20 Z-1
G1 X12.7 Y0
G0 Z5
M5
T2 M6 (Tool 2: 6 mm)
G4 P0.13
M5
G0 X0 Y0
M30";
    assert_eq!(
        text(Dialect::Mach, &program(Dialect::Mach, Units::Metric)),
        want
    );
    let i = text(Dialect::Mach, &program(Dialect::Mach, Units::Imperial));
    assert!(
        i.starts_with("(PatioCNC - test)\n(Stock 100 x 50 x 12 mm;")
            && i.contains("\nG20 G90 G17 G94\nG40 G49 G80\nG56\nG0 Z0.1969\n"),
        "{i}"
    );
    // a stop on Mach3 has its message in brackets
    let mut p = program(Dialect::Mach, Units::Metric);
    p.events.insert(
        p.events.len() - 1,
        stop("Operation 1 done: resume when ready"),
    );
    assert!(text(Dialect::Mach, &p).contains("\nM0 (Operation 1 done: resume when ready)\n"));
}

#[test]
fn marlin_metric() {
    let want = "\
; PatioCNC - test
; Stock 100 x 50 x 12 mm; XY0 = lower-left corner of stock, Z0 = top surface
G21 G90
; Marlin: jog the tool to the zero of the job and set it there with G92 X0 Y0 Z0 before you run this file
; Spindle: by hand. The program stops to ask you to start and stop it
G0 Z5
; Tool: 1/8in flat -end- mill
M0 Start the spindle at 18000 rpm, then resume
; Operation 1: outside, tool 3.175 mm
G0 X10 Y-2.5
G0 Z0.5
G1 Z0 F250
; Pass 1
G1 F800
G1 X20 Z-1
G1 X12.7 Y0
G0 Z5
M0 Change tool to 6 mm, then touch off Z 0 and resume
; Tool: 6 mm
G4 P130
G0 X0 Y0
; End of program";
    assert_eq!(
        text(Dialect::Marlin, &program(Dialect::Marlin, Units::Metric)),
        want
    );
    assert!(
        text(Dialect::Marlin, &program(Dialect::Marlin, Units::Imperial))
            .contains("\nG20 G90\n; Marlin: jog")
    );
}

#[test]
fn numbers_and_the_machines_own_code_in_every_dialect() {
    for d in Dialect::ALL {
        for units in [Units::Metric, Units::Imperial] {
            let plain = render(d, &program(d, units));
            let p = program(d, units);
            let code = props(&[
                (
                    START_CODE,
                    PropValue::Text("(start: dust shoe)\n  M8  \n\n".into()),
                ),
                (END_CODE, PropValue::Text("M9".into())),
            ]);
            let r = render_props(builtin(d), &p, &code);
            assert_eq!((r.start_lines, r.end_lines, r.numbered), (2, 1, false));
            // after the setup, before the first lift; the end code just before the last line
            let at = plain
                .lines
                .iter()
                .position(|l| l.starts_with("G0 Z"))
                .unwrap();
            let n = plain.lines.len();
            assert_eq!(r.lines.len(), n + 3);
            assert_eq!(&r.lines[..at], &plain.lines[..at], "{d:?}");
            let start = if d == Dialect::Marlin {
                "; start: dust shoe"
            } else {
                "(start: dust shoe)"
            };
            assert_eq!(
                &r.lines[at..at + 3],
                &[start.to_string(), "M8".into(), plain.lines[at].clone()],
                "{d:?}"
            );
            assert_eq!(
                &r.lines[n + 1..],
                &["M9".to_string(), plain.lines[n - 1].clone()],
                "{d:?}"
            );
            assert_eq!(&r.source[at..at + 2], &[None, None]);
            assert_eq!(r.source[n + 1], None);
            assert_eq!(r.source[at + 2], Some(p.meta.start_at));
            // line numbers come last and cover everything
            let mut code = code.clone();
            code.insert(LINE_NUMBERS.into(), PropValue::Bool(true));
            let num = render_props(builtin(d), &p, &code);
            assert!(num.numbered);
            assert_eq!(num.lines.len(), r.lines.len());
            for (i, (a, b)) in num.lines.iter().zip(&r.lines).enumerate() {
                assert_eq!(*a, format!("N{} {}", (i + 1) * 10, b));
            }
            assert_eq!(num.source, r.source);
        }
    }
}

#[test]
fn every_line_has_its_event() {
    for d in Dialect::ALL {
        let p = program(d, Units::Metric);
        let r = render(d, &p);
        assert_eq!(r.lines.len(), r.source.len());
        assert!(r.source.windows(2).all(|w| w[0] <= w[1]), "{d:?}: in order");
        // every event writes at least one line, and the setup block and the end say so for all of theirs
        let mut seen: Vec<usize> = r.source.iter().map(|s| s.unwrap()).collect();
        seen.dedup();
        assert_eq!(seen, (0..p.events.len()).collect::<Vec<_>>(), "{d:?}");
        let setup = p.events.iter().position(|e| *e == Event::Setup).unwrap();
        let n = r.source.iter().filter(|s| **s == Some(setup)).count();
        assert_eq!(
            n,
            match d {
                Dialect::Mach | Dialect::Marlin => 3,
                _ => 1,
            },
            "{d:?}"
        );
        assert_eq!(
            r.source
                .iter()
                .filter(|s| **s == Some(p.events.len() - 1))
                .count(),
            2,
            "{d:?}: park and end"
        );
        assert_eq!(
            (r.extension.as_str(), r.line_ending),
            ("nc", LineEnding::Lf)
        );
    }
}

/// A program with a circle of short cuts (48 points, radius 10 around (30, 20)) between a lift and a plunge.
fn circle_program() -> (Program, usize) {
    let mut ev = vec![
        Event::Setup,
        rapid(None, None, Some(5.0)),
        rapid(Some(40.0), Some(20.0), None),
        feed(None, None, Some(-1.0), Some(200.0)),
    ];
    let first = ev.len();
    for i in 1..=48 {
        let a = i as f64 / 48.0 * std::f64::consts::TAU;
        ev.push(feed(
            Some(30.0 + 10.0 * a.cos()),
            Some(20.0 + 10.0 * a.sin()),
            None,
            if i == 1 { Some(800.0) } else { None },
        ));
    }
    ev.push(rapid(None, None, Some(5.0)));
    ev.push(Event::ProgramEnd {
        park: Some(Xyz::new(Some(0.0), Some(0.0), None)),
    });
    (
        Program {
            meta: Meta {
                start_at: 1,
                ..Meta::default()
            },
            events: ev,
        },
        first,
    )
}

/// The program as text with no arcs at all (what `arcs::text::fit_arcs` reads).
fn base(d: Dialect, p: &Program) -> Rendered {
    let mut q = p.clone();
    q.meta.troch.clear();
    render(d, &q)
}

#[test]
fn a_fitted_arc_comes_from_the_first_event_of_its_run() {
    let (p, first) = circle_program();
    let r = render_arcs(Dialect::Grbl, &p);
    let plain = base(Dialect::Grbl, &p).lines;
    assert_eq!(
        r.lines,
        crate::arcs::text::fit_arcs(&plain, 3, 1.0).0,
        "the same text as fitting the lines"
    );
    assert!(r.arcs >= 2 && r.troch_arcs == 0, "{} arcs", r.arcs);
    let arcs: Vec<usize> = (0..r.lines.len())
        .filter(|&i| r.lines[i].starts_with("G2 ") || r.lines[i].starts_with("G3 "))
        .collect();
    assert_eq!(arcs.len(), r.arcs);
    // the first arc starts the circle: its source is the first cut of the circle, and its feed is that cut's
    assert_eq!(r.source[arcs[0]], Some(first));
    assert!(r.lines[arcs[0]].ends_with(" F800"), "{}", r.lines[arcs[0]]);
    // each later arc comes from an event further along the circle; the lines around keep their own events
    assert!(arcs.windows(2).all(|w| r.source[w[0]] < r.source[w[1]]));
    assert!(r.source[*arcs.last().unwrap()].unwrap() < first + 48);
    let after = arcs.last().unwrap() + 1;
    assert_eq!(
        (r.lines[after].as_str(), r.source[after]),
        ("G0 Z5", Some(first + 48))
    );
    assert_eq!(
        r.source[..arcs[0]].to_vec(),
        vec![Some(0), Some(1), Some(2), Some(3)]
    );
    // in inches too
    let mut pi = p.clone();
    pi.meta.units = Units::Imperial;
    assert_eq!(
        render_arcs(Dialect::Grbl, &pi).lines,
        crate::arcs::text::fit_arcs(&base(Dialect::Grbl, &pi).lines, 4, 25.4).0
    );
}

#[test]
fn only_the_trochoidal_ranges_are_fitted_without_arcs() {
    let (mut p, first) = circle_program();
    let plain = render(Dialect::Grbl, &p);
    assert!(
        plain
            .lines
            .iter()
            .all(|l| !l.starts_with("G3 ") && !l.starts_with("G2 "))
            && plain.troch_arcs == 0
    );
    // the range starts a few events before the loops, so the fitter knows where the tool is
    p.meta.troch = vec![(first - 2, first + 48)];
    let r = render(Dialect::Grbl, &p);
    assert!(r.troch_arcs >= 2 && r.arcs == 0);
    // (the GRBL setup is one line, so event i is line i up to the end)
    let base_lines = plain.lines.clone();
    let (fitted, _) = crate::arcs::text::fit_arcs(&base_lines[first - 2..first + 48], 3, 1.0);
    assert_eq!(&r.lines[first - 2..first - 2 + fitted.len()], &fitted[..]);
    assert_eq!(&r.lines[..first - 2], &base_lines[..first - 2]);
    assert_eq!(
        &r.lines[first - 2 + fitted.len()..],
        &base_lines[first + 48..]
    );
    assert!(r.source.windows(2).all(|w| w[0] <= w[1]));
    // a range that holds no arc changes nothing
    p.meta.troch = vec![(0, 3)];
    assert_eq!(render(Dialect::Grbl, &p), plain);
    // a range that starts right at the loops knows where the tool is from the moves before it: the same text as the range that starts
    // before them (`a_range_starts_from_where_the_program_has_the_tool`)
    p.meta.troch = vec![(first, first + 48)];
    assert_eq!(render(Dialect::Grbl, &p).lines, r.lines);
}

#[test]
fn operation_markers_write_nothing_and_do_not_break_a_run() {
    let (mut p, first) = circle_program();
    let r0 = render_arcs(Dialect::Grbl, &p);
    // markers in the middle of the circle: no line, and the same arcs
    p.events
        .insert(first + 10, Event::OperationEnd { index: 0 });
    p.events.insert(
        first + 11,
        Event::OperationStart {
            index: 1,
            name: "pocket".into(),
        },
    );
    let r = render_arcs(Dialect::Grbl, &p);
    assert_eq!(r.lines, r0.lines);
    assert_eq!(r.arcs, r0.arcs);
}

#[test]
fn stops_are_read_back() {
    let mut p = Program {
        meta: Meta::default(),
        events: vec![stop("Change tool"), stop("Set Z0 (here); then go")],
    };
    for d in Dialect::ALL {
        let r = render(d, &p);
        assert_eq!(stop_message(&r.lines[0]), Some("Change tool"), "{d:?}");
        let want = if d == Dialect::Marlin {
            "Set Z 0 here then go"
        } else {
            "Set Z0 (here); then go"
        };
        assert_eq!(
            stop_message(&r.lines[1]).map(|m| m.trim_end_matches(')')),
            Some(want.trim_end_matches(')')),
            "{d:?}: {}",
            r.lines[1]
        );
    }
    assert_eq!(render(Dialect::Grbl, &p).lines[0], "M0 ; Change tool");
    assert_eq!(render(Dialect::Mach, &p).lines[0], "M0 (Change tool)");
    assert_eq!(render(Dialect::Marlin, &p).lines[0], "M0 Change tool");
    // a message the plain filter empties still writes its stop, with the space after M0 (as Marlin's stop always did)
    p.events = vec![stop(";;;")];
    assert_eq!(render(Dialect::Marlin, &p).lines, vec!["M0 ".to_string()]);
    assert_eq!(stop_message("M0"), None);
    assert_eq!(
        number_lines(vec!["G21".into(), "M2".into()]),
        vec!["N10 G21".to_string(), "N20 M2".to_string()]
    );
}

// ---------- the template rules ----------

/// Every handler with the engine's defaults (a package with no [templates]).
#[test]
fn the_default_of_every_handler() {
    let p = pkg("");
    let want = "\
(PatioCNC - test program)
(Stock 100 x 50 x 12 mm; XY0 = lower-left corner of stock, Z0 = top surface)
G21 G90 G17 G54
G0 Z5
(Tool: 1/8in flat -end- mill)
M3 S18000
G4 P2
(Operation 1: outside, tool 3.175 mm)
G0 X10 Y-2.5
G0 Z0.5
G1 Z-1 F250
(Pass 1)
G1 X20 F800
G1 X30 Y10
G3 X20 Y20 I-10 J0
G0 Z5
M5
M0 (Change tool to 6 mm, then touch off Z0 and resume)
(Tool: 6 mm)
M3 S12000
G4 P2
(Operation 2: pocket, tool 6 mm)
G0 X40 Y20
G1 Z-0.5 F300
G4 P0.13
G1 X50 Y20 F1000
G0 Z5
M5
M0 (Operation 2 done: resume when ready)
M5
G0 X0 Y0
M30";
    assert_eq!(
        render_with(&p, &test_program(p.caps())).lines.join("\n"),
        want
    );
    // an ATC with length offsets: T# M6 and G43 H# by default, no stop before the change
    let atc = pkg("[caps]\ntool_change = \"atc\"\nlength_offset = true\n");
    let t = render_with(&atc, &test_program(atc.caps())).lines;
    let i = t.iter().position(|l| l.starts_with("T2 M6")).unwrap();
    assert_eq!(
        &t[i - 1..i + 3],
        &[
            "M5".to_string(),
            "T2 M6 (Tool 2: 6 mm)".into(),
            "G43 H2".into(),
            "M3 S12000".into()
        ]
    );
    assert!(!t.iter().any(|l| l.contains("Change tool")));
}

/// A package with every handler of its own, VCarve TX-35 style: modal words, padded numbers, no spaces, modal G1, no comments.
fn tx_style() -> Package {
    pkg(r#"
[caps]
tool_change = "atc"
length_offset = true
dwell = "none"
comments = "none"
[format]
xyz = { decimals = 3, trim = false, length = true }
feed = { decimals = 1, trim = false, length = true }
rpm = { decimals = 0 }
[words]
X = { format = "xyz", modal = true }
Y = { format = "xyz", modal = true }
Z = { format = "xyz", modal = true }
I = { format = "xyz", incremental = true }
J = { format = "xyz", incremental = true }
F = { format = "feed", modal = true }
S = { format = "rpm" }
[modal]
motion = { codes = ["G0", "G1", "G2", "G3"], always = ["G0", "G2", "G3"] }
[templates]
on_open = "G21"
on_section = "(section {section.number}: {section.name})"
on_section_tool = """
M06T{tool.number}
G43H{tool.offset}
"""
on_section_end = "(end of {section.number})"
on_rapid = "{G}{X}{Y}{Z}"
on_linear = "{G}{X}{Y}{Z}{F}"
on_circular = "{G}{X}{Y}{I}{J}{F}"
on_dwell = "G4 {P}"
on_command = """
?spindle_on: {S}M03
?spindle_off: M5
?stop: M0
"""
on_comment = "({text})"
on_close = """
G0{Z:park}
G0{X:park}{Y:park}
M30
"""
"#)
}

// ---------- the modal resets of the engine ----------

fn tool_ev(n: u16) -> Event {
    Event::ToolChange {
        tool: Box::new(ToolRef {
            id: format!("t{n}"),
            name: format!("T{n}"),
            number: n,
            length_offset: None,
            from: crate::program::NumberFrom::Tool,
            dia: 3.0,
            shape: "flat".into(),
        }),
    }
}

#[test]
fn a_tool_change_writes_x_and_y_again_but_never_adds_z() {
    // the changer moved the machine: the modal X and Y are written again on the next move (Y did not change, X did), but a Z the move does
    // not give is not added to it (the tool would come down from the changer's height while it moves across)
    let p = tx_style();
    let ev = vec![
        Event::Setup,
        tool_ev(1),
        Event::SpindleOn { rpm: 10000.0 },
        rapid(Some(1.0), Some(2.0), None),
        rapid(None, None, Some(5.0)),
        Event::Feed {
            to: Xyz::new(None, None, Some(-1.0)),
            feed: 100.0,
            write_feed: true,
        },
        rapid(None, None, Some(5.0)),
        Event::SpindleOff,
        tool_ev(2),
        Event::SpindleOn { rpm: 12000.0 },
        rapid(Some(3.0), None, None),
        rapid(None, None, Some(5.0)),
        Event::SpindleOff,
        Event::ProgramEnd {
            park: Some(Xyz::new(Some(0.0), Some(0.0), Some(30.0))),
        },
    ];
    let t = render_with(
        &p,
        &Program {
            meta: Meta::default(),
            events: ev,
        },
    )
    .lines;
    assert_eq!(
        t,
        [
            "G21",
            "M06T1",
            "G43H1",
            "S10000M03",
            "G0X1.000Y2.000",
            "G0Z5.000",
            "G1Z-1.000F100.0",
            "G0Z5.000",
            "M5",
            "M06T2",
            "G43H2",
            "S12000M03",
            "G0X3.000Y2.000",
            "G0Z5.000",
            "M5",
            "G0Z30.000",
            "G0X0.000Y0.000",
            "M30"
        ]
    );
}

#[test]
fn a_section_start_keeps_the_modal_words() {
    // nothing moves at a section start: an axis that did not change is not written again
    let p = tx_style();
    let ev = vec![
        Event::Setup,
        tool_ev(1),
        Event::SpindleOn { rpm: 10000.0 },
        rapid(Some(1.0), Some(2.0), None),
        rapid(None, None, Some(5.0)),
        Event::OperationStart {
            index: 1,
            name: "pocket".into(),
        },
        rapid(Some(4.0), None, None),
        Event::OperationEnd { index: 1 },
    ];
    let t = render_with(
        &p,
        &Program {
            meta: Meta::default(),
            events: ev,
        },
    )
    .lines;
    assert_eq!(&t[t.len() - 1..], ["G0X4.000"], "{t:?}");
}

#[test]
fn a_cut_that_only_sets_the_feed_writes_it_on_the_next_cut_when_f_is_modal() {
    let ev = vec![
        Event::Setup,
        rapid(Some(1.0), Some(1.0), Some(5.0)),
        Event::Feed {
            to: Xyz::new(None, None, Some(-1.0)),
            feed: 250.0,
            write_feed: true,
        },
        Event::Feed {
            to: Xyz::NONE,
            feed: 800.0,
            write_feed: true,
        },
        Event::Feed {
            to: Xyz::new(Some(5.0), None, None),
            feed: 800.0,
            write_feed: false,
        },
    ];
    // modal F (VCarve's form): no line of its own, the next cut carries it
    let t = render_with(
        &tx_style(),
        &Program {
            meta: Meta::default(),
            events: ev.clone(),
        },
    )
    .lines;
    assert_eq!(
        &t[1..],
        ["G0X1.000Y1.000Z5.000", "G1Z-1.000F250.0", "X5.000F800.0"]
    );
    // the built-ins (F as given) write it where the generator says, as they always did
    let t = render_with(
        builtin(Dialect::Grbl),
        &Program {
            meta: Meta::default(),
            events: ev,
        },
    )
    .lines;
    assert_eq!(&t[1..], ["G0 X1 Y1 Z5", "G1 Z-1 F250", "G1 F800", "G1 X5"]);
}

#[test]
fn modal_words_padded_numbers_and_a_modal_motion_code() {
    let p = tx_style();
    let want = "\
G21
M06T1
G43H1
S18000M03
G0X10.000Y-2.500
G0Z5.000
G0Z0.500
G1Z-1.000F250.0
X20.000F800.0
X30.000Y10.000
G3X20.000Y20.000I-10.000J0.000
G0Z5.000
M5
M06T2
G43H2
S12000M03
G0X40.000Y20.000
G0Z5.000
G1Z-0.500F300.0
X50.000F1000.0
G0Z5.000
M5
M0
M5
G0Z5.000
G0X0.000Y0.000
M30";
    // comments none: no comment lines (and no section lines, which are comments here); dwell none: P has no value, so G4 is left out;
    // after each tool change and stop the modal words are written again, each axis on a move along it (the first rapid after a change
    // writes X and Y only); with length offsets the test program has no lift before the
    // first tool, and comes down on Z alone after each change (as the generator); the park's words are the park (G0Z5.000 after M0)
    assert_eq!(
        render_with(&p, &test_program(p.caps())).lines.join("\n"),
        want
    );
}

#[test]
fn as_given_modal_and_always_words() {
    let body = |mode: &str| {
        format!("[words]\nX = {{ format = \"xyz\", mode = \"{mode}\" }}\nY = {{ format = \"xyz\", mode = \"{mode}\" }}\nZ = {{ format = \"xyz\", mode = \"{mode}\" }}\n[templates]\non_rapid = \"G0 {{X}} {{Y}} {{Z}}\"\n")
    };
    let prog = Program {
        meta: Meta::default(),
        events: vec![
            rapid(Some(1.0), Some(2.0), Some(3.0)),
            rapid(Some(1.0001), None, None),
            rapid(None, Some(5.0), None),
            stop("x"),
            rapid(Some(4.0), None, None),
        ],
    };
    let lines = |mode: &str| {
        render_with(&pkg(&body(mode)), &prog)
            .lines
            .into_iter()
            .filter(|l| l.starts_with("G0"))
            .collect::<Vec<_>>()
    };
    // as given: exactly the axes the move gives, even when the text is the same (X1 again)
    assert_eq!(
        lines("as_given"),
        vec!["G0 X1 Y2 Z3", "G0 X1", "G0 Y5", "G0 X4"]
    );
    // modal: what changed as text; a move that changes no text writes no line; after a stop the axes again, each on a move along it
    // (Y with the move across; Z waits for a move up or down)
    assert_eq!(lines("modal"), vec!["G0 X1 Y2 Z3", "G0 Y5", "G0 X4 Y5"]);
    // always: the full position every time
    assert_eq!(
        lines("always"),
        vec!["G0 X1 Y2 Z3", "G0 X1 Y2 Z3", "G0 X1 Y5 Z3", "G0 X4 Y5 Z3"]
    );
    // a feed as given follows write_feed; modal compares the text
    let fp = |mode: &str| {
        pkg(&format!(
            "[words]\nF = {{ format = \"feed\", mode = \"{mode}\" }}\n"
        ))
    };
    let fprog = Program {
        meta: Meta::default(),
        events: vec![
            feed(Some(1.0), None, None, Some(800.0)),
            feed(Some(2.0), None, None, Some(800.02)),
            feed(Some(3.0), None, None, None),
        ],
    };
    assert_eq!(
        render_with(&fp("as_given"), &fprog).lines,
        vec!["G1 X1 F800", "G1 X2 F800", "G1 X3"]
    );
    assert_eq!(
        render_with(&fp("modal"), &fprog).lines,
        vec!["G1 X1 F800", "G1 X2", "G1 X3"]
    );
    assert_eq!(
        render_with(&fp("always"), &fprog).lines,
        vec!["G1 X1 F800", "G1 X2 F800", "G1 X3 F800"]
    );
}

#[test]
fn the_motion_group() {
    let prog = Program {
        meta: Meta::default(),
        events: vec![
            rapid(Some(1.0), None, None),
            feed(Some(2.0), None, None, Some(100.0)),
            feed(Some(3.0), None, None, None),
            rapid(None, None, Some(1.0)),
            feed(Some(4.0), None, None, None),
        ],
    };
    let g = |always: &str| {
        render_with(&pkg(&format!("[modal]\nmotion = {{ codes = [\"G3\", \"G2\", \"G1\", \"G0\"], always = [{always}] }}\n")), &prog).lines
    };
    assert_eq!(g(""), vec!["G0 X1", "G1 X2 F100", "X3", "G0 Z1", "G1 X4"]);
    assert_eq!(
        g("\"G1\""),
        vec!["G0 X1", "G1 X2 F100", "G1 X3", "G0 Z1", "G1 X4"]
    );
    assert_eq!(g("\"G0\", \"G1\", \"G2\", \"G3\""), g("\"G1\""));
}

#[test]
fn question_lines_take_properties_and_flags() {
    let body = r#"
[properties]
coolant = { type = "bool", default = false, title = "Coolant on with the spindle" }
park_z = { type = "number", default = 30, title = "Park height" }
[templates]
on_command = """
?spindle_on: M3 {S}
?spindle_on: ?coolant: M8
?spindle_off: M5
?stop: M0
"""
on_comment = """
?pass: (pass)
?!pass: ({text})
"""
on_close = """
G0 Z{prop.park_z}
M30
"""
"#;
    let p = pkg(body);
    assert_eq!(p.properties().len(), 2);
    let prog = Program {
        meta: Meta::default(),
        events: vec![
            c("Pass 1", CommentKind::Pass),
            c("hello", CommentKind::Info),
            Event::SpindleOn { rpm: 9000.0 },
            Event::ProgramEnd { park: None },
        ],
    };
    assert_eq!(
        render_with(&p, &prog).lines,
        vec![
            "(pass)",
            "(hello)",
            "M3 S9000",
            "?coolant: M8",
            "G0 Z30",
            "M30"
        ],
        "a ? line has one condition; the rest is text"
    );
    let mut props = BTreeMap::new();
    props.insert("park_z".to_string(), PropValue::Number(25.5));
    let r = p
        .render(
            &prog,
            &PostCtx {
                machine: &MACHINE,
                props: &props,
                safe_z: 5.0,
            },
        )
        .unwrap();
    assert_eq!(r.lines[4], "G0 Z25.5", "the machine's value");
    // a bool property switches a line
    let q = pkg(&body.replace("?spindle_on: ?coolant: M8", "?coolant: M8"));
    assert_eq!(render_with(&q, &prog).lines[3], "G0 Z30");
    props.insert("coolant".to_string(), PropValue::Bool(true));
    let r = q
        .render(
            &prog,
            &PostCtx {
                machine: &MACHINE,
                props: &props,
                safe_z: 5.0,
            },
        )
        .unwrap();
    assert_eq!(&r.lines[2..4], &["M3 S9000".to_string(), "M8".into()]);
    // a value of the wrong type is an error
    props.insert("coolant".to_string(), PropValue::Number(1.0));
    let e = q
        .render(
            &prog,
            &PostCtx {
                machine: &MACHINE,
                props: &props,
                safe_z: 5.0,
            },
        )
        .unwrap_err();
    assert!(e.message.contains("property `coolant`"), "{e}");
}

#[test]
fn tool_variables_and_flags() {
    let p = pkg(r#"
[caps]
tool_change = "atc"
[templates]
on_section_tool = """
?first: (first tool)
M6 T{tool.number} H{tool.offset} {S} ({tool.name})
?has_next: T{next_tool.number} (next: {next_tool.name|comment})
"""
"#);
    let mut prog = test_program(p.caps());
    if let Event::ToolChange { tool } = &mut prog.events[5] {
        tool.length_offset = Some(21);
    } else {
        panic!("{:?}", prog.events[5]);
    }
    let t = render_with(&p, &prog).lines;
    let a = t.iter().position(|l| l == "(first tool)").unwrap();
    assert_eq!(
        &t[a..a + 3],
        &[
            "(first tool)".to_string(),
            "M6 T1 H21 S18000 (1/8\u{2033} flat (end) mill)".into(),
            "T2 (next: 6 mm)".into()
        ]
    );
    let b = t.iter().position(|l| l.starts_with("M6 T2")).unwrap();
    assert_eq!(
        t[b], "M6 T2 H2 S12000 (6 mm)",
        "the offset is the number by default; S is the speed the tool starts at"
    );
    assert!(!t[b + 1].starts_with('T'), "no next tool after the last");
}

#[test]
fn dwell_units() {
    let prog = Program {
        meta: Meta::default(),
        events: vec![
            Event::Dwell {
                seconds: 2.0,
                why: DwellWhy::SpinUp,
            },
            Event::Dwell {
                seconds: 0.13,
                why: DwellWhy::Requested,
            },
        ],
    };
    assert_eq!(
        render_with(&pkg(""), &prog).lines,
        vec!["G4 P2", "G4 P0.13"]
    );
    assert_eq!(
        render_with(&pkg("[caps]\ndwell = \"milliseconds\"\n"), &prog).lines,
        vec!["G4 P2000", "G4 P130"]
    );
    assert!(
        render_with(&pkg("[caps]\ndwell = \"none\"\n"), &prog)
            .lines
            .is_empty(),
        "P has no value, so the line is left out"
    );
    let flags =
        pkg("[templates]\non_dwell = \"?spin_up: G4 {P} (spin up)\\n?requested: G4 {P}\"\n");
    assert_eq!(
        render_with(&flags, &prog).lines,
        vec!["G4 P2 (spin up)", "G4 P0.13"]
    );
}

/// Marlin's `G4` reads `P` as milliseconds (`S` is seconds): the built-in writes whole milliseconds, also where seconds × 1000 is
/// not a whole number in floating point (2.01 s is 2009.9999999999998 ms), and in inch output (a time, not a length).
#[test]
fn marlin_dwells_in_whole_milliseconds() {
    let dwells = [0.13, 2.01, 0.125, 30.0];
    let mut prog = Program {
        meta: Meta::default(),
        events: dwells
            .iter()
            .map(|&seconds| Event::Dwell {
                seconds,
                why: DwellWhy::Requested,
            })
            .collect(),
    };
    let want = vec!["G4 P130", "G4 P2010", "G4 P125", "G4 P30000"];
    assert_eq!(render(Dialect::Marlin, &prog).lines, want);
    prog.meta.units = Units::Imperial;
    assert_eq!(render(Dialect::Marlin, &prog).lines, want);
    // the other built-ins keep seconds, which their controllers read
    for d in [
        Dialect::Grbl,
        Dialect::GrblHal,
        Dialect::FluidNc,
        Dialect::Mach,
    ] {
        assert_eq!(
            render(d, &prog).lines,
            vec!["G4 P0.13", "G4 P2.01", "G4 P0.125", "G4 P30"],
            "{d:?}"
        );
    }
}

#[test]
fn comment_styles_inline_comments_and_the_machines_code() {
    let src = |style: &str| {
        format!("[caps]\ntool_change = \"atc\"\ncomments = \"{style}\"\n{MACHINE_PROPS}[templates]\non_section_tool = \"T{{tool.number}} M6 (Tool {{tool.number}}: {{tool.name|comment}})\"\n")
    };
    let code = props(&[
        (
            START_CODE,
            PropValue::Text("(dust shoe down)\nM8 (air)".into()),
        ),
        (END_CODE, PropValue::Text("( off )".into())),
    ]);
    let mut prog = Program {
        meta: Meta::default(),
        events: vec![
            c("  Pass 1 ", CommentKind::Pass),
            tool(1, "6 mm (2 flutes)"),
            Event::ProgramEnd { park: None },
        ],
    };
    prog.meta.start_at = 1;
    assert_eq!(
        render_props(&pkg(&src("paren")), &prog, &code).lines,
        vec![
            "(  Pass 1 )",
            "(dust shoe down)",
            "M8 (air)",
            "T1 M6 (Tool 1: 6 mm -2 flutes-)",
            "( off )",
            "M30"
        ]
    );
    assert_eq!(
        render_props(&pkg(&src("semicolon")), &prog, &code).lines,
        vec![
            "; Pass 1",
            "; dust shoe down",
            "M8 (air)",
            "T1 M6 ; Tool 1: 6 mm -2 flutes-",
            "; off",
            "M30"
        ]
    );
    let none = render_props(&pkg(&src("none")), &prog, &code);
    assert_eq!(none.lines, vec!["M8 (air)", "T1 M6", "M30"]);
    // what was put in, for the generator's note: the comment lines a post without comments leaves out are not
    assert_eq!((none.start_lines, none.end_lines), (1, 0));
    // a post without the properties has no machine code: a value for one is an error naming the machine (below)
    assert_eq!(
        render_with(&pkg(&src("paren").replace(MACHINE_PROPS, "")), &prog).lines,
        vec!["(  Pass 1 )", "T1 M6 (Tool 1: 6 mm -2 flutes-)", "M30"]
    );
}

#[test]
fn an_arc_event_through_on_circular() {
    let arc = |cw| {
        Event::Arc(Box::new(ArcTo {
            to: Xyz::new(Some(20.0), Some(0.0), Some(-1.0)),
            center: [15.0, 0.0],
            cw,
            feed: 600.0,
            write_feed: true,
        }))
    };
    let prog = Program {
        meta: Meta::default(),
        events: vec![rapid(Some(10.0), Some(0.0), None), arc(true), arc(false)],
    };
    assert_eq!(
        render(Dialect::Grbl, &prog).lines,
        vec!["G0 X10 Y0", "G2 X20 Y0 I5 J0 F600", "G3 X20 Y0 I-5 J0 F600"]
    );
    let mut inch = prog.clone();
    inch.meta.units = Units::Imperial;
    assert_eq!(
        render(Dialect::Grbl, &inch).lines[1],
        "G2 X0.7874 Y0 I0.1969 J0 F23.62"
    );
    // the default on_circular writes Z (a helix)
    assert_eq!(
        render_with(&pkg(""), &prog).lines[1],
        "G2 X20 Y0 Z-1 I5 J0 F600"
    );
    // an arc needs to know where it starts
    let e = builtin(Dialect::Grbl)
        .render(
            &Program {
                meta: Meta::default(),
                events: vec![arc(true)],
            },
            &ctx(),
        )
        .unwrap_err();
    assert!(e.message.contains("start is unknown"), "{e}");
}

#[test]
fn park_words_and_braces() {
    let p = pkg("[words]\nZ = { format = \"xyz\", modal = true }\n[templates]\non_close = \"G0 {Z:park} ({{park}})\\nG0 {X:park} {Y:park}\\nM30\"\n");
    let prog = Program {
        meta: Meta::default(),
        events: vec![
            rapid(Some(3.0), None, Some(7.0)),
            stop("x"),
            Event::ProgramEnd {
                park: Some(Xyz::new(Some(0.0), Some(0.0), None)),
            },
        ],
    };
    // Z:park: the park has no Z, so the current Z (written again: the stop made the modal Z forget); X and Y as the park gives them
    assert_eq!(
        render_with(&p, &prog).lines[2..],
        [
            "G0 Z7 ({park})".to_string(),
            "G0 X0 Y0".into(),
            "M30".into()
        ]
    );
}

#[test]
fn no_arcs_when_the_post_has_none() {
    let (p, _) = circle_program();
    let on = props(&[(ARCS, PropValue::Bool(true))]);
    let none = pkg(&format!("[caps]\narcs = \"none\"\n{MACHINE_PROPS}"));
    let r = render_props(&none, &p, &on);
    assert!(
        r.lines
            .iter()
            .all(|l| !l.starts_with("G2 ") && !l.starts_with("G3 "))
            && r.arcs == 0
    );
    assert_eq!(r.notes.len(), 1, "{:?}", r.notes);
    assert!(r.notes[0].contains("no arcs"));
    // and a smaller sweep makes more, shorter arcs
    let short = pkg(&format!("[caps]\nmax_arc_sweep = 45\n{MACHINE_PROPS}"));
    let (a, b) = (
        render_props(&pkg(MACHINE_PROPS), &p, &on).arcs,
        render_props(&short, &p, &on).arcs,
    );
    assert!(b > a && b >= 8, "{a} arcs, {b} with 45 degrees");
}

// ---------- errors ----------

#[test]
fn every_load_error_names_the_file_the_line_and_the_fix() {
    let at = |body: &str, line: Option<usize>, has: &str| {
        let e = load_err(body);
        assert_eq!(e.file, "t.toml");
        assert_eq!(e.line, line, "{body}: {e}");
        assert!(e.message.contains(has), "{body}: {e}");
        assert!(e.to_string().starts_with(&match line {
            Some(l) => format!("t.toml:{l}: "),
            None => "t.toml: ".into(),
        }));
    };
    // the version
    let e = Package::load("t.toml", "[post]\nname = \"T\"\n").unwrap_err();
    assert!(e.message.contains("add `format_version = 1`"), "{e}");
    let e = Package::load(
        "t.toml",
        "[post]\nformat_version = 2\nname = \"T\"\n[caps]\nteleport = true\n",
    )
    .unwrap_err();
    assert_eq!(e.line, Some(2));
    assert!(
        e.message
            .contains("format_version 2 is not one this PutiaCNC reads"),
        "the version first, before the unknown key: {e}"
    );
    // syntax, unknown keys and sections, wrong types
    at("[caps\narcs = 1\n", Some(4), "");
    at(
        "[caps]\nteleport = true\n",
        Some(5),
        "unknown field `teleport`",
    );
    at(
        "[caps]\narcs = \"spiral\"\n",
        Some(5),
        "unknown variant `spiral`",
    );
    at("[cap]\narcs = \"xy\"\n", Some(4), "unknown field `cap`");
    at(
        "[templates]\non_teleport = \"G0\"\n",
        Some(5),
        "unknown field `on_teleport`",
    );
    at("[caps]\nlength_offset = \"yes\"\n", Some(5), "invalid type");
    let e = Package::load("t.toml", "[post]\nformat_version = 1\n").unwrap_err();
    assert!(
        e.message.contains("missing field `name`") && e.message.contains("add it"),
        "{e}"
    );
    at("[post2]\n", Some(4), "unknown field `post2`");
    let e = Package::load("t.toml", "[post]\nformat_version = 1\nname = \" \"\n").unwrap_err();
    assert!(e.message.contains("name is empty"), "{e}");
    // caps values
    at("[caps]\nmax_arc_sweep = 360\n", Some(5), "at most 180");
    at(
        "[caps]\nwcs_count = 12\n",
        Some(5),
        "1 (one fixed system) to 9",
    );
    // properties
    at(
        "\n[properties]\nBad = { type = \"bool\", default = true }\n",
        Some(6),
        "lowercase",
    );
    at(
        "[properties]\nx = { type = \"bool\", default = 1 }\n",
        Some(5),
        "true or false",
    );
    at(
        "[properties]\nx = { type = \"colour\", default = \"red\" }\n",
        Some(5),
        "unknown type \"colour\"",
    );
    at(
        "[properties]\nx = { type = \"enum\", default = \"c\", options = [\"a\", \"b\"] }\n",
        Some(5),
        "one of the options (a, b)",
    );
    at(
        "[properties]\nx = { type = \"enum\", default = \"a\" }\n",
        Some(5),
        "needs options",
    );
    at(
        "[properties]\nx = { type = \"int\", default = 1, options = [\"a\"] }\n",
        Some(5),
        "only an enum has options",
    );
    at(
        "[properties]\nx = { type = \"int\", default = 1.5 }\n",
        Some(5),
        "whole number",
    );
    at(
        "[properties]\nx = { type = \"text\", default = 1 }\n",
        Some(5),
        "text in quotes",
    );
    at(
        "[properties]\nx = { type = \"bool\", default = true, colour = 1 }\n",
        Some(5),
        "unknown field `colour`",
    );
    // formats and words
    at("[format]\nxyz = { decimals = 12 }\n", Some(5), "0 to 9");
    at(
        "[format]\nxyz = { trim = false }\n",
        Some(5),
        "needs decimals",
    );
    at(
        "[format]\nxyz = { inch_decimals = 4 }\n",
        Some(5),
        "needs decimals (for mm) too",
    );
    at(
        "[words]\nQ = { format = \"xyz\" }\n",
        Some(5),
        "the words are X Y Z I J F S P",
    );
    at("[words]\nG = { format = \"xyz\" }\n", Some(5), "[modal]");
    at(
        "[words]\nN = { format = \"xyz\" }\n",
        Some(5),
        "line numbers",
    );
    at(
        "[words]\nT = { format = \"xyz\" }\n",
        Some(5),
        "{tool.number}",
    );
    at(
        "[words]\nX = { format = \"mm\" }\n",
        Some(5),
        "no format `mm`",
    );
    at(
        "[words]\nX = { mode = \"modal\", modal = true }\n",
        Some(5),
        "not both",
    );
    at(
        "[words]\nX = { mode = \"sometimes\" }\n",
        Some(5),
        "unknown variant `sometimes`",
    );
    at(
        "[words]\nI = { incremental = false }\n",
        Some(5),
        "absolute arc centres",
    );
    at(
        "[words]\nF = { incremental = true }\n",
        Some(5),
        "only for I and J",
    );
    // the motion group
    at(
        "[modal]\nplane = { codes = [\"G17\"] }\n",
        Some(5),
        "one group, `motion`",
    );
    at(
        "[modal]\nmotion = { codes = [\"G0\", \"G1\"] }\n",
        Some(5),
        "G0, G1, G2 and G3",
    );
    at(
        "[modal]\nmotion = { codes = [\"G0\", \"G1\", \"G2\", \"G3\"], always = [\"G4\"] }\n",
        Some(5),
        "`G4` in always",
    );
    // templates: the line of the template in the file, also inside a multi-line string
    at(
        "[templates]\non_rapid = \"G0 {Q}\"\n",
        Some(5),
        "{Q} is not a word",
    );
    at(
        "[templates]\non_close = \"\"\"\nG0 {X:park}\nM30 {tool.number}\n\"\"\"\n",
        Some(7),
        "has no value here",
    );
    at(
        "[templates]\non_close = '''\nM30\n{message}'''\n",
        Some(7),
        "{message} has no value here",
    );
    at(
        "[templates]\non_command = \"?nope: M0\"\n",
        Some(5),
        "not a property or a flag",
    );
    at(
        "[templates]\non_circular = \"\"\n",
        Some(5),
        "on_circular is empty",
    );
    // the same template is fine where its words have values
    pkg("[templates]\non_close = \"\"\"\nG0 {X:park}\nM30\n\"\"\"\n");
    pkg("[caps]\narcs = \"none\"\n[templates]\non_circular = \"\"\n");
}

#[test]
fn render_errors_instead_of_silent_gaps() {
    let manual = pkg("[caps]\nspindle = \"manual\"\n");
    let e = manual
        .render(
            &Program {
                meta: Meta::default(),
                events: vec![Event::SpindleOn { rpm: 1000.0 }],
            },
            &ctx(),
        )
        .unwrap_err();
    assert!(e.message.contains("run by hand"), "{e}");
    let e = manual
        .render(
            &Program {
                meta: Meta::default(),
                events: vec![Event::SpindleOff],
            },
            &ctx(),
        )
        .unwrap_err();
    assert!(e.message.contains("run by hand"), "{e}");
    // a stop, a spindle command or a tool changer's change that writes nothing
    for (tpl, ev) in [
        ("?spindle_on: M3 {S}\n?spindle_off: M5", stop("x")),
        ("?stop: M0\n?spindle_off: M5", Event::SpindleOn { rpm: 1.0 }),
        ("?stop: M0\n?spindle_on: M3", Event::SpindleOff),
    ] {
        let p = pkg(&format!(
            "[templates]\non_command = \"\"\"\n{tpl}\n\"\"\"\n"
        ));
        let e = p
            .render(
                &Program {
                    meta: Meta::default(),
                    events: vec![ev.clone()],
                },
                &ctx(),
            )
            .unwrap_err();
        assert!(e.message.contains("writes nothing for it"), "{ev:?}: {e}");
    }
    let atc = pkg("[caps]\ntool_change = \"atc\"\ncomments = \"none\"\n[templates]\non_section_tool = \"(Tool {tool.number})\"\n");
    let e = atc
        .render(
            &Program {
                meta: Meta::default(),
                events: vec![tool(1, "a")],
            },
            &ctx(),
        )
        .unwrap_err();
    assert!(
        e.message.contains("changes the tool") && e.message.contains("on_section_tool"),
        "{e}"
    );
    // a manual change may write nothing: the stop before it told the operator
    assert!(pkg("[caps]\ncomments = \"none\"\n")
        .render(
            &Program {
                meta: Meta::default(),
                events: vec![tool(1, "a")]
            },
            &ctx()
        )
        .unwrap()
        .lines
        .is_empty());
    // a line longer than the controller reads
    let short = pkg("[caps]\nmax_line_len = 12\n");
    let e = short
        .render(
            &Program {
                meta: Meta::default(),
                events: vec![c("a long comment line", CommentKind::Info)],
            },
            &ctx(),
        )
        .unwrap_err();
    assert!(e.message.contains("max_line_len = 12"), "{e}");
}

// ---------- the built-ins: lint ----------

#[test]
fn every_builtin_loads_and_renders_the_test_program() {
    for d in Dialect::ALL {
        let p = builtin(d);
        // loading checked every template against the known words, variables, flags and properties
        let again = Package::load("again", d.source()).unwrap();
        assert_eq!((again.name(), again.caps()), (p.name(), p.caps()));
        assert_eq!(p.name(), d.name());
        assert_eq!(p.file(), format!("builtin:{}/post.toml", d.key()));
        assert!(p.is_builtin() && !again.is_builtin());
        // the well-known properties, with their titles and defaults
        assert_eq!(
            p.properties()
                .iter()
                .map(|q| (q.key.as_str(), q.kind.clone(), q.default.clone()))
                .collect::<Vec<_>>(),
            vec![
                (ARCS, PropKind::Bool, PropValue::Bool(false)),
                (END_CODE, PropKind::Text, PropValue::Text(String::new())),
                (LINE_NUMBERS, PropKind::Bool, PropValue::Bool(false)),
                (START_CODE, PropKind::Text, PropValue::Text(String::new()))
            ],
            "{d:?}"
        );
        assert!(
            p.properties().iter().all(|q| q.title.len() > q.key.len()),
            "{d:?}: titles"
        );
        for units in [Units::Metric, Units::Imperial] {
            let mut prog = test_program(p.caps());
            prog.meta.units = units;
            let r = p
                .render(&prog, &ctx())
                .unwrap_or_else(|e| panic!("{d:?}: {e}"));
            assert!(
                r.notes.is_empty()
                    && r.lines.len() == r.source.len()
                    && r.lines.len() > prog.events.len() / 2,
                "{d:?}"
            );
            assert!(
                r.lines.iter().any(|l| l.starts_with("G3 X")),
                "{d:?}: the arc"
            );
            assert!(
                r.lines.iter().all(|l| l.is_ascii() && !l.trim().is_empty()),
                "{d:?}"
            );
            assert_eq!(
                r.lines.iter().filter(|l| l.starts_with("M0 ")).count(),
                if p.caps().spindle == SpindleCtl::Manual {
                    5
                } else if p.caps().tool_change == ToolChangeMode::Manual {
                    2
                } else {
                    1
                },
                "{d:?}"
            );
        }
    }
}

#[test]
fn the_builtins_capabilities() {
    let caps = |d| builtin(d).caps().clone();
    for d in [Dialect::Grbl, Dialect::GrblHal, Dialect::FluidNc] {
        assert_eq!(caps(d), Caps::default(), "{d:?}");
    }
    // Mach3 / LinuxCNC changes tools itself but numbers them by first use (`tool_numbers = "first_use"` in its manifest)
    assert_eq!(
        caps(Dialect::Mach),
        Caps {
            tool_change: ToolChangeMode::Atc,
            tool_numbers: ToolNumbers::FirstUse,
            wcs_count: 9,
            ..Caps::default()
        }
    );
    assert_eq!(
        caps(Dialect::Marlin),
        Caps {
            spindle: SpindleCtl::Manual,
            dwell: DwellUnit::Milliseconds,
            comments: CommentStyle::Semicolon,
            wcs_count: 1,
            ..Caps::default()
        }
    );
    // the work offset of a project is its machine's post's
    for d in Dialect::ALL {
        for wcs in 0..10u8 {
            let mut p = crate::shapes::blank_project().data;
            p.job.wcs = wcs;
            p.machine = Some(Machine {
                post: Some(d.post_ref()),
                ..Machine::default()
            });
            assert_eq!(builtin(d).caps().wcs_name(wcs), p.wcs_name(), "{d:?} {wcs}");
            assert_eq!(p.wcs_count(), builtin(d).caps().wcs_count as usize);
        }
    }
    assert_eq!(caps(Dialect::Mach).wcs_name(6), "G59.1");
    assert_eq!(caps(Dialect::Grbl).wcs_name(6), "G54");
    assert_eq!(caps(Dialect::Marlin).wcs_name(2), "G54");
}

#[test]
fn a_builtin_is_named_by_its_reference_only() {
    let names: Vec<(&str, &str)> = Dialect::ALL.iter().map(|d| (d.key(), d.name())).collect();
    assert_eq!(
        names,
        [
            ("grbl", "GRBL"),
            ("grblhal", "grblHAL"),
            ("fluidnc", "FluidNC"),
            ("mach", "Mach3 / LinuxCNC"),
            ("marlin", "Marlin (no spindle control)")
        ]
    );
    for d in Dialect::ALL {
        assert_eq!(
            (Dialect::from_ref(&d.post_ref()), Dialect::from_key(d.key())),
            (Some(d), Some(d))
        );
    }
    for v in ["", "mach", "grbl", "builtin:", "builtin:fanuc", "local"] {
        assert_eq!(Dialect::from_ref(v), None, "{v}");
    }
}

// ---------- the TX-35 manifest of the spec ----------

/// The TX-35 manifest as `docs/devlog/post-processors-and-machines/spec.md` shows it.
fn tx35_from_spec() -> String {
    let spec = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/docs/devlog/post-processors-and-machines/spec.md"
    ))
    .unwrap();
    let at = spec
        .find("**The TX-35 manifest as an example**")
        .expect("the spec has the TX-35 example");
    let block = &spec[at..];
    let start = block.find("```").unwrap();
    let body = &block[start..];
    let body = &body[body.find('\n').unwrap() + 1..];
    body[..body.find("```").unwrap()].to_string()
}

#[test]
fn the_tx35_manifest_of_the_spec_is_the_shipped_one() {
    let src = tx35_from_spec();
    let shipped = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/machines/tx35/post.toml"
    ))
    .unwrap();
    assert_eq!(
        src, shipped,
        "the spec's TX-35 manifest and examples/machines/tx35/post.toml differ: keep them the same"
    );
    let p = Package::load("docs/devlog/post-processors-and-machines/spec.md", &src)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (p.name(), p.extension(), p.line_ending()),
        ("TX-35 ATC", "nc", LineEnding::Crlf)
    );
    let c = p.caps();
    assert_eq!(
        (
            c.arcs,
            c.tool_change,
            c.tool_numbers,
            c.length_offset,
            c.spindle,
            c.dwell,
            c.comments
        ),
        (
            ArcSupport::Xy,
            ToolChangeMode::Atc,
            ToolNumbers::Required,
            true,
            SpindleCtl::Controlled,
            DwellUnit::None,
            CommentStyle::None
        )
    );
    assert_eq!(
        p.properties()
            .iter()
            .map(|p| (p.key.as_str(), p.default.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("arcs", PropValue::Bool(true)),
            ("park_z", PropValue::Number(29.52)),
            ("preselect_next_tool", PropValue::Bool(false)),
            ("start_feed", PropValue::Number(5000.0)),
            ("stop_spindle_before_tool_change", PropValue::Bool(true))
        ]
    );
    let t = render_with(&p, &test_program(c)).lines;
    // the VCarve header, then the first tool with no lift before it (no work Z before G43) and no M5 (the spindle has not run)
    assert_eq!(
        &t[..9],
        &[
            "G0 G28 G91 F5000",
            "G54",
            "G17 G80 G49 G0 G40 G90",
            "G53 G0 Z0",
            "G21",
            "M06T1",
            "G43H1",
            "S18000M03",
            "G0X10.000Y-2.500"
        ]
    );
    assert_eq!(t[9], "G0Z5.000", "Z alone after X and Y");
    // the tool change: one M5 (the program's SpindleOff), one spindle start, X and Y, then Z alone
    let i = t.iter().position(|l| l == "M06T2").unwrap();
    assert_eq!(
        &t[i - 1..i + 5],
        &[
            "M5",
            "M06T2",
            "G43H2",
            "S12000M03",
            "G0X40.000Y20.000",
            "G0Z5.000"
        ]
    );
    // padded numbers, modal G1 and F, no comments, no dwell
    for l in [
        "G1Z-1.000F250.0",
        "X20.000F800.0",
        "X30.000Y10.000",
        "G3X20.000Y20.000I-10.000J0.000",
        "G0X0.000Y0.000",
        "M30",
    ] {
        assert!(t.contains(&l.to_string()), "{l} in {t:#?}");
    }
    assert_eq!(
        t.iter().filter(|l| l.ends_with("M03")).count(),
        2,
        "one spindle start per tool"
    );
    assert!(
        t.iter().all(|l| !l.contains('(') && !l.starts_with("G4 ")),
        "{t:#?}"
    );
}

/// The text of whole programs from `toolpath::generate`, dialect by dialect.
#[cfg(test)]
mod generated {
    use crate::model::*;
    use crate::post::Dialect;
    use crate::post::PropValue;
    use crate::toolpath::generate;

    /// The project on a machine with this built-in post.
    fn on(d: &mut ProjectData, post: Dialect) {
        d.machine.get_or_insert_with(Machine::default).post = Some(post.post_ref());
    }
    fn set(d: &mut ProjectData, key: &str, v: PropValue) {
        let m = d.machine.get_or_insert_with(Machine::default);
        crate::machines::set_prop(m, key, v);
    }

    fn drill_project(depth: f64, pass: Option<f64>) -> ProjectData {
        let mut d = crate::shapes::blank_project().data;
        d.loops.clear();
        d.loops
            .push(crate::shapes::new_circle([100.0, 20.0], 1.5, 1));
        d.loops
            .push(crate::shapes::new_circle([10.0, 10.0], 1.5, 1));
        d.loops
            .push(crate::shapes::new_circle([12.0, 30.0], 1.5, 1));
        d.ops.clear();
        let mut p = crate::shapes::default_op_params(&d.tools[0].id);
        p.kind = crate::opkind::OpKind::Drill;
        p.depth = depth;
        p.pass_depth = pass;
        d.ops.push(Operation {
            name: String::new(),
            id: 1,
            p,
        });
        d
    }

    #[test]
    fn line_numbers_are_optional() {
        let mut d = drill_project(3.0, None);
        let plain = generate(&d, Units::Metric).unwrap();
        assert!(!plain.lines[0].starts_with('N') && !plain.numbered);
        set(&mut d, crate::post::LINE_NUMBERS, PropValue::Bool(true));
        let n = generate(&d, Units::Metric).unwrap();
        assert!(n.numbered);
        assert_eq!(n.lines.len(), plain.lines.len());
        assert_eq!(n.lines[0], format!("N10 {}", plain.lines[0]));
        assert!(n.lines[n.lines.len() - 1].starts_with(&format!("N{} M2", n.lines.len() * 10)));
        // same moves and time either way
        assert_eq!(n.moves.len(), plain.moves.len());
        // the setting survives a save and load, with the machine
        let j = serde_json::to_string(&d).unwrap();
        assert!(
            serde_json::from_str::<ProjectData>(&j).unwrap().numbered()
                && j.contains("\"post_props\":{\"line_numbers\":true}"),
            "{j}"
        );
    }

    #[test]
    fn the_machines_own_start_and_end_code_is_added() {
        let mut d = drill_project(3.0, None);
        let plain = generate(&d, Units::Metric).unwrap();
        set(
            &mut d,
            crate::post::START_CODE,
            PropValue::Text("M3 S8000\n\n  G4 P2  \n".into()),
        );
        set(
            &mut d,
            crate::post::END_CODE,
            PropValue::Text("G53 G0 X0 Y200".into()),
        );
        let o = generate(&d, Units::Metric).unwrap();
        assert_eq!(o.lines.len(), plain.lines.len() + 3);
        // after the setup lines, before the first tool; the end block just before the final M2
        let i = o.lines.iter().position(|l| l == "M3 S8000").unwrap();
        assert_eq!(o.lines[i + 1], "G4 P2");
        assert_eq!(&o.lines[..i], &plain.lines[..i]);
        let n = o.lines.len();
        assert_eq!(
            &o.lines[n - 3..],
            &[
                "G0 X0 Y0".to_string(),
                "G53 G0 X0 Y200".to_string(),
                "M2".to_string()
            ][..]
        );
        // the moves and the time do not change, and the notes say so
        assert_eq!(o.moves.len(), plain.moves.len());
        assert!(o
            .notes
            .iter()
            .any(|x| x.contains("2 start lines") && x.contains("1 end line")));
        // line numbers cover them too
        set(&mut d, crate::post::LINE_NUMBERS, PropValue::Bool(true));
        let nn = generate(&d, Units::Metric).unwrap();
        assert!(nn.lines[i].ends_with("M3 S8000") && nn.lines[i].starts_with('N'));
        // an empty box adds nothing
        set(&mut d, crate::post::LINE_NUMBERS, PropValue::Bool(false));
        set(
            &mut d,
            crate::post::START_CODE,
            PropValue::Text("  \n".into()),
        );
        set(
            &mut d,
            crate::post::END_CODE,
            PropValue::Text(String::new()),
        );
        assert_eq!(generate(&d, Units::Metric).unwrap().lines, plain.lines);
        // saved with the machine, as its post's properties
        let j = serde_json::to_string(d.machine.as_ref().unwrap()).unwrap();
        assert!(
            !j.contains("end_code")
                && j.contains("\"start_code\":\"  \\n\"")
                && !j.contains("startCode"),
            "{j}"
        );
    }

    #[test]
    fn mach_dialect_has_its_own_header_tool_changes_and_end() {
        let mut d = drill_project(3.0, None);
        // a second operation with a different tool
        let t2 = d.tools[1].id.clone();
        let mut p = crate::shapes::default_op_params(&t2);
        p.kind = crate::opkind::OpKind::Drill;
        p.depth = 3.0;
        d.ops.push(Operation {
            name: String::new(),
            id: 2,
            p,
        });
        d.loops
            .push(crate::shapes::new_circle([80.0, 40.0], 1.0, 2));
        let grbl = generate(&d, Units::Metric).unwrap();
        assert!(
            grbl.gcode().contains("M0 ; Change tool")
                && grbl.lines.last().unwrap() == "M2"
                && !grbl.gcode().contains("M6")
        );

        on(&mut d, Dialect::Mach);
        let o = generate(&d, Units::Metric).unwrap();
        let g = o.gcode();
        assert!(o.lines[0].contains("Mach3"));
        assert!(g.contains("G21 G90 G17 G94") && g.contains("G40 G49 G80") && g.contains("\nG54"));
        let m6: Vec<&String> = o.lines.iter().filter(|l| l.contains("M6")).collect();
        assert_eq!(m6.len(), 2, "{m6:?}");
        assert!(m6[0].starts_with("T1 M6") && m6[1].starts_with("T2 M6"));
        assert!(m6.iter().all(|l| l.is_ascii()), "{m6:?}");
        assert!(!g.contains("M0"));
        // the spindle starts after the first tool is in
        let (i6, i3) = (
            o.lines.iter().position(|l| l.starts_with("T1")).unwrap(),
            o.lines.iter().position(|l| l.starts_with("M3")).unwrap(),
        );
        assert!(i6 < i3);
        assert_eq!(o.lines.last().unwrap(), "M30");
        // the same moves as the GRBL output
        assert_eq!(o.moves.len(), grbl.moves.len());
        let j = serde_json::to_string(&d).unwrap();
        assert_eq!(
            serde_json::from_str::<ProjectData>(&j).unwrap().post_name(),
            "Mach3 / LinuxCNC"
        );
    }

    #[test]
    fn marlin_output_has_no_spindle_words_and_asks_the_operator() {
        let mut d = drill_project(3.0, None);
        let t2 = d.tools[1].id.clone();
        let mut p = crate::shapes::default_op_params(&t2);
        p.kind = crate::opkind::OpKind::Drill;
        p.depth = 3.0;
        d.ops.push(Operation {
            name: String::new(),
            id: 2,
            p,
        });
        d.loops
            .push(crate::shapes::new_circle([80.0, 40.0], 1.0, 2));
        let grbl = generate(&d, Units::Metric).unwrap();
        on(&mut d, Dialect::Marlin);
        let o = generate(&d, Units::Metric).unwrap();
        assert!(o.lines[0].contains("Marlin"), "{}", o.lines[0]);
        for bad in ["M3", "M5", "M2", "M30", "M6", "G54", "G17", "G94", "G4 "] {
            assert!(
                !o.lines.iter().any(|l| l.contains(bad)),
                "{bad} in {:?}",
                o.lines
                    .iter()
                    .filter(|l| l.contains(bad))
                    .collect::<Vec<_>>()
            );
        }
        assert!(
            o.lines
                .iter()
                .all(|l| l.starts_with("; ") || !(l.contains('(') || l.contains(')'))),
            "a bracket comment is left"
        );
        let stops: Vec<&String> = o.lines.iter().filter(|l| l.starts_with("M0 ")).collect();
        assert!(
            stops.iter().any(|l| l.contains("Start the spindle at")),
            "{stops:?}"
        );
        assert!(
            stops
                .iter()
                .any(|l| l.contains("Stop the spindle and change tool")),
            "{stops:?}"
        );
        assert!(
            stops.last().unwrap().contains("Stop the spindle"),
            "{stops:?}"
        );
        // a message is plain text with no letter touching a number
        assert!(
            stops
                .iter()
                .all(|l| !l.contains(';') && !l.contains("Z0") && l.is_ascii()),
            "{stops:?}"
        );
        // the same moves as GRBL, and the checker and the preview read it without complaint
        assert_eq!(o.moves.len(), grbl.moves.len());
        assert!(
            !o.notes.iter().any(|n| n.contains("spindle")),
            "{:?}",
            o.notes
        );
        let r = crate::replay::replay(&o.lines, &d);
        assert!(r.info.iter().any(|i| matches!(&i.kind, crate::replay::Kind::Stop(m) if m.starts_with("Start the spindle"))));
        assert!(r
            .info
            .iter()
            .any(|i| matches!(&i.kind, crate::replay::Kind::Tool(_))));
        assert_eq!((d.wcs_count(), d.dwell_p_seconds()), (1, 0.001));
        // numbered lines keep working
        set(&mut d, crate::post::LINE_NUMBERS, PropValue::Bool(true));
        let n = generate(&d, Units::Metric).unwrap();
        assert!(n.lines.iter().all(|l| l.starts_with('N')));
        assert_eq!(
            serde_json::from_str::<ProjectData>(&serde_json::to_string(&d).unwrap())
                .unwrap()
                .post_name(),
            "Marlin (no spindle control)"
        );
    }
}

#[test]
fn tool_numbers_default_by_the_tool_change_and_can_be_set() {
    assert_eq!(pkg("").caps.tool_numbers, ToolNumbers::FirstUse);
    assert_eq!(
        pkg("[caps]\ntool_change = \"manual\"").caps.tool_numbers,
        ToolNumbers::FirstUse
    );
    assert_eq!(
        pkg("[caps]\ntool_change = \"atc\"").caps.tool_numbers,
        ToolNumbers::Required
    );
    assert_eq!(
        pkg("[caps]\ntool_change = \"atc\"\ntool_numbers = \"first_use\"")
            .caps
            .tool_numbers,
        ToolNumbers::FirstUse
    );
    assert_eq!(
        pkg("[caps]\ntool_numbers = \"required\"").caps.tool_numbers,
        ToolNumbers::Required
    );
    let e = load_err("[caps]\ntool_numbers = \"rack\"");
    assert_eq!(e.line, Some(5), "{e}");
    assert!(
        e.message.contains("first_use") && e.message.contains("required"),
        "{e}"
    );
    assert_eq!(
        builtin(Dialect::Mach).caps().tool_numbers,
        ToolNumbers::FirstUse
    );
}

#[test]
fn the_read_back_description_comes_from_the_package() {
    use crate::verify::{Comments, Dwell, ReadBack};
    // the built-ins: what verify read before it had a description
    let rb = builtin(Dialect::Grbl).read_back(Units::Metric);
    assert_eq!(rb, ReadBack::default());
    // (Mach3 / LinuxCNC is a tool-changer post: its M6 leaves the tool clear)
    assert_eq!(
        builtin(Dialect::Mach).read_back(Units::Imperial),
        ReadBack {
            decimals: [Some(4); 3],
            ij_decimals: Some(4),
            m6_clears: true,
            ..ReadBack::default()
        }
    );
    assert_eq!(
        builtin(Dialect::Marlin).read_back(Units::Metric),
        ReadBack {
            comments: Comments::Semicolon,
            dwell: Dwell::Milliseconds,
            ..ReadBack::default()
        }
    );
    // a TX-35-style package: modal G1, no comments, no dwell, 3 padded decimals in mm (and in inches: not a length format)
    let tx = pkg("[caps]\ncomments = \"none\"\ndwell = \"none\"\n[format]\nxyz = { decimals = 3, trim = false }\nfine = { decimals = 4 }\n[words]\nX = { format = \"xyz\", modal = true }\nY = { format = \"xyz\", modal = true }\nZ = { format = \"xyz\", modal = true }\nI = { format = \"fine\" }\nJ = { format = \"xyz\" }\n[modal]\nmotion = { codes = [\"G0\", \"G1\", \"G2\", \"G3\"], always = [\"G0\", \"G2\", \"G3\"] }");
    let want = ReadBack {
        comments: Comments::None,
        motion_always: false,
        dwell: Dwell::None,
        decimals: [Some(3); 3],
        ij_decimals: Some(3),
        ..ReadBack::default()
    };
    assert_eq!(tx.read_back(Units::Metric), want);
    assert_eq!(tx.read_back(Units::Imperial), want);
}

// ---------- property values from the machine ----------

#[test]
fn the_machines_property_values_reach_the_templates() {
    let p = pkg("[properties]\nslow = { type = \"bool\", default = false }\npark_z = { type = \"number\", default = 30 }\nmode = { type = \"enum\", default = \"a\", options = [\"a\", \"b\"] }\nlabel = { type = \"text\", default = \"x\" }\n\
                 [templates]\non_open = \"?slow: (slow)\\n?!slow: (fast)\\nG0 Z{prop.park_z} ({prop.mode} {prop.label})\"\n");
    let prog = Program {
        meta: Meta::default(),
        events: vec![Event::Setup],
    };
    assert_eq!(
        render_with(&p, &prog).lines,
        vec!["(fast)", "G0 Z30 (a x)"],
        "the defaults"
    );
    let set = props(&[
        ("slow", PropValue::Bool(true)),
        ("park_z", PropValue::Number(42.5)),
        ("mode", PropValue::Text("b".into())),
        ("label", PropValue::Text("y".into())),
    ]);
    assert_eq!(
        render_props(&p, &prog, &set).lines,
        vec!["(slow)", "G0 Z42.5 (b y)"]
    );
    // a whole number for a number property is that number
    assert_eq!(
        render_props(&p, &prog, &props(&[("park_z", PropValue::Int(12))])).lines[1],
        "G0 Z12 (a x)"
    );
}

#[test]
fn a_wrong_or_unknown_property_value_names_the_machine_the_property_and_what_it_must_be() {
    let p = pkg("[properties]\nslow = { type = \"bool\", default = false }\nn = { type = \"int\", default = 1 }\nmode = { type = \"enum\", default = \"a\", options = [\"a\", \"b\"] }\n");
    let prog = Program {
        meta: Meta::default(),
        events: vec![Event::Setup],
    };
    let m = Machine {
        name: "Shop router".into(),
        ..Machine::default()
    };
    let err = |kv: &[(&str, PropValue)]| {
        let pr = props(kv);
        p.render(
            &prog,
            &PostCtx {
                machine: &m,
                props: &pr,
                safe_z: 5.0,
            },
        )
        .unwrap_err()
        .to_string()
    };
    let e = err(&[("slow", PropValue::Text("yes".into()))]);
    assert_eq!(e, "t.toml: machine \"Shop router\": its post property `slow` is \"yes\" (a text), but the post \"T\" wants true or false");
    assert!(err(&[("n", PropValue::Number(1.5))])
        .contains("`n` is 1.5 (a number), but the post \"T\" wants a whole number"));
    assert!(err(&[("mode", PropValue::Text("c".into()))])
        .contains("`mode` is \"c\" (a text), but the post \"T\" wants one of \"a\", \"b\""));
    // an unknown name is an error, not a value left at its default: a mistyped name would otherwise leave a setting off
    let e = err(&[("slwo", PropValue::Bool(true))]);
    assert!(e.contains("machine \"Shop router\": its post property `slwo` is not a property of the post \"T\" (its properties: mode, n, slow)"), "{e}");
    let e = builtin(Dialect::Grbl)
        .render(
            &prog,
            &PostCtx {
                machine: &m,
                props: &props(&[("numbered", PropValue::Bool(true))]),
                safe_z: 5.0,
            },
        )
        .unwrap_err();
    assert!(e.message.contains("`numbered` is not a property of the post \"GRBL\" (its properties: arcs, end_code, line_numbers, start_code)"), "{e}");
}

#[test]
fn a_property_a_template_writes_in_a_line_must_be_one_line() {
    let p = pkg("[properties]\nnote = { type = \"text\", default = \"\" }\nstart_code = { type = \"text\", default = \"\" }\n[templates]\non_open = \"({prop.note})\"\n");
    let prog = Program {
        meta: Meta {
            start_at: 1,
            ..Meta::default()
        },
        events: vec![Event::Setup, rapid(None, None, Some(5.0))],
    };
    let e = p
        .render(
            &prog,
            &PostCtx {
                machine: &MACHINE,
                props: &props(&[("note", PropValue::Text("a\nb".into()))]),
                safe_z: 5.0,
            },
        )
        .unwrap_err();
    assert!(
        e.message.contains("`note` has more than one line") && e.message.contains("{prop.note}"),
        "{e}"
    );
    // the machine's start code is lines by nature: the engine puts each in, the template does not write it
    let r = render_props(
        &p,
        &prog,
        &props(&[("start_code", PropValue::Text("M8\nG4 P1".into()))]),
    );
    assert_eq!(r.lines, vec!["()", "M8", "G4 P1", "G0 Z5"]);
}

#[test]
fn inline_property_defaults_cannot_hide_extra_commands_in_comments() {
    for (kind, options) in [("text", ""), ("enum", ", options = [\"hello\\nG0 X999\"]")] {
        let p = pkg(&format!("[caps]\ncomments = \"semicolon\"\n[properties]\nnote = {{ type = \"{kind}\", default = \"hello\\nG0 X999\"{options} }}\n[templates]\non_open = \"({{prop.note}})\"\n"));
        let e = p
            .render(
                &Program {
                    events: vec![Event::Setup],
                    ..Default::default()
                },
                &ctx(),
            )
            .unwrap_err();
        assert!(
            e.message.contains("`note` has more than one line"),
            "{kind}: {e}"
        );
    }
    // A default intended for separate start-code lines is still valid when no template interpolates it.
    let p = pkg("[properties]\nstart_code = { type = \"text\", default = \"M8\\nG4 P1\" }\n");
    let r = render_with(
        &p,
        &Program {
            events: vec![Event::Setup],
            ..Default::default()
        },
    );
    assert!(r.lines.contains(&"M8".to_string()) && r.lines.contains(&"G4 P1".to_string()));
}

#[test]
fn extensions_are_portable_file_suffixes() {
    for extension in [
        "../tap", "a/b", "a\\b", "C:tap", ".tap", "nc.", "a\nb", "a\0b",
    ] {
        let src = format!(
            "[post]\nformat_version = 1\nname = \"T\"\nextension = {}\n",
            serde_json::to_string(extension).unwrap()
        );
        let e = Package::load("bad-extension.toml", &src).unwrap_err();
        assert_eq!(e.line, Some(4), "{extension:?}: {e}");
        assert!(
            e.message.contains("extension must be a file suffix"),
            "{extension:?}: {e}"
        );
    }
    for extension in ["", "nc", "tap", "NC", "g-code_1", "nc.txt"] {
        let p = Package::load(
            "ok.toml",
            &format!("[post]\nformat_version = 1\nname = \"T\"\nextension = \"{extension}\"\n"),
        )
        .unwrap();
        assert_eq!(p.extension(), extension);
    }
}

#[test]
fn the_names_putiacnc_reads_must_have_their_type() {
    for (key, bad) in [
        (LINE_NUMBERS, "text"),
        (ARCS, "int"),
        (START_CODE, "bool"),
        (END_CODE, "number"),
        (STOP_SPINDLE_BEFORE_TOOL_CHANGE, "text"),
    ] {
        let default = match bad {
            "text" => "\"x\"",
            "int" | "number" => "1",
            _ => "true",
        };
        let e = load_err(&format!(
            "[properties]\n{key} = {{ type = \"{bad}\", default = {default} }}\n"
        ));
        assert_eq!(e.line, Some(5), "{key}");
        assert!(
            e.message.contains(&format!(
                "property `{key}`: PutiaCNC reads this name itself"
            )),
            "{e}"
        );
    }
}

#[test]
fn a_dwell_the_controller_cannot_do_is_left_out_with_a_note() {
    let prog = Program {
        meta: Meta::default(),
        events: vec![
            Event::Dwell {
                seconds: 0.5,
                why: DwellWhy::Requested,
            },
            rapid(None, None, Some(5.0)),
            Event::Dwell {
                seconds: 0.25,
                why: DwellWhy::Requested,
            },
        ],
    };
    let r = render_with(&pkg("[caps]\ndwell = \"none\"\n"), &prog);
    assert_eq!(r.lines, vec!["G0 Z5"]);
    assert_eq!(r.notes, vec!["This post cannot dwell (caps.dwell = \"none\"): 2 requested pauses (G4) were left out.".to_string()]);
    // a post that dwells: no note; arcs fitted around a dwell do not count it twice
    assert!(render_with(&pkg(""), &prog).notes.is_empty());
    let (mut c, first) = circle_program();
    c.events.insert(
        first + 20,
        Event::Dwell {
            seconds: 0.5,
            why: DwellWhy::Requested,
        },
    );
    let r = render_props(
        &pkg(&format!("[caps]\ndwell = \"none\"\n{MACHINE_PROPS}")),
        &c,
        &props(&[(ARCS, PropValue::Bool(true))]),
    );
    assert_eq!(
        r.notes,
        vec![
            "This post cannot dwell (caps.dwell = \"none\"): 1 requested pause (G4) was left out."
                .to_string()
        ]
    );
}

// ---------- the fitter's position comes from the program ----------

/// After a stop whose message has X and Y words, a circle of cuts that starts where the tool already is (no XY move in between): the
/// fitter starts from the program's position, not from "X10 Y2" in the stop's text. The golden case
/// `arc-start-after-stop` shows the same through the generator.
#[test]
fn the_fitter_takes_no_position_from_the_text_of_a_stop_or_a_tool_line() {
    let (base, first) = circle_program();
    // the circle starts at (40, 20), where the rapid before the plunge put the tool; put a stop with X/Y words after the plunge
    let mut p = base.clone();
    p.events.insert(first, stop("move X10 Y2 away"));
    let on = props(&[(ARCS, PropValue::Bool(true))]);
    for d in [Dialect::Grbl, Dialect::Mach] {
        let r = render_props(builtin(d), &p, &on);
        // the same arcs as without the stop: the run starts at (40, 20)
        let arcs = |r: &Rendered| {
            r.lines
                .iter()
                .filter(|l| l.starts_with("G2 ") || l.starts_with("G3 "))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(
            arcs(&r),
            arcs(&render_props(builtin(d), &base, &on)),
            "{d:?}"
        );
        assert!(
            r.lines.iter().any(|l| l.contains("X10 Y2")),
            "{d:?}: the message is in the text, and not read as the position"
        );
    }
    // a Mach3 tool line with X and Y words in the tool's name: no position either
    let mut t = base.clone();
    t.events.insert(first, tool(1, "X5 Y-3 cutter"));
    let r = render_props(builtin(Dialect::Mach), &t, &on);
    assert!(r
        .lines
        .contains(&"T1 M6 (Tool 1: X5 Y-3 cutter)".to_string()));
    assert_eq!(
        r.arcs,
        render_props(builtin(Dialect::Mach), &base, &on).arcs
    );
}

/// A trochoidal range that starts with its cuts: the fitter knows where the tool is from the moves before the range, so the first
/// cut can start an arc.
#[test]
fn a_range_starts_from_where_the_program_has_the_tool() {
    let (mut p, first) = circle_program();
    p.meta.troch = vec![(first, first + 48)];
    let r = render(Dialect::Grbl, &p);
    let i = r.lines.iter().position(|l| l == "G1 Z-1 F200").unwrap();
    assert!(
        r.lines[i + 1].starts_with("G3 ") && r.lines[i + 1].ends_with(" F800"),
        "the first cut starts the first arc: {:?}",
        &r.lines[i..i + 3]
    );
    assert_eq!(r.source[i + 1], Some(first));
    // the same arcs as a range that starts before the rapid to the circle
    let mut q = p.clone();
    q.meta.troch = vec![(first - 2, first + 48)];
    assert_eq!(render(Dialect::Grbl, &q).lines, r.lines);
}

// ---------- script handlers ----------

fn scripted(manifest: &str, script: &str) -> Package {
    Package::load_with_script("shop/post.toml", manifest, Some(("shop/post.rhai", script))).unwrap()
}

#[test]
fn script_handlers_use_the_engine_formatter_and_source_map() {
    let manifest = format!(
        r#"[post]
format_version = 1
name = "Scripted"
line_ending = "crlf"
{MACHINE_PROPS}
[templates]
on_linear = "G1 {{X}} {{Y}} {{Z}} {{F}} (template linear)"
[format]
xyz = {{ decimals = 3, length = true, trim = false }}
[words]
X = {{ modal = true }}
Y = {{ modal = true }}
Z = {{ modal = true }}
F = {{ modal = true }}
[modal]
motion = {{ codes = ["G0", "G1", "G2", "G3"], always = [] }}
"#
    );
    let p = scripted(
        &manifest,
        r#"
fn on_linear(e, ctx) {
    if ctx.units != "G21" || ctx.wcs != "G54" || ctx.safe_z != 5.0 { error("bad context"); }
    if e.x_given && e.x == 1.0 {
        comment("first (linear)");
        warning("first cut");
    }
    block("{G}{X}{Y}{Z}{F}");
}
"#,
    );
    let prog = Program {
        meta: Meta {
            start_at: 1,
            ..Meta::default()
        },
        events: vec![
            Event::Setup,
            rapid(Some(0.0), Some(2.0), Some(5.0)),
            feed(Some(1.0), None, None, Some(800.0)),
            feed(Some(2.0), None, None, None),
            stop("touch off"),
            feed(Some(3.0), None, None, None),
            Event::ProgramEnd {
                park: Some(Xyz::new(Some(0.0), Some(0.0), None)),
            },
        ],
    };
    let r = render_props(
        &p,
        &prog,
        &props(&[
            (LINE_NUMBERS, PropValue::Bool(true)),
            (START_CODE, PropValue::Text("M8".into())),
            (END_CODE, PropValue::Text("M9".into())),
        ]),
    );
    assert_eq!(
        r.lines,
        [
            "N10 G21 G90 G17 G54",
            "N20 M8",
            "N30 G0 X0.000 Y2.000 Z5.000",
            "N40 (first -linear-)",
            "N50 G1X1.000F800",
            "N60 X2.000",
            "N70 M0 (touch off)",
            "N80 G1X3.000Y2.000F800",
            "N90 G0 X0.000 Y0.000",
            "N100 M9",
            "N110 M30",
        ]
    );
    assert_eq!(
        r.source,
        [
            Some(0),
            None,
            Some(1),
            Some(2),
            Some(2),
            Some(3),
            Some(4),
            Some(5),
            Some(6),
            None,
            Some(6)
        ]
    );
    assert_eq!(r.line_ending, LineEnding::Crlf);
    assert_eq!(r.notes, ["first cut"]);
}

#[test]
fn script_tool_context_exposes_typed_properties_and_validated_tool_numbers() {
    let manifest = r#"[post]
format_version = 1
name = "Scripted ATC"
[caps]
tool_change = "atc"
length_offset = true
[properties]
preselect = { type = "bool", default = true }
slot_limit = { type = "number", default = 99 }
controller = { type = "enum", options = ["atc", "manual"], default = "atc" }
"#;
    let p = scripted(
        manifest,
        r#"
fn on_section_tool(e, ctx) {
    if ctx.props.controller != "atc" || e.tool.number > ctx.props.slot_limit { error("unexpected tool"); }
    if e.flags.first && e.rpm == 18000.0 { comment(e.tool.name); }
    block("M06T{tool.number}");
    if ctx.props.preselect && e.flags.has_next && e.next_tool.number == 2 { block("T{next_tool.number}"); }
    if !e.flags.has_next && e.next_tool != () { error("unexpected next tool"); }
    block("G43H{tool.offset}");
}
"#,
    );
    let prog = test_program(p.caps());
    let r = render_with(&p, &prog);
    let i = r.lines.iter().position(|l| l == "M06T1").unwrap();
    assert_eq!(
        r.lines[i - 1..=i + 3],
        [
            "(1/8in flat -end- mill)",
            "M06T1",
            "T2",
            "G43H1",
            "M3 S18000"
        ]
    );
    assert!(r.source[i - 1..=i + 2].iter().all(|s| *s == r.source[i]));
    let i = r.lines.iter().position(|l| l == "M06T2").unwrap();
    assert_eq!(r.lines[i..=i + 2], ["M06T2", "G43H2", "M3 S12000"]);
    let r = render_props(
        &p,
        &prog,
        &props(&[
            ("preselect", PropValue::Bool(false)),
            ("slot_limit", PropValue::Int(2)),
        ]),
    );
    assert!(!r.lines.iter().any(|l| l == "T2"));

    for (key, value) in [
        ("preselect", PropValue::Text("no".into())),
        ("typo", PropValue::Bool(true)),
    ] {
        let err = p
            .render(
                &prog,
                &PostCtx {
                    props: &props(&[(key, value)]),
                    ..ctx()
                },
            )
            .unwrap_err();
        assert_eq!(err.file, "shop/post.toml");
        assert!(err.message.contains(key), "{err}");
    }
}

#[test]
fn scripted_arcs_keep_the_first_source_event_and_non_motion_handlers_run_once() {
    let manifest = r#"[post]
format_version = 1
name = "Scripted arcs"
[properties]
arcs = { type = "bool", default = true }
[templates]
on_circular = ""
"#;
    let p = scripted(
        manifest,
        r#"
fn on_circular(e, ctx) {
    if e.clockwise || !e.x_given || !e.y_given || e.z_given || e.i == () || e.j == () { error("bad arc"); }
    block("{G} {X} {Y} {Z} {I} {J} {F}");
    comment("scripted arc");
}
fn on_comment(e, ctx) {
    if e.flags.pass && e.text == "boundary" { warning("arc boundary"); }
}
"#,
    );
    let (mut prog, first) = circle_program();
    let boundary = first + 12;
    prog.events
        .insert(boundary, c("boundary", CommentKind::Pass));
    let r = render_with(&p, &prog);
    assert_eq!(r.notes, ["arc boundary"]);
    assert_eq!(r.lines.len(), r.source.len());
    let written_arcs: Vec<_> = r
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("G3 "))
        .collect();
    assert!(
        written_arcs.len() >= 2 && written_arcs.len() == r.arcs,
        "{:?}",
        r.lines
    );
    assert_eq!(r.source[written_arcs[0].0], Some(first));
    assert_eq!(r.source[written_arcs[1].0], Some(boundary + 1));
    for (i, _) in written_arcs {
        assert_eq!(r.lines[i + 1], "(scripted arc)");
        assert_eq!(r.source[i + 1], r.source[i]);
    }
}

#[test]
fn remaining_script_handlers_get_their_event_data() {
    let p = scripted(
        Dialect::Grbl.source(),
        r#"
fn on_open(e, ctx) { block("{units} G90 {wcs}"); }
fn on_section(e, ctx) { comment("start " + e.section.name); }
fn on_section_end(e, ctx) { comment("end " + e.section.name); }
fn on_rapid(e, ctx) {
    if e.z_given && e.z == ctx.safe_z { comment("safe height"); }
    block("{G} {X} {Y} {Z}");
}
fn on_dwell(e, ctx) {
    if e.flags.requested && e.dwell < 1.0 { comment("short dwell"); }
    block("G4 {P}");
}
fn on_command(e, ctx) {
    if e.flags.spindle_on && e.rpm > 0.0 { block("{S}M03"); }
    if e.flags.spindle_off { block("M5"); }
    if e.flags.stop && e.message != () { block("M0 ({message|comment})"); }
}
fn on_close(e, ctx) {
    if e.park.x == 0.0 && e.park.y == 0.0 && e.park.z == () { block("G0 {X:park} {Y:park}"); }
    block("M30");
}
"#,
    );
    let r = render_with(&p, &test_program(p.caps()));
    for line in [
        "G21 G90 G54",
        "(start outside)",
        "(end outside)",
        "(safe height)",
        "(short dwell)",
        "S18000M03",
        "M5",
        "G0 X0 Y0",
        "M30",
    ] {
        assert!(r.lines.iter().any(|l| l == line), "{line}: {:?}", r.lines);
    }
    assert!(r.lines.iter().any(|l| l.starts_with("M0 (Change tool")));
}

#[test]
fn script_failures_identify_the_file_line_and_handler() {
    for (src, line, problem) in [
        ("fn on_open(e, ctx) {\nblock(\"G21\");\nerror(\"machine refused\");\n}", 3, "machine refused"),
        ("fn helper() {\nblock(\"{F}\");\n}\nfn on_open(e, ctx) { helper(); }", 2, "{F}"),
        ("fn on_open(e, ctx) {\nblock(\"G21\\nG90\");\n}", 2, "single line"),
        ("fn on_open(e, ctx) {\nfor i in 0..65 { comment(\"too many\"); }\n}", 2, "64 output requests"),
        ("fn on_open(e, ctx) {\nloop {}\n}", 1, "Too many operations"),
        ("fn on_open(e, ctx) {\nlet msg = \"x\";\nfor i in 0..13 { msg += msg; }\ncomment(msg);\n}", 4, "4096 bytes"),
    ] {
        let p = scripted(Dialect::Grbl.source(), src);
        let err = p.render(&test_program(p.caps()), &ctx()).unwrap_err();
        assert_eq!(err.file, "shop/post.rhai");
        assert_eq!(err.line, Some(line), "{err}");
        assert!(err.message.contains("on_open") && err.message.contains(problem), "{err}");
    }
}

#[test]
fn script_blocks_validate_formatted_output_and_essential_commands() {
    let p = scripted(
        Dialect::Grbl.source(),
        r#"fn on_open(e, ctx) { block("{prop.start_code|comment}"); }"#,
    );
    let prog = test_program(p.caps());
    let err = p
        .render(
            &prog,
            &PostCtx {
                props: &props(&[(START_CODE, PropValue::Text("G90\nM0".into()))]),
                ..ctx()
            },
        )
        .unwrap_err();
    assert_eq!(err.file, "shop/post.rhai");
    assert!(
        err.message.contains("start_code") && err.message.contains("one line"),
        "{err}"
    );
    let p = scripted(
        Dialect::Grbl.source(),
        r#"fn on_open(e, ctx) { block("({prop.start_code})"); }"#,
    );
    let err = p
        .render(
            &prog,
            &PostCtx {
                props: &props(&[(START_CODE, PropValue::Text("a".repeat(4096)))]),
                ..ctx()
            },
        )
        .unwrap_err();
    assert_eq!(err.file, "shop/post.rhai");
    assert!(err.message.contains("4096 bytes"), "{err}");

    let p = scripted(
        Dialect::Grbl.source(),
        r#"fn on_command(e, ctx) { comment("command went missing"); }"#,
    );
    let err = p.render(&prog, &ctx()).unwrap_err();
    assert_eq!(err.file, "shop/post.rhai");
    assert!(
        err.message
            .contains("on_command ?spindle_on writes no command"),
        "{err}"
    );
}

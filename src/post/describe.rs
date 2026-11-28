//! What a post means for the person, in words (phase 4c): its capabilities in one line for the machine manager ([`caps_summary`]), and
//! what to know before saving a program written with it, for the export window ([`export_info`]).
use super::{ArcSupport, CommentStyle, DwellUnit, LineEnding, Package, Post, SpindleCtl, ToolChangeMode};
use crate::i18n::{tr, tr_f};
use crate::model::ProjectData;
use crate::program::{Event, NumberFrom};
use crate::toolpath::Output;

/// "CRLF" or "LF".
pub fn line_ending_name(e: LineEnding) -> &'static str { match e { LineEnding::Lf => "LF", LineEnding::Crlf => "CRLF" } }

/// The capabilities of a post in one line, as the machine manager shows them: how tools change (`ATC`, with `G43 H` when the post writes
/// length offsets), a spindle run by hand, the arcs, a dwell that is not in seconds, no comments, the units it writes and its files.
/// E.g. "ATC, G43 H, XY arcs, no dwell, no comments, mm, CRLF .nc" for the TX-35.
pub fn caps_summary(p: &Package) -> String {
    let c = p.caps();
    let mut parts: Vec<String> = vec![match c.tool_change { ToolChangeMode::Atc => tr("ATC").into(), ToolChangeMode::Manual => tr("manual tool change").into() }];
    if c.length_offset { parts.push("G43 H".into()); }
    if c.spindle == SpindleCtl::Manual { parts.push(tr("spindle by hand").into()); }
    parts.push(match c.arcs { ArcSupport::Xy => tr("XY arcs").into(), ArcSupport::Helical => tr("helical arcs").into(), ArcSupport::None => tr("no arcs").into() });
    match c.dwell { DwellUnit::Milliseconds => parts.push(tr("G4 in ms").into()), DwellUnit::None => parts.push(tr("no dwell").into()), DwellUnit::Seconds => {} }
    if c.comments == CommentStyle::None { parts.push(tr("no comments").into()); }
    parts.push(if p.writes_inches() { tr("mm and inches").into() } else { "mm".into() });
    let ext = if p.extension().is_empty() { tr("no extension").to_string() } else { format!(".{}", p.extension()) };
    parts.push(format!("{} {ext}", line_ending_name(p.line_ending())));
    parts.join(", ")
}

/// What the export window shows about the post before the file is saved.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportInfo {
    pub post_name: String,
    /// The file extension without the dot ("" = none).
    pub extension: String,
    pub line_ending: LineEnding,
    /// What to know or check before running the program, one sentence each.
    pub warnings: Vec<String>,
}

/// The tool numbers (and length offsets, when the post writes them) a program changes to, in order, each once: what the G-code writes.
fn slots(outs: &[&Output], with_h: bool) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for o in outs {
        for e in &o.program.events {
            if let Event::ToolChange { tool } = e {
                let s = if with_h { format!("T{}/H{}", tool.number, tool.offset()) } else { format!("T{}", tool.number) };
                if !v.contains(&s) { v.push(s); }
            }
        }
    }
    v
}

/// What the export window says about the project's post before saving: its name, extension and line ending, and the warnings its
/// capabilities call for (no arcs; a tool changer: check the rack and the measured offsets, with the slots the program uses; a spindle run
/// by hand; no comments), and, for a tool changer whose tools are numbered by first use, that a split export numbers each file on its own.
/// `outs`: the main program and the plug pieces' (as they are exported); `split`: the program is written as several files.
pub fn export_info(data: &ProjectData, outs: &[&Output], split: bool) -> Result<ExportInfo, String> {
    let post = super::for_machine(&data.machine_or_default())?;
    let c = post.caps();
    let mut warnings: Vec<String> = vec![];
    if c.arcs == ArcSupport::None { warnings.push(tr("This post has no arcs: circles and rounded corners are written as short straight moves.").into()); }
    if c.tool_change == ToolChangeMode::Atc {
        let s = slots(outs, c.length_offset);
        let what = if c.length_offset { tr("slots and measured length offsets") } else { tr("slots") };
        warnings.push(if s.is_empty() { tr_f("Tool changer: check the tool rack's {what} on the machine before you run it.", &[("what", &what)]) }
                      else { tr_f("Tool changer: check the tool rack's {what} on the machine before you run it: {slots}.", &[("what", &what), ("slots", &s.join(", "))]) });
        // split files are generated one by one, so a tool numbered by first use can get another number in each file (phase 3)
        let first_use = outs.iter().any(|o| o.program.events.iter().any(|e| matches!(e, Event::ToolChange { tool } if tool.from == NumberFrom::FirstUse)));
        if split && first_use {
            warnings.push(tr("Some tools have no rack slot and are numbered by first use, and each file is numbered on its own: a tool can have another number in each file. Give them slots in the tool rack to keep one number.").into());
        }
    }
    if c.spindle == SpindleCtl::Manual { warnings.push(tr("This post does not run the spindle: the program stops for you to start and stop it.").into()); }
    if c.comments == CommentStyle::None { warnings.push(tr("This post writes no comments: the file has no summary at the top, and a pause shows no message on the controller.").into()); }
    Ok(ExportInfo { post_name: post.name().to_string(), extension: post.extension().to_string(), line_ending: post.line_ending(), warnings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Units;
    use crate::post::{builtin, Dialect};
    use std::path::Path;

    fn root() -> &'static Path { Path::new(env!("CARGO_MANIFEST_DIR")) }
    fn tx35() -> Package { Package::load("tx35/post.toml", &std::fs::read_to_string(root().join("examples/machines/tx35/post.toml")).unwrap()).unwrap() }
    fn project(rel: &str) -> ProjectData { crate::load_project(&std::fs::read_to_string(root().join(rel)).unwrap()).unwrap().data }

    #[test]
    fn the_capabilities_in_one_line() {
        assert_eq!(caps_summary(builtin(Dialect::Grbl)), "manual tool change, XY arcs, mm and inches, LF .nc");
        assert_eq!(caps_summary(builtin(Dialect::GrblHal)), "manual tool change, XY arcs, mm and inches, LF .nc");
        assert_eq!(caps_summary(builtin(Dialect::FluidNc)), "manual tool change, XY arcs, mm and inches, LF .nc");
        assert_eq!(caps_summary(builtin(Dialect::Mach)), "ATC, XY arcs, mm and inches, LF .nc");
        assert_eq!(caps_summary(builtin(Dialect::Marlin)), "manual tool change, spindle by hand, XY arcs, G4 in ms, mm and inches, LF .nc");
        assert_eq!(caps_summary(&tx35()), "ATC, G43 H, XY arcs, no dwell, no comments, mm, CRLF .nc");
        let src = Dialect::Grbl.source().replace("arcs = \"xy\"", "arcs = \"none\"").replace("extension = \"nc\"", "extension = \"\"");
        assert_eq!(caps_summary(&Package::load("p", &src).unwrap()), "manual tool change, no arcs, mm, LF no extension");
    }

    #[test]
    fn the_export_window_warns_about_what_the_post_cannot_do() {
        // the TX-35: the slots and offsets the G-code writes, no comments
        let d = project("tests/data/tx35_two_tools.project.json");
        let parts = crate::pieces::generate_parts(&d, Units::Metric).unwrap();
        let i = export_info(&d, &[&parts[0].out], false).unwrap();
        assert_eq!((i.post_name.as_str(), i.extension.as_str(), i.line_ending), ("TX-35 ATC", "nc", LineEnding::Crlf));
        assert!(i.warnings.iter().any(|w| w.contains("measured length offsets") && w.ends_with(": T11/H11, T10/H10.")), "{:?}", i.warnings);
        assert!(i.warnings.iter().any(|w| w.contains("no comments")), "{:?}", i.warnings);
        assert_eq!(i.warnings.len(), 2, "{:?}", i.warnings);
        // rack slots are the same in every file: no note about numbers per file
        assert_eq!(export_info(&d, &[&parts[0].out], true).unwrap().warnings.len(), 2);
        // a GRBL job: nothing to warn about
        let g = project("tests/data/two_ops_toolchange.project.json");
        let out = crate::generate(&g, Units::Metric).unwrap();
        let i = export_info(&g, &[&out], true).unwrap();
        assert_eq!((i.post_name.as_str(), i.line_ending, i.warnings.len()), ("GRBL", LineEnding::Lf, 0), "{:?}", i.warnings);
        // Mach3 numbered by first use: the slots (no H), and in a split export the numbers per file
        let mut m = project("tests/data/rack_two_tools.project.json");
        m.machine.as_mut().unwrap().tool_table.clear();
        let out = crate::generate(&m, Units::Metric).unwrap();
        let one = export_info(&m, &[&out], false).unwrap();
        assert!(one.warnings.iter().any(|w| w.ends_with("slots on the machine before you run it: T1, T2.")), "{:?}", one.warnings);
        assert_eq!(one.warnings.len(), 1);
        let split = export_info(&m, &[&out], true).unwrap();
        assert!(split.warnings.iter().any(|w| w.contains("numbered by first use")), "{:?}", split.warnings);
        // Marlin runs no spindle; a post with no arcs says so
        let mut mar = g.clone();
        mar.machine.as_mut().unwrap().post = Some("builtin:marlin".into());
        let out = crate::generate(&mar, Units::Metric).unwrap();
        assert!(export_info(&mar, &[&out], false).unwrap().warnings.iter().any(|w| w.contains("does not run the spindle")));
        let mut none = g.clone();
        let src = Dialect::Grbl.source().replace("arcs = \"xy\"", "arcs = \"none\"");
        let mm = none.machine.as_mut().unwrap();
        mm.post = Some("local".into());
        mm.post_package = Some(crate::model::PostPackage::new("machines/x", [("post.toml".to_string(), src)].into()));
        let out = crate::generate(&none, Units::Metric).unwrap();
        assert!(export_info(&none, &[&out], false).unwrap().warnings.iter().any(|w| w.contains("no arcs")));
        // a post that does not load: the reason, as the export gives it
        none.machine.as_mut().unwrap().post_package = None;
        assert!(export_info(&none, &[&out], false).unwrap_err().contains("carries no copy"));
    }
}

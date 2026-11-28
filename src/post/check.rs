//! `putia-gcode --check-post`: lints a post package and renders the fixed test program with it (`post::test_program`), for the
//! machine manager's "Test post" (phase 4c) and for a post library's CI.
use super::machine::{load_package, MachinePost, MANIFEST};
use super::{builtin, test_program, Dialect, Package, Post, PostCtx};
use crate::model::{Machine, PostPackage, Units};
use std::collections::BTreeMap;
use std::path::Path;

/// What a check found: the package loads and writes the test program.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckReport {
    /// What was checked, the capabilities and the properties with their values, one per line.
    pub summary: Vec<String>,
    /// Notes the post raised for the test program (and about the folder).
    pub notes: Vec<String>,
    /// The test program as the post writes it.
    pub program: Vec<String>,
}

/// Checks a post: `target` is `builtin:<name>`, a machine folder (its `machine.json` and its own post, or the built-in it names, with
/// the machine's property values), a folder holding `post.toml`, or the path of a manifest. Renders the test program in `units`.
/// The error is what does not load or render, with the file, the line and the fix.
pub fn check_post(target: &str, units: Units) -> Result<CheckReport, String> {
    let mut summary = vec![];
    let mut notes = vec![];
    let mut machine = Machine::default();
    let post: MachinePost = if let Some(key) = target.strip_prefix("builtin:") {
        let d = Dialect::from_key(key).ok_or_else(|| format!("no built-in post `{key}`: the built-ins are {}", Dialect::ALL.map(|d| d.key()).join(", ")))?;
        MachinePost::Builtin(builtin(d))
    } else {
        let p = Path::new(target);
        if p.is_dir() && p.join(crate::machines::MACHINE_JSON).is_file() {
            let (m, n) = crate::machines::read_folder(p, target)?;
            notes.extend(n);
            let post = super::for_machine(&m)?;
            summary.push(format!("machine \"{}\" ({target}): post {}", m.name, m.post.as_deref().unwrap_or("builtin:grbl")));
            machine = m;
            post
        } else if p.is_dir() {
            let src = std::fs::read_to_string(p.join(MANIFEST)).map_err(|e| format!("{}: {e}", p.join(MANIFEST).display()))?;
            let pkg = PostPackage::new(target, BTreeMap::from([(MANIFEST.to_string(), src)]));
            MachinePost::Local(load_package(&pkg).map_err(|e| e.to_string())?)
        } else {
            let src = std::fs::read_to_string(p).map_err(|e| format!("Cannot read {target}: {e}"))?;
            MachinePost::Local(std::sync::Arc::new(Package::load(target, &src).map_err(|e| e.to_string())?))
        }
    };
    let c = post.caps();
    summary.push(format!("{}: arcs {:?} (at most {} degrees), tool change {:?}{}, tool numbers {:?}, spindle {:?}, dwell {:?}, comments {:?}, {} work offsets, .{} files, {:?} line endings",
        post.name(), c.arcs, c.max_arc_sweep, c.tool_change, if c.length_offset { " with G43 H" } else { "" }, c.tool_numbers, c.spindle, c.dwell, c.comments, c.wcs_count, post.extension(), post.line_ending()));
    for p in post.properties() {
        let set = machine.post_props.get(&p.key).map(|v| format!(", the machine's: {v}")).unwrap_or_default();
        summary.push(format!("property {} = {}{set} ({})", p.key, p.default, p.title));
    }
    if units == Units::Imperial && !post.writes_inches() { return Err(super::inch_refused(&*post, &machine)); }
    let mut prog = test_program(c);
    prog.meta.units = units;
    let r = post.render(&prog, &PostCtx { machine: &machine, props: &machine.post_props, safe_z: 5.0 }).map_err(|e| e.to_string())?;
    notes.extend(r.notes);
    Ok(CheckReport { summary, notes, program: r.lines })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_checks_out() {
        for d in Dialect::ALL {
            let r = check_post(&d.post_ref(), Units::Metric).unwrap();
            assert!(r.summary[0].starts_with(builtin(d).name()), "{:?}", r.summary);
            assert!(r.summary.iter().any(|l| l.starts_with("property line_numbers = false")), "{:?}", r.summary);
            assert!(r.program.iter().any(|l| l.starts_with("G3 ")), "{d:?}: the arc");
            assert!(check_post(&d.post_ref(), Units::Imperial).unwrap().program.iter().any(|l| l.starts_with("G20")));
        }
        assert!(check_post("builtin:fanuc", Units::Metric).unwrap_err().contains("grbl, grblhal, fluidnc, mach, marlin"));
    }
}

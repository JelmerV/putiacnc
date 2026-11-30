//! Per-operation generation time, for comparing before and after the toolpath-pipeline refactor and cache
//! (docs/devlog/toolpath-pipeline/spec.md).
//!
//! `cargo run --release --example op_time`: runs each built-in sample and `examples/projects/oval-sign.project.json`
//! on the fixed golden machine (GRBL, metric, arcs off) whole and one operation at a time. `N=` runs (default 3);
//! prints the best (minimum) time in milliseconds.
use putiacnc_core::model::{Machine, ProjectData};
use putiacnc_core::sample::{fill_kind, Kind};
use putiacnc_core::{generate, load_project, machines, shapes, Units};
use std::path::PathBuf;
use std::time::Instant;

fn golden_machine() -> Machine {
    Machine {
        id: "golden".into(),
        name: "Golden test machine".into(),
        rapid: 2000.0,
        tsc: 1.2,
        x: 300.0,
        y: 200.0,
        z: 60.0,
        post: Some("builtin:grbl".into()),
        safe: Some(5.0),
        inches: Some(false),
        spin_up: Some(2.0),
        ..Machine::default()
    }
}

fn sample(k: Kind) -> ProjectData {
    let mut f = shapes::blank_project();
    for (i, t) in f.data.tools.iter_mut().enumerate() {
        t.id = format!("t{:02}", i + 1);
    }
    machines::apply_to_project(&mut f.data, &golden_machine());
    fill_kind(&mut f.data, false, k).unwrap();
    f.data
}

fn load_example(rel: &str) -> ProjectData {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let mut d = load_project(&std::fs::read_to_string(&p).unwrap()).unwrap().data;
    machines::apply_to_project(&mut d, &golden_machine());
    d
}

fn best_ms(d: &ProjectData, runs: usize) -> Result<f64, String> {
    let mut best = f64::INFINITY;
    for _ in 0..runs {
        let t = Instant::now();
        let o = generate(d, Units::Metric)?;
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(&o);
        if ms < best {
            best = ms;
        }
    }
    Ok(best)
}

fn measure(label: &str, d: &ProjectData, runs: usize) {
    let whole = best_ms(d, runs).unwrap_or_else(|e| panic!("{label}: {e}"));
    let mut ops = Vec::with_capacity(d.ops.len());
    for o in &d.ops {
        let mut one = d.clone();
        one.ops = vec![o.clone()];
        let label_op = match best_ms(&one, runs) {
            Ok(ms) => format!("{} {:.1} ms", o.p.kind, ms),
            Err(e) => format!("{} (err: {e})", o.p.kind),
        };
        ops.push(label_op);
    }
    println!("| {label} | {whole:.1} ms | {} |", ops.join(", "));
}

fn main() {
    let runs: usize = std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(3).max(1);
    println!("| Project | Whole project (best of {runs}) | Each operation alone |");
    println!("|---|---|---|");
    measure("sample oval sign (Kind::Oval)", &sample(Kind::Oval), runs);
    measure("examples/projects/oval-sign.project.json", &load_example("examples/projects/oval-sign.project.json"), runs);
    measure("sample relief (Kind::Relief)", &sample(Kind::Relief), runs);
    measure("sample shaped relief (Kind::ShapedRelief)", &sample(Kind::ShapedRelief), runs);
    measure("sample box (Kind::Box)", &sample(Kind::Box), runs);
    measure("sample name plate (Kind::NamePlate)", &sample(Kind::NamePlate), runs);
}

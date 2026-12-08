//! Phase 5 of the three-step workflow: the operation card asks the core which rows it draws. The rows the card drew before the
//! card rules moved into `opkind` are recorded in `tests/data/op_card_rows.json`; the core's table must give the same rows, the
//! same greyed-out rows and the same "Advanced options" count, for every kind (Plug included) and every recorded case.
use putiacnc_core::model::{OpParams, Tool};
use putiacnc_core::opkind::{self, OpKind, Setting};
use putiacnc_core::shapes;
use serde_json::Value;
use std::collections::BTreeSet;

fn root() -> std::path::PathBuf { std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")) }

fn main_tool(k: OpKind) -> &'static str {
    match k {
        OpKind::VCarve | OpKind::Photo | OpKind::Inlay | OpKind::Plug => "v60",
        OpKind::Relief => "b6",
        OpKind::Draw => "pen",
        _ => "f6",
    }
}

fn names(v: &Value) -> BTreeSet<String> {
    v.as_array().unwrap().iter().map(|s| {
        let s = s.as_str().unwrap();
        assert!(Setting::from_name(s).is_some(), "the fixture names a row the core lacks: {s}");
        s.to_string()
    }).collect()
}

fn rows(k: OpKind, p: &OpParams, tools: &[Tool], adv: bool) -> (BTreeSet<String>, BTreeSet<String>) {
    let shown: Vec<Setting> = Setting::ROWS.into_iter()
        .filter(|&s| opkind::visible(k, s, p, tools) && (adv || opkind::folded(k, s, p)))
        .collect();
    let off = shown.iter().filter(|&&s| opkind::why_off(k, s, p).is_some()).map(|s| s.name()).collect();
    (shown.iter().map(|s| s.name()).collect(), off)
}

#[test]
fn the_core_gives_the_rows_the_card_drew() {
    let fx: Value = serde_json::from_str(&std::fs::read_to_string(root().join("tests/data/op_card_rows.json")).unwrap()).unwrap();
    let tools: Vec<Tool> = serde_json::from_value(fx["tools"].clone()).unwrap();
    let mut kinds = BTreeSet::new();
    let mut bad = vec![];
    for e in fx["entries"].as_array().unwrap() {
        let k = OpKind::parse(e["kind"].as_str().unwrap()).expect("a known kind");
        kinds.insert(k.as_str());
        let mut p = shapes::default_op_params(main_tool(k));
        p.kind = k;
        let mut v = serde_json::to_value(&p).unwrap();
        for (key, val) in e["set"].as_object().unwrap() { v[key] = val.clone(); }
        let p: OpParams = serde_json::from_value(v).unwrap();
        let case = format!("{} / {}", k.as_str(), e["case"].as_str().unwrap());
        for (adv, key) in [(false, "basic"), (true, "advanced")] {
            let (shown, off) = rows(k, &p, &tools, adv);
            let (want, want_off) = (names(&e[key]["rows"]), names(&e[key]["off"]));
            if shown != want {
                bad.push(format!("{case} {key}: missing {:?}, extra {:?}", want.difference(&shown).collect::<Vec<_>>(), shown.difference(&want).collect::<Vec<_>>()));
            }
            if off != want_off { bad.push(format!("{case} {key} off: want {want_off:?}, got {off:?}")); }
        }
        let n = opkind::advanced_on(&p, &tools);
        if n as u64 != e["advanced_on"].as_u64().unwrap() { bad.push(format!("{case}: advanced_on {n}, want {}", e["advanced_on"])); }
    }
    assert!(bad.is_empty(), "the core's rows differ from the recorded card:\n{}", bad.join("\n"));
    assert_eq!(kinds.len(), OpKind::ALL.len(), "the fixture covers every kind");
}

/// The panels draw what the core says: they never decide a row by comparing the operation kind themselves.
#[test]
fn the_panels_do_not_compare_operation_kinds() {
    fn collect_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for f in std::fs::read_dir(dir).unwrap() {
            let p = f.unwrap().path();
            if p.is_dir() {
                collect_rs(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }
    // an operation kind is `p.kind`, `op.p.kind`, `k` (the card's local copy) or an `OpKind::` value
    let pats = ["p.kind ==", "p.kind !=", "k == OpKind", "k != OpKind", "== OpKind::", "!= OpKind::", "match p.kind", "match k {"];
    let mut files = vec![];
    collect_rs(&root().join("gui/src/panels"), &mut files);
    files.sort();
    let mut hits = vec![];
    for f in files {
        for (i, line) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
            let code = line.split("//").next().unwrap();
            let kind_match = code.contains("matches!(") && (code.contains("p.kind") || code.contains("OpKind::") || code.contains("matches!(k,"));
            if pats.iter().any(|p| code.contains(p)) || kind_match {
                hits.push(format!("{}:{}: {}", f.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(hits.is_empty(), "ask opkind instead of comparing kinds in gui/src/panels:\n{}", hits.join("\n"));
}

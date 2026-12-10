//! Phase 5 of the three-step workflow: the operation card asks the core which rows it draws. The rows the card drew before the
//! card rules moved into `opkind` are recorded in `tests/data/op_card_rows.json`; the core's table must give the same rows, the
//! same greyed-out rows and the same "Advanced options" count, for every kind (Plug included) and every recorded case.
use putiacnc_core::model::{OpParams, Tool};
use putiacnc_core::opkind::{self, OpKind, Setting};
use putiacnc_core::shapes;
use serde_json::Value;
use std::collections::BTreeSet;

fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn main_tool(k: OpKind) -> &'static str {
    match k {
        OpKind::VCarve | OpKind::Photo | OpKind::Inlay | OpKind::Plug => "v60",
        OpKind::Relief => "b6",
        OpKind::Draw => "pen",
        _ => "f6",
    }
}

fn names(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let s = s.as_str().unwrap();
            assert!(
                Setting::from_name(s).is_some(),
                "the fixture names a row the core lacks: {s}"
            );
            s.to_string()
        })
        .collect()
}

fn rows(
    k: OpKind,
    p: &OpParams,
    tools: &[Tool],
    adv: bool,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let shown: Vec<Setting> = Setting::ROWS
        .into_iter()
        .filter(|&s| opkind::visible(k, s, p, tools) && (adv || opkind::folded(k, s, p)))
        .collect();
    let off = shown
        .iter()
        .filter(|&&s| opkind::why_off(k, s, p).is_some())
        .map(|s| s.name())
        .collect();
    (shown.iter().map(|s| s.name()).collect(), off)
}

#[test]
fn the_core_gives_the_rows_the_card_drew() {
    let fx: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("tests/data/op_card_rows.json")).unwrap(),
    )
    .unwrap();
    let tools: Vec<Tool> = serde_json::from_value(fx["tools"].clone()).unwrap();
    let mut kinds = BTreeSet::new();
    let mut bad = vec![];
    for e in fx["entries"].as_array().unwrap() {
        let k = OpKind::parse(e["kind"].as_str().unwrap()).expect("a known kind");
        kinds.insert(k.as_str());
        let mut p = shapes::default_op_params(main_tool(k));
        p.kind = k;
        let mut v = serde_json::to_value(&p).unwrap();
        for (key, val) in e["set"].as_object().unwrap() {
            v[key] = val.clone();
        }
        let p: OpParams = serde_json::from_value(v).unwrap();
        let case = format!("{} / {}", k.as_str(), e["case"].as_str().unwrap());
        for (adv, key) in [(false, "basic"), (true, "advanced")] {
            let (shown, off) = rows(k, &p, &tools, adv);
            let (want, want_off) = (names(&e[key]["rows"]), names(&e[key]["off"]));
            if shown != want {
                bad.push(format!(
                    "{case} {key}: missing {:?}, extra {:?}",
                    want.difference(&shown).collect::<Vec<_>>(),
                    shown.difference(&want).collect::<Vec<_>>()
                ));
            }
            if off != want_off {
                bad.push(format!("{case} {key} off: want {want_off:?}, got {off:?}"));
            }
        }
        let n = opkind::advanced_on(&p, &tools);
        if n as u64 != e["advanced_on"].as_u64().unwrap() {
            bad.push(format!(
                "{case}: advanced_on {n}, want {}",
                e["advanced_on"]
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "the core's rows differ from the recorded card:\n{}",
        bad.join("\n")
    );
    assert_eq!(
        kinds.len(),
        OpKind::ALL.len(),
        "the fixture covers every kind"
    );
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tok {
    line: usize,
    text: String,
}

/// Tokenizes Rust source into `(1-based line, token)` entries while ignoring line comments,
/// nested block comments, normal string literals, and raw string literals.
fn tokenize_rust(src: &str) -> Vec<Tok> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut line = 1usize;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment: // ... \n
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Nested block comment: /* ... */
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < b.len() && depth > 0 {
                if b[i] == b'\n' {
                    line += 1;
                    i += 1;
                } else if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if b[i] == b'*' && i + 1 < b.len() && b[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Raw string literal: r"...", r#"..."#, br#"..."#
        let raw_start = if c == b'r' {
            Some(i + 1)
        } else if c == b'b' && i + 1 < b.len() && b[i + 1] == b'r' {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = raw_start {
            let mut hashes = 0usize;
            while j < b.len() && b[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < b.len() && b[j] == b'"' {
                let start_line = line;
                j += 1;
                while j < b.len() {
                    if b[j] == b'\n' {
                        line += 1;
                        j += 1;
                    } else if b[j] == b'"' {
                        let mut k = j + 1;
                        let mut matched = 0;
                        while matched < hashes && k < b.len() && b[k] == b'#' {
                            matched += 1;
                            k += 1;
                        }
                        if matched == hashes {
                            j = k;
                            break;
                        }
                        j += 1;
                    } else {
                        j += 1;
                    }
                }
                out.push(Tok {
                    line: start_line,
                    text: "\"\"".into(),
                });
                i = j;
                continue;
            }
        }
        // Normal or byte string literal: "..." or b"..."
        if c == b'"' || (c == b'b' && i + 1 < b.len() && b[i + 1] == b'"') {
            let start_line = line;
            i += if c == b'b' { 2 } else { 1 };
            while i < b.len() {
                if b[i] == b'\\' && i + 1 < b.len() {
                    if b[i + 1] == b'\n' {
                        line += 1;
                    }
                    i += 2;
                } else if b[i] == b'\n' {
                    line += 1;
                    i += 1;
                } else if b[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push(Tok {
                line: start_line,
                text: "\"\"".into(),
            });
            continue;
        }
        // Character literal (handles escapes and multi-byte UTF-8 chars; avoids lifetimes like `'a`)
        if c == b'\'' {
            if i + 2 < b.len() && b[i + 1] == b'\\' {
                let mut j = i + 2;
                while j < b.len() && b[j] != b'\'' && b[j] != b'\n' {
                    j += 1;
                }
                if j < b.len() && b[j] == b'\'' {
                    out.push(Tok {
                        line,
                        text: "''".into(),
                    });
                    i = j + 1;
                    continue;
                }
            } else if let Some(ch) = src[i + 1..].chars().next() {
                let end = i + 1 + ch.len_utf8();
                if b.get(end) == Some(&b'\'') {
                    out.push(Tok {
                        line,
                        text: "''".into(),
                    });
                    i = end + 1;
                    continue;
                }
            }
        }
        // Identifier or keyword
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok {
                line,
                text: src[start..i].to_string(),
            });
            continue;
        }
        // Two-character ASCII punctuation operators we care about
        if i + 1 < b.len() && b[i].is_ascii() && b[i + 1].is_ascii() {
            let pair = &src[i..i + 2];
            if matches!(pair, "::" | "==" | "!=" | "=>") {
                out.push(Tok {
                    line,
                    text: pair.to_string(),
                });
                i += 2;
                continue;
            }
        }
        // Single-character punctuation / digit
        let ch = src[i..].chars().next().unwrap();
        out.push(Tok {
            line,
            text: ch.to_string(),
        });
        i += ch.len_utf8();
    }
    out
}

fn tok_is(toks: &[Tok], idx: usize, s: &str) -> bool {
    toks.get(idx).is_some_and(|t| t.text == s)
}

fn find_matching_delim(toks: &[Tok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, t) in toks.iter().enumerate().skip(open_idx) {
        if t.text == open {
            depth += 1;
        } else if t.text == close {
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn has_seq(toks: &[Tok], seq: &[&str]) -> bool {
    toks.windows(seq.len())
        .any(|w| w.iter().zip(seq).all(|(t, &s)| t.text == s))
}

/// Finds operation-kind comparisons (`==`, `!=`, `match`, `matches!`, `if let`) across single-line
/// and multiline Rust formatting.
fn find_kind_comparisons(src: &str) -> Vec<(usize, String)> {
    let toks = tokenize_rust(src);
    let mut hits = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        // `p.kind ==`, `p.kind !=` (also covers `o.p.kind ==` / `op.p.kind !=`)
        if tok_is(&toks, i, "p")
            && tok_is(&toks, i + 1, ".")
            && tok_is(&toks, i + 2, "kind")
            && (tok_is(&toks, i + 3, "==") || tok_is(&toks, i + 3, "!="))
        {
            hits.push((t.line, format!("p.kind {}", toks[i + 3].text)));
        }
        // `== p.kind`, `!= p.kind`
        if (tok_is(&toks, i, "==") || tok_is(&toks, i, "!="))
            && tok_is(&toks, i + 1, "p")
            && tok_is(&toks, i + 2, ".")
            && tok_is(&toks, i + 3, "kind")
        {
            hits.push((t.line, format!("{} p.kind", t.text)));
        }
        // `== OpKind::`, `!= OpKind::`
        if (tok_is(&toks, i, "==") || tok_is(&toks, i, "!="))
            && tok_is(&toks, i + 1, "OpKind")
            && tok_is(&toks, i + 2, "::")
        {
            hits.push((t.line, format!("{} OpKind::", t.text)));
        }
        // `OpKind::<Variant> ==`, `OpKind::<Variant> !=`
        if tok_is(&toks, i, "OpKind")
            && tok_is(&toks, i + 1, "::")
            && toks.get(i + 2).is_some()
            && (tok_is(&toks, i + 3, "==") || tok_is(&toks, i + 3, "!="))
        {
            hits.push((
                t.line,
                format!("OpKind::{} {}", toks[i + 2].text, toks[i + 3].text),
            ));
        }
        // `if let OpKind::` or `while let OpKind::`
        if (tok_is(&toks, i, "if") || tok_is(&toks, i, "while"))
            && tok_is(&toks, i + 1, "let")
            && tok_is(&toks, i + 2, "OpKind")
            && tok_is(&toks, i + 3, "::")
        {
            hits.push((t.line, format!("{} let OpKind::", t.text)));
        }
        // `match p.kind`, `match k {`, or any `match ... { ... OpKind::... => ... }`
        if tok_is(&toks, i, "match") {
            if tok_is(&toks, i + 1, "p")
                && tok_is(&toks, i + 2, ".")
                && tok_is(&toks, i + 3, "kind")
            {
                hits.push((t.line, "match p.kind".into()));
            } else if tok_is(&toks, i + 1, "k") && tok_is(&toks, i + 2, "{") {
                hits.push((t.line, "match k".into()));
            } else if let Some(brace) = toks[i + 1..].iter().position(|x| x.text == "{") {
                let open_idx = i + 1 + brace;
                let scrutinee = &toks[i + 1..open_idx];
                if has_seq(scrutinee, &["p", ".", "kind"]) {
                    hits.push((t.line, "match ...p.kind".into()));
                } else if let Some(close_idx) = find_matching_delim(&toks, open_idx, "{", "}") {
                    let body = &toks[open_idx + 1..close_idx];
                    if has_seq(body, &["OpKind", "::"]) {
                        hits.push((t.line, "match ... { OpKind::... }".into()));
                    }
                }
            }
        }
        // `matches!( ... )` across arbitrary lines
        if tok_is(&toks, i, "matches") && tok_is(&toks, i + 1, "!") && tok_is(&toks, i + 2, "(") {
            if let Some(close_idx) = find_matching_delim(&toks, i + 2, "(", ")") {
                let inner = &toks[i + 3..close_idx];
                let checks_k = inner.first().is_some_and(|x| x.text == "k")
                    && inner.get(1).is_some_and(|x| x.text == ",");
                if has_seq(inner, &["p", ".", "kind"])
                    || has_seq(inner, &["OpKind", "::"])
                    || checks_k
                {
                    hits.push((t.line, "matches!(...)".into()));
                }
            }
        }
        i += 1;
    }
    hits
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
    let mut files = vec![];
    collect_rs(&root().join("gui/src/panels"), &mut files);
    files.sort();
    assert!(
        !files.is_empty(),
        "expected panel Rust sources under gui/src/panels"
    );
    let mut hits = vec![];
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        for (line, what) in find_kind_comparisons(&src) {
            hits.push(format!("{}:{}: {}", f.display(), line, what));
        }
    }
    assert!(
        hits.is_empty(),
        "ask opkind instead of comparing kinds in gui/src/panels:\n{}",
        hits.join("\n")
    );
}

#[test]
fn opkind_lint_catches_multiline_comparisons_and_ignores_non_comparisons() {
    let bad_cases = [
        ("single-line eq", "fn f() { if p.kind == OpKind::Pocket {} }"),
        ("single-line ne", "fn f() { if k != OpKind::Drill {} }"),
        (
            "multiline eq",
            "fn f() {\n    if p.kind\n        == OpKind::Pocket\n    {}\n}",
        ),
        (
            "multiline flipped operand",
            "fn f() {\n    if OpKind::VCarve\n        != o.p.kind\n    {}\n}",
        ),
        (
            "multiline matches! on p.kind",
            "fn f() {\n    let x = matches!(\n        p.kind,\n        OpKind::Outside | OpKind::Inside\n    );\n}",
        ),
        (
            "multiline matches! on k",
            "fn f() {\n    let x = matches!(\n        k,\n        OpKind::Flute\n    );\n}",
        ),
        (
            "multiline match on o.p.kind",
            "fn f() {\n    match o.p\n        .kind\n    {\n        _ => {}\n    }\n}",
        ),
        (
            "match on local kind alias with OpKind arms",
            "fn f() {\n    let o_kind = o.p.kind;\n    match o_kind {\n        OpKind::Pocket => {}\n        _ => {}\n    }\n}",
        ),
        (
            "block comment splitting tokens",
            "fn f() { if p./*split*/kind /*cmp*/ == OpKind::Draw {} }",
        ),
        (
            "if let OpKind",
            "fn f() {\n    if let OpKind::Pocket = k {}\n}",
        ),
    ];
    for (name, src) in bad_cases {
        let hits = find_kind_comparisons(src);
        assert!(
            !hits.is_empty(),
            "lint missed forbidden case {name:?}:\n{src}"
        );
    }

    let ok_cases = [
        (
            "line and nested block comments",
            "// p.kind == OpKind::Pocket\n/* match p.kind { /* OpKind::Drill */ _ => {} } */\nfn f() {}",
        ),
        (
            "normal and raw strings",
            "fn f() {\n    let a = \"p.kind == OpKind::Pocket\";\n    let b = r#\"matches!(k, OpKind::Flute)\"#;\n}",
        ),
        (
            "button catalogue tuples and opkind queries",
            "fn f() {\n    let btns = [(Icon::Pocket, OpKind::Pocket, true), (Icon::Flute, OpKind::Flute, false)];\n    if let Some(k) = OpKind::parse(&s) { p.kind = k; }\n    let _ = opkind::shows(p.kind, Setting::Shapes, p);\n}",
        ),
        (
            "unrelated matches! on Finding.kind and Membership",
            "fn f() {\n    let a = matches!(\n        f.kind,\n        Kind::NoOperation | Kind::EmptyOperation\n    );\n    let b = matches!(action, shapes::Membership::Add);\n}",
        ),
        (
            "multi-byte UTF-8 char literal and lifetimes",
            "fn f<'a>(s: &'a str) -> String { s.replace('″', \"\\\"\") }",
        ),
    ];
    for (name, src) in ok_cases {
        let hits = find_kind_comparisons(src);
        assert!(
            hits.is_empty(),
            "lint reported false positive on {name:?}: {hits:?}\n{src}"
        );
    }
}

//! Every integration test file runs: `Cargo.toml` sets `autotests = false`, so Cargo compiles only the targets it lists,
//! and a file in `tests/` that is neither a module of the combined binary (`mod name;` in `tests/main.rs`) nor a `[[test]]`
//! of its own would never be built, while `cargo test` and CI still pass. This test fails instead, and names the file.
//!
//! What it checks, from the files on disk (no build-time code generation):
//! - each `tests/*.rs` (other than `tests/main.rs`) and each directory of `tests/` holding `.rs` files is a module of
//!   `tests/main.rs` or the `path` of exactly one `[[test]]` in `Cargo.toml`, never both;
//! - every `mod` line of `tests/main.rs` names a file or directory that exists, and none is listed twice;
//! - the `[[test]]` targets are `integration` plus the documented standalone binaries in [`STANDALONE`], no more, no less;
//! - no module of `tests/main.rs` uses `#[path]` (the check reads plain `mod name;` lines).
//!
//! Directories that hold only data (`tests/data/`, `tests/golden/`, `tests/fixtures/`) have no `.rs` file and are not
//! test code. A helper module (`tests/common/`) is registered like any other module.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Test binaries kept apart from `integration`, each with the reason it needs its own process. Adding a `[[test]]` to
/// `Cargo.toml` means adding it here with its reason; anything else goes in `tests/main.rs`.
const STANDALONE: &[(&str, &str)] = &[(
    "i18n",
    "i18n::set_language changes the language of the whole process, which would change the text other tests read",
)];

const FIX: &str = "Every file in tests/ must run. Add `mod <name>;` to tests/main.rs (keep the list sorted), or, only if \
it needs a process of its own, add a [[test]] with `path = \"tests/<name>.rs\"` to Cargo.toml and list it in STANDALONE in \
tests/test_registration.rs with the reason. See AGENTS.md, \"Adding a test\".";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The modules `tests/main.rs` declares, with the number of times each is declared. Fails on `#[path]`.
fn declared_modules(main_rs: &str) -> BTreeMap<String, usize> {
    let mut mods = BTreeMap::new();
    for (n, line) in main_rs.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("").trim();
        assert!(
            !code.starts_with("#[path"),
            "tests/main.rs:{}: #[path] is not supported here; name the module after its file",
            n + 1
        );
        let rest = code.strip_prefix("pub ").unwrap_or(code);
        // an attribute in front (`#[cfg(unix)] mod x;`) keeps the module registered
        let rest = match rest.rfind(']') {
            Some(i) if rest.starts_with("#[") => rest[i + 1..].trim(),
            _ => rest,
        };
        if let Some(name) = rest.strip_prefix("mod ").and_then(|r| r.strip_suffix(';')) {
            *mods.entry(name.trim().to_owned()).or_insert(0) += 1;
        }
    }
    mods
}

/// The `[[test]]` targets of `Cargo.toml`: name → path.
fn test_targets(cargo_toml: &str) -> BTreeMap<String, String> {
    let table: toml::Table = cargo_toml.parse().expect("Cargo.toml parses");
    let mut out = BTreeMap::new();
    for t in table
        .get("test")
        .and_then(|t| t.as_array())
        .into_iter()
        .flatten()
    {
        let name = t
            .get("name")
            .and_then(|v| v.as_str())
            .expect("every [[test]] has a name")
            .to_owned();
        let path = t
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("[[test]] {name} has no path: give it one"))
            .to_owned();
        assert!(
            out.insert(name.clone(), path).is_none(),
            "[[test]] {name} is listed twice in Cargo.toml"
        );
    }
    out
}

/// The test sources on disk: `tests/<name>.rs` files and `tests/<name>/` directories with a `.rs` file, by name.
fn test_sources(tests: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(tests).expect("tests/ is readable") {
        let path = entry.expect("a directory entry").path();
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a UTF-8 file name")
            .to_owned();
        if path.is_dir() {
            let has_rs = std::fs::read_dir(&path)
                .expect("readable")
                .flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "rs"));
            if has_rs {
                out.insert(file.clone(), format!("tests/{file}/"));
            }
        } else if let Some(stem) = file.strip_suffix(".rs") {
            if stem != "main" {
                out.insert(stem.to_owned(), format!("tests/{file}"));
            }
        }
    }
    out
}

/// What is wrong with the registration, one line each; empty when every test source runs exactly once.
fn problems(main_rs: &str, cargo_toml: &str, sources: &BTreeMap<String, String>) -> Vec<String> {
    let mods = declared_modules(main_rs);
    let targets = test_targets(cargo_toml);
    let mut bad = vec![];

    match targets.get("integration") {
        Some(p) if p == "tests/main.rs" => {}
        Some(p) => bad.push(format!(
            "[[test]] integration has path {p:?}; it must be \"tests/main.rs\""
        )),
        None => bad.push(
            "Cargo.toml has no [[test]] named integration with path \"tests/main.rs\"".into(),
        ),
    }
    let standalone: BTreeSet<&str> = STANDALONE.iter().map(|(n, _)| *n).collect();
    // standalone target name → the source name its path points at
    let mut own_binary: BTreeMap<String, String> = BTreeMap::new();
    for (name, path) in &targets {
        if name == "integration" {
            continue;
        }
        if !standalone.contains(name.as_str()) {
            bad.push(format!("[[test]] {name} ({path}) is not in STANDALONE in tests/test_registration.rs: move it into tests/main.rs, or list it there with the reason it needs its own process"));
        }
        let source = path.strip_prefix("tests/").map(|p| {
            p.trim_end_matches(".rs")
                .trim_end_matches("/main")
                .to_owned()
        });
        match source {
            Some(s) if sources.contains_key(&s) => {
                own_binary.insert(s, name.clone());
            }
            _ => bad.push(format!(
                "[[test]] {name} has path {path:?}, which is not a test source in tests/"
            )),
        }
    }
    for name in &standalone {
        if !targets.contains_key(*name) {
            bad.push(format!("STANDALONE lists {name}, but Cargo.toml has no [[test]] {name}: remove it from STANDALONE"));
        }
    }
    for (name, count) in &mods {
        if *count > 1 {
            bad.push(format!(
                "tests/main.rs declares `mod {name};` {count} times: keep one"
            ));
        }
        if !sources.contains_key(name) {
            bad.push(format!("tests/main.rs declares `mod {name};` but there is no tests/{name}.rs or tests/{name}/mod.rs: remove the line"));
        }
        if let Some(target) = own_binary.get(name) {
            bad.push(format!("{} is both `mod {name};` in tests/main.rs and [[test]] {target}: it would run twice, keep one", sources[name]));
        }
    }
    for (name, path) in sources {
        if !mods.contains_key(name) && !own_binary.contains_key(name) {
            bad.push(format!("{path} is not registered, so its tests never run: add `mod {name};` to tests/main.rs"));
        }
    }
    bad
}

#[test]
fn every_integration_test_file_is_registered() {
    let root = root();
    let main_rs = std::fs::read_to_string(root.join("tests/main.rs")).expect("tests/main.rs");
    let cargo_toml = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
    let bad = problems(&main_rs, &cargo_toml, &test_sources(&root.join("tests")));
    assert!(
        bad.is_empty(),
        "integration test registration:\n  {}\n\n{FIX}",
        bad.join("\n  ")
    );
}

/// The rules above on made-up inputs, so a broken check cannot pass silently.
#[test]
fn the_registration_check_catches_every_kind_of_mistake() {
    let cargo = "[[test]]\nname = \"integration\"\npath = \"tests/main.rs\"\n[[test]]\nname = \"i18n\"\npath = \"tests/i18n.rs\"\n";
    let src = |names: &[&str]| {
        names
            .iter()
            .map(|n| (n.to_string(), format!("tests/{n}.rs")))
            .collect::<BTreeMap<_, _>>()
    };
    let ok = problems(
        "mod common;\nmod a;\n",
        cargo,
        &src(&["common", "a", "i18n"]),
    );
    assert!(ok.is_empty(), "{ok:?}");
    // an attribute or a comment does not hide a module
    assert!(problems(
        "#[cfg(unix)] mod a; // unix only\nmod common;\n",
        cargo,
        &src(&["common", "a", "i18n"])
    )
    .is_empty());

    let unregistered = problems("mod common;\n", cargo, &src(&["common", "a", "i18n"]));
    assert!(
        unregistered
            .iter()
            .any(|p| p.contains("tests/a.rs is not registered")),
        "{unregistered:?}"
    );
    let commented_out = problems(
        "mod common;\n// mod a;\n",
        cargo,
        &src(&["common", "a", "i18n"]),
    );
    assert!(
        commented_out
            .iter()
            .any(|p| p.contains("tests/a.rs is not registered")),
        "{commented_out:?}"
    );
    let stale = problems("mod common;\nmod gone;\n", cargo, &src(&["common", "i18n"]));
    assert!(
        stale
            .iter()
            .any(|p| p.contains("`mod gone;` but there is no")),
        "{stale:?}"
    );
    let twice = problems("mod a;\nmod a;\n", cargo, &src(&["a", "i18n"]));
    assert!(twice.iter().any(|p| p.contains("2 times")), "{twice:?}");
    let both = problems("mod i18n;\n", cargo, &src(&["i18n"]));
    assert!(
        both.iter().any(|p| p.contains("would run twice")),
        "{both:?}"
    );
    let extra = format!("{cargo}[[test]]\nname = \"b\"\npath = \"tests/b.rs\"\n");
    let undocumented = problems("", &extra, &src(&["i18n", "b"]));
    assert!(
        undocumented
            .iter()
            .any(|p| p.contains("[[test]] b (tests/b.rs) is not in STANDALONE")),
        "{undocumented:?}"
    );
    let no_i18n = "[[test]]\nname = \"integration\"\npath = \"tests/main.rs\"\n";
    let missing = problems("", no_i18n, &src(&[]));
    assert!(
        missing.iter().any(|p| p.contains("STANDALONE lists i18n")),
        "{missing:?}"
    );
    let renamed = "[[test]]\nname = \"integration\"\npath = \"tests/all.rs\"\n[[test]]\nname = \"i18n\"\npath = \"tests/i18n.rs\"\n";
    assert!(problems("", renamed, &src(&["i18n"]))
        .iter()
        .any(|p| p.contains("must be \"tests/main.rs\"")));
    let dir: BTreeMap<String, String> = [
        ("helpers".to_owned(), "tests/helpers/".to_owned()),
        ("i18n".to_owned(), "tests/i18n.rs".to_owned()),
    ]
    .into();
    assert!(problems("", cargo, &dir)
        .iter()
        .any(|p| p.contains("tests/helpers/ is not registered")));
}

#[test]
#[should_panic(expected = "#[path] is not supported")]
fn a_path_attribute_is_refused() {
    declared_modules("#[path = \"x/y.rs\"]\nmod y;\n");
}

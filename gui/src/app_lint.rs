//! Architecture lints for the `app-architecture` sprint.
//!
//! Each check records today's baseline ceiling in Phase 0 and tightens as its phase lands:
//! - `thread::spawn` / `thread::Builder`: tightened in Phase 2a to `gui/src/jobs.rs` only.
//! - `env::var` / `env::var_os` under `gui/src/app/`: tightened in Phase 4 to 0.
//! - `&mut App` function signatures outside `gui/src/app/`: converted to a shrinking allowlist in Phase 5a–5e.
//! - `.unwrap()` outside tests: replaced by `#![deny(clippy::unwrap_used)]` in Phase 6.

use std::path::{Path, PathBuf};

const GUI_TEST_ONLY: &[&str] = &[
    "app/shared_geometry_tests.rs",
    "app_lint.rs",
    "audit.rs",
    "disabled_lint.rs",
    "fuzz.rs",
    "perf.rs",
    "tips.rs",
    "walkthrough.rs",
];

const CORE_TEST_ONLY: &[&str] = &[
    "post/tests.rs",
];

fn gui_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn core_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("src")
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_rs(&p, out);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

/// Replaces comments and string literals with spaces while preserving line numbers.
fn strip_comments_and_strings(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' { out.push(b' '); i += 1; }
            continue;
        }
        if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            let mut depth = 1usize;
            out.extend_from_slice(b"  ");
            i += 2;
            while i < b.len() && depth > 0 {
                if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
                    depth += 1; out.extend_from_slice(b"  "); i += 2;
                } else if b[i] == b'*' && i + 1 < b.len() && b[i + 1] == b'/' {
                    depth -= 1; out.extend_from_slice(b"  "); i += 2;
                } else {
                    out.push(if b[i] == b'\n' { b'\n' } else { b' ' });
                    i += 1;
                }
            }
            continue;
        }
        if b[i] == b'r' && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_')) {
            let mut j = i + 1;
            while j < b.len() && b[j] == b'#' { j += 1; }
            if j < b.len() && b[j] == b'"' {
                let hashes = j - (i + 1);
                while i <= j { out.push(b' '); i += 1; }
                while i < b.len() {
                    if b[i] == b'"' && b[i + 1..].starts_with(&vec![b'#'; hashes]) {
                        out.extend(std::iter::repeat_n(b' ', hashes + 1));
                        i += hashes + 1;
                        break;
                    }
                    out.push(if b[i] == b'\n' { b'\n' } else { b' ' });
                    i += 1;
                }
                continue;
            }
        }
        if b[i] == b'"' {
            out.push(b' ');
            i += 1;
            while i < b.len() {
                if b[i] == b'\\' && i + 1 < b.len() {
                    out.push(b' ');
                    out.push(if b[i + 1] == b'\n' { b'\n' } else { b' ' });
                    i += 2;
                } else if b[i] == b'"' {
                    out.push(b' ');
                    i += 1;
                    break;
                } else {
                    out.push(if b[i] == b'\n' { b'\n' } else { b' ' });
                    i += 1;
                }
            }
            continue;
        }
        if b[i] == b'\'' && i + 2 < b.len() {
            if b[i + 1] == b'\\' && i + 3 < b.len() && b[i + 3] == b'\'' {
                out.extend_from_slice(b"    ");
                i += 4;
                continue;
            } else if b[i + 1] != b'\'' && b[i + 2] == b'\'' {
                out.extend_from_slice(b"   ");
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Drops `#[cfg(test)]` items from cleaned source, keeping newlines intact.
fn strip_cfg_test(clean: &str) -> String {
    let b = clean.as_bytes();
    let mut out = b.to_vec();
    let mut from = 0;
    while let Some(rel) = clean[from..].find("#[cfg(test)]") {
        let start = from + rel;
        let mut i = start + "#[cfg(test)]".len();
        let mut brace = None;
        while i < b.len() {
            if b[i] == b'{' { brace = Some(i); break; }
            if b[i] == b';' { i += 1; break; }
            i += 1;
        }
        if let Some(open) = brace {
            let mut depth = 1usize;
            i = open + 1;
            while i < b.len() && depth > 0 {
                if b[i] == b'{' { depth += 1; } else if b[i] == b'}' { depth -= 1; }
                i += 1;
            }
        }
        for slot in &mut out[start..i] {
            if *slot != b'\n' { *slot = b' '; }
        }
        from = i;
    }
    String::from_utf8(out).unwrap_or_default()
}

fn prod_code(src: &str) -> String {
    strip_cfg_test(&strip_comments_and_strings(src))
}

fn find_pattern(clean: &str, pat: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    let mut from = 0;
    while let Some(k) = clean[from..].find(pat) {
        let pos = from + k;
        from = pos + pat.len();
        let line = clean[..pos].matches('\n').count() + 1;
        lines.push(line);
    }
    lines
}

/// Finds non-test `fn <name>(... &mut App ...)` signatures in `clean`.
fn mut_app_fns(clean: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let b = clean.as_bytes();
    let mut from = 0;
    while let Some(k) = clean[from..].find("fn ") {
        let pos = from + k;
        from = pos + 3;
        let before = if pos == 0 { b' ' } else { b[pos - 1] };
        if before.is_ascii_alphanumeric() || before == b'_' { continue; }
        let mut i = pos + 3;
        while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
        let name_start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
        if i == name_start { continue; }
        let name = &clean[name_start..i];
        // Skip optional generics <...>
        while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
        if i < b.len() && b[i] == b'<' {
            let mut depth = 1usize;
            i += 1;
            while i < b.len() && depth > 0 {
                if b[i] == b'<' { depth += 1; } else if b[i] == b'>' { depth -= 1; }
                i += 1;
            }
        }
        while i < b.len() && (b[i] as char).is_whitespace() { i += 1; }
        if i >= b.len() || b[i] != b'(' { continue; }
        let open = i;
        let mut depth = 1usize;
        i += 1;
        while i < b.len() && depth > 0 {
            if b[i] == b'(' { depth += 1; } else if b[i] == b')' { depth -= 1; }
            i += 1;
        }
        let params = &clean[open..i];
        let compact: String = params.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("&mutApp") || compact.contains("&mutcrate::app::App") || compact.contains("&mutapp::App") {
            let line = clean[..pos].matches('\n').count() + 1;
            out.push((line, name.to_string()));
        }
    }
    out
}

#[test]
fn threads_only_in_jobs() {
    let root = gui_src();
    let mut files = Vec::new();
    collect_rs(&root, &mut files);
    files.sort();
    let mut stray = Vec::new();
    let mut in_jobs = 0usize;
    for f in files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if GUI_TEST_ONLY.contains(&rel.as_str()) { continue; }
        let clean = prod_code(&std::fs::read_to_string(&f).unwrap());
        for pat in ["thread::spawn", "thread::Builder"] {
            for line in find_pattern(&clean, pat) {
                if rel == "jobs.rs" {
                    in_jobs += 1;
                } else {
                    stray.push(format!("gui/src/{rel}:{line}: {pat}"));
                }
            }
        }
    }
    assert!(in_jobs >= 1, "expected gui/src/jobs.rs to own thread creation");
    assert!(stray.is_empty(), "direct thread creation outside gui/src/jobs.rs:\n{}", stray.join("\n"));
}

#[test]
fn no_env_reads_in_app() {
    let root = gui_src().join("app");
    let mut files = Vec::new();
    collect_rs(&root, &mut files);
    files.sort();
    let mut found = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "shared_geometry_tests.rs" { continue; }
        let clean = prod_code(&std::fs::read_to_string(&f).unwrap());
        for pat in ["env::var(", "env::var_os("] {
            for line in find_pattern(&clean, pat) {
                found.push(format!("gui/src/app/{rel}:{line}: {pat}"));
            }
        }
    }
    assert!(found.is_empty(), "env reads in gui/src/app/ (move to gui/src/scenes.rs):\n{}", found.join("\n"));
}

#[test]
fn document_has_no_egui() {
    let src = std::fs::read_to_string(gui_src().join("app/document.rs")).unwrap();
    let clean = prod_code(&src);
    for pat in ["egui", "eframe"] {
        let lines = find_pattern(&clean, pat);
        assert!(lines.is_empty(), "gui/src/app/document.rs must not reference `{pat}` (lines {lines:?})");
    }
}

#[test]
fn mut_app_functions_allowlist() {
    const ALLOWED: &[(&str, &str)] = &[
        ("app/edit.rs", "run_tool"),
        ("array.rs", "dialog"),
        ("boxgen.rs", "dialog"),
        ("canvas/backdrop.rs", "bd_press"),
        ("canvas/backdrop.rs", "scale_dialog"),
        ("canvas/handles.rs", "rotate_popup"),
        ("canvas/handles.rs", "selection_bar"),
        ("canvas/mod.rs", "canvas"),
        ("canvas/mod.rs", "choose_tool"),
        ("canvas/mod.rs", "finish_poly"),
        ("canvas/mod.rs", "handle_keys"),
        ("canvas/nodes.rs", "enter_node_edit"),
        ("canvas/nodes.rs", "node_interaction"),
        ("canvas/nodes.rs", "node_keys"),
        ("canvas/nodes.rs", "set_mode"),
        ("canvas/palette.rs", "overlays"),
        ("canvas/palette.rs", "palette_group"),
        ("canvas/palette.rs", "selection_menu"),
        ("canvas/palette.rs", "tool_options_bar"),
        ("canvas/tabs.rs", "tab_bar"),
        ("canvas/tabs.rs", "tab_interaction"),
        ("checkui.rs", "export_gate"),
        ("cleanup.rs", "dialog"),
        ("combine.rs", "dialog"),
        ("commands.rs", "execute"),
        ("commands.rs", "window"),
        ("compareui.rs", "window"),
        ("corners.rs", "dialog"),
        ("csd.rs", "header"),
        ("dynin.rs", "add_points"),
        ("dynin.rs", "drive"),
        ("editpoints.rs", "dialog"),
        ("exportui.rs", "window"),
        ("fingers.rs", "dialog"),
        ("histui.rs", "window"),
        ("machmgr.rs", "body"),
        ("machmgr.rs", "footer"),
        ("machmgr.rs", "form"),
        ("machmgr.rs", "machine_manager"),
        ("nest.rs", "dialog"),
        ("offset.rs", "dialog"),
        ("panels/dialogs.rs", "confirm_dialog"),
        ("panels/dialogs.rs", "status_bar"),
        ("panels/menu.rs", "menu_bar"),
        ("panels/mod.rs", "right_panel"),
        ("panels/project.rs", "left_panel"),
        ("panels/project.rs", "ops_panel"),
        ("panels/project.rs", "project_panel"),
        ("posttab.rs", "act"),
        ("posttab.rs", "post_tab"),
        ("prefwin.rs", "dialog"),
        ("presetui.rs", "panel"),
        ("preview.rs", "preview"),
        ("recovery.rs", "dialog"),
        ("setup.rs", "window"),
        ("text.rs", "begin_edit"),
        ("text.rs", "dialog"),
        ("text.rs", "place"),
        ("toolmgr.rs", "body"),
        ("toolmgr.rs", "tool_buttons"),
        ("toolmgr.rs", "tool_form"),
        ("toolmgr.rs", "tool_list"),
        ("toolmgr.rs", "tool_manager"),
        ("view3d.rs", "prepare"),
        ("view3d.rs", "preview"),
        ("view3d.rs", "sync"),
        ("viewcube.rs", "show"),
    ];
    let root = gui_src();
    let mut files = Vec::new();
    collect_rs(&root, &mut files);
    files.sort();
    let mut found: Vec<(String, String)> = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if GUI_TEST_ONLY.contains(&rel.as_str()) { continue; }
        let clean = prod_code(&std::fs::read_to_string(&f).unwrap());
        for (_line, name) in mut_app_fns(&clean) {
            found.push((rel.clone(), name));
        }
    }
    found.sort();
    let allowed: Vec<(String, String)> = ALLOWED.iter().map(|(f, n)| ((*f).to_string(), (*n).to_string())).collect();
    let unexpected: Vec<_> = found.iter().filter(|x| !allowed.contains(x)).map(|(f, n)| format!("gui/src/{f}: {n}")).collect();
    let stale: Vec<_> = allowed.iter().filter(|x| !found.contains(x)).map(|(f, n)| format!("gui/src/{f}: {n}")).collect();
    assert!(unexpected.is_empty(), "new &mut App functions not in allowlist:\n{}", unexpected.join("\n"));
    assert!(stale.is_empty(), "stale entries in &mut App allowlist (remove them!):\n{}", stale.join("\n"));
}

#[test]
fn no_unwrap_outside_tests_and_toolpath() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let clippy_toml = std::fs::read_to_string(repo_root.join("clippy.toml"))
        .expect("clippy.toml must exist at workspace root");
    assert!(
        clippy_toml.contains("allow-unwrap-in-tests = true"),
        "clippy.toml must enable allow-unwrap-in-tests = true"
    );

    for crate_root in [
        "src/lib.rs",
        "src/bin/putia-gcode.rs",
        "src/bin/putia-i18n.rs",
        "gui/src/main.rs",
    ] {
        let src = std::fs::read_to_string(repo_root.join(crate_root))
            .unwrap_or_else(|e| panic!("cannot read {crate_root}: {e}"));
        assert!(
            src.contains("#![deny(clippy::unwrap_used)]"),
            "{crate_root} must declare #![deny(clippy::unwrap_used)]"
        );
        assert!(
            !src.contains("clippy::too_many_arguments") && !src.contains("clippy::type_complexity"),
            "{crate_root} must not keep crate-wide too_many_arguments or type_complexity allows"
        );
    }

    let mut core_hits = Vec::new();
    let mut core_files = Vec::new();
    collect_rs(&core_src(), &mut core_files);
    core_files.sort();
    for f in core_files {
        let rel = f.strip_prefix(core_src()).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "toolpath.rs" || rel.starts_with("toolpath/") || CORE_TEST_ONLY.contains(&rel.as_str()) { continue; }
        let clean = prod_code(&std::fs::read_to_string(&f).unwrap());
        for line in find_pattern(&clean, ".unwrap()") {
            core_hits.push(format!("src/{rel}:{line}"));
        }
    }

    let mut gui_hits = Vec::new();
    let mut gui_files = Vec::new();
    collect_rs(&gui_src(), &mut gui_files);
    gui_files.sort();
    for f in gui_files {
        let rel = f.strip_prefix(gui_src()).unwrap().to_string_lossy().replace('\\', "/");
        if GUI_TEST_ONLY.contains(&rel.as_str()) { continue; }
        let clean = prod_code(&std::fs::read_to_string(&f).unwrap());
        for line in find_pattern(&clean, ".unwrap()") {
            gui_hits.push(format!("gui/src/{rel}:{line}"));
        }
    }

    assert!(core_hits.is_empty(), "production .unwrap() in core outside src/toolpath.rs:\n{}", core_hits.join("\n"));
    assert!(gui_hits.is_empty(), "production .unwrap() in gui:\n{}", gui_hits.join("\n"));
}

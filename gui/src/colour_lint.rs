//! Interface colours come from the theme (`theme/`): a role of the tokens or of egui's `Visuals`, never a literal colour. This
//! test reads the GUI's code and counts the literal colours (`Color32::from_rgb(0x…`, `from_rgba_*`, `from_gray` with numbers)
//! of every file outside `theme/`, test modules left out. A file may keep the literals [`ALLOWED`] lists, each with its
//! reason: functional colours of the drawing and the 3D view (kept apart from branding on purpose), pictures of real
//! things, and flags. A new literal anywhere else, or one more in a listed file, fails with the place to fix.

/// The files that may hold literal colours: how many, and why.
const ALLOWED: &[(&str, usize, &str)] = &[
    (
        "canvas/render.rs",
        17,
        "the drawing's functional colours: cut sides, lead-ins, tabs, warnings on the sheet",
    ),
    (
        "view3d.rs",
        13,
        "the 3D preview's functional colours: cuts, rapids, the tool, markers",
    ),
    ("canvas/rulers.rs", 2, "the guide lines on the drawing"),
    ("canvas/measure.rs", 2, "the measuring tape on the drawing"),
    (
        "checkui.rs",
        1,
        "the red of a warning marker in the 3D preview",
    ),
    (
        "trace.rs",
        3,
        "the region and the traced outline drawn over a picture",
    ),
    ("picrelief.rs", 1, "the wood a relief is previewed on"),
    ("panels/flutecard.rs", 4, "a picture of a cutter in wood"),
    (
        "setup.rs",
        3,
        "a picture of a wooden ruler and a sheet of wood",
    ),
    ("widgets.rs", 4, "the language flags"),
];

/// `s` without the bodies of `#[cfg(test)] mod … { … }` blocks.
fn without_tests(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find("#[cfg(test)]") {
        let after = rest[at + "#[cfg(test)]".len()..].trim_start();
        let is_mod = after.starts_with("mod ") && {
            let line = after.lines().next().unwrap_or("");
            line.trim_end().ends_with('{')
        };
        out.push_str(&rest[..at]);
        if !is_mod {
            out.push_str("#[cfg(test)]");
            rest = &rest[at + "#[cfg(test)]".len()..];
            continue;
        }
        let open = at + rest[at..].find('{').unwrap_or(0);
        let mut depth = 0usize;
        let mut end = rest.len();
        for (i, c) in rest[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The lines (1-based, in the text given) of literal colours in `s`.
fn literal_colours(s: &str) -> Vec<usize> {
    let mut lines = Vec::new();
    for (n, line) in s.lines().enumerate() {
        for f in [
            "Color32::from_rgb(",
            "Color32::from_rgba_unmultiplied(",
            "Color32::from_rgba_premultiplied(",
            "Color32::from_gray(",
        ] {
            let mut from = 0;
            while let Some(i) = line[from..].find(f) {
                let arg = line[from + i + f.len()..].trim_start();
                if arg.starts_with(|c: char| c.is_ascii_digit()) {
                    lines.push(n + 1);
                }
                from += i + f.len();
            }
        }
    }
    lines
}

#[test]
fn interface_colours_come_from_the_theme() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                files.push(p);
            }
        }
    }
    let mut bad = Vec::new();
    let mut seen = Vec::new();
    for p in files {
        let rel = p
            .strip_prefix(&root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if rel.starts_with("theme/") || rel == "colour_lint.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        let found = literal_colours(&without_tests(&text));
        let allowed = ALLOWED.iter().find(|a| a.0 == rel);
        let max = allowed.map_or(0, |a| a.1);
        if found.len() > max {
            bad.push(format!(
                "{rel}: {} literal colour(s), {max} allowed (lines {:?} with test modules left out); use a theme role \
                 (`crate::theme::tokens(ctx)`, `ui.visuals()`, `crate::theme::status`)",
                found.len(),
                found
            ));
        }
        if allowed.is_some() {
            seen.push((rel, found.len()));
        }
    }
    for (rel, max, _) in ALLOWED {
        match seen.iter().find(|s| s.0 == *rel) {
            None => bad.push(format!("{rel} is in ALLOWED but is not a file of gui/src")),
            Some((_, n)) if n < max => bad.push(format!(
                "{rel} has {n} literal colour(s) now: lower its count in ALLOWED to {n}"
            )),
            _ => {}
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_lint_sees_literals_and_skips_tests_and_computed_colours() {
    let src = "let a = Color32::from_rgb(0x12, 3, 4);\nlet b = Color32::from_rgb(c.r(), 0, 0);\n\
               #[cfg(test)]\nmod tests {\n    fn f() { let c = Color32::from_gray(9); }\n}\nlet d = Color32::from_gray(7);\n";
    let found = literal_colours(&without_tests(src));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0], 1);
}

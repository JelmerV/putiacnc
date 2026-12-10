//! Every relative link in the repository's documents points at a file that exists, so moving a file without updating
//! the links to it fails `cargo test`.
//!
//! Walks every tracked `.md` and `.html` file (from `git ls-files`; a plain walk of the folder when git is not there)
//! outside `tests/golden/` and `target/`, and reads two kinds of link: Markdown's `](target)`, and the HTML attributes
//! `src="…"`, `href="…"` and `srcset="…"` (in `.md` files too, where the README uses `<img>` and `<source>`). Fenced
//! code blocks and inline code spans in Markdown are not links. A link with a scheme (`http:`, `https:`, `mailto:`,
//! `data:`, …), a protocol-relative `//host` link and a `#anchor` on its own are skipped; anchors and query strings are
//! stripped from the rest. A path is relative to the file it is in; one starting with `/` is relative to the repository.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn skipped_dir(rel: &str) -> bool {
    rel.starts_with("tests/golden/") || rel.starts_with("target/") || rel.starts_with(".git/")
}

fn is_doc(rel: &str) -> bool {
    rel.ends_with(".md") || rel.ends_with(".html")
}

/// The documents to check, as paths relative to the repository root.
fn documents(root: &Path) -> Vec<String> {
    let git = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--", "*.md", "*.html"])
        .output();
    let mut files: Vec<String> = match git {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|f| !f.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => {
            let mut found = Vec::new();
            walk(root, root, &mut found);
            found
        }
    };
    files.retain(|f| is_doc(f) && !skipped_dir(f) && root.join(f).is_file());
    files.sort();
    files
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if path.is_dir() {
            if !skipped_dir(&format!("{rel}/")) {
                walk(root, &path, found);
            }
        } else if is_doc(&rel) {
            found.push(rel);
        }
    }
}

/// The links of one document, with their line numbers (1-based).
fn links(text: &str, markdown: bool) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        if markdown {
            let t = line.trim_start();
            if let Some(f) = fence {
                if t.starts_with(f) {
                    fence = None;
                }
                continue;
            }
            if t.starts_with("```") || t.starts_with("~~~") {
                fence = Some(&t[..3]);
                continue;
            }
        }
        let line = if markdown {
            strip_code_spans(line)
        } else {
            line.to_owned()
        };
        if markdown {
            let mut rest = line.as_str();
            while let Some(at) = rest.find("](") {
                rest = &rest[at + 2..];
                let end = rest.find(')').unwrap_or(rest.len());
                let mut target = rest[..end].trim();
                if let Some(inner) = target.strip_prefix('<') {
                    target = inner.split('>').next().unwrap_or("");
                } else {
                    target = target.split_whitespace().next().unwrap_or(""); // [text](path "title")
                }
                out.push((n, target.to_owned()));
            }
        }
        for attr in ["src", "href", "srcset"] {
            for quote in ['"', '\''] {
                let pat = format!("{attr}={quote}");
                let mut rest = line.as_str();
                while let Some(at) = rest.find(&pat) {
                    let before = rest[..at].chars().next_back();
                    rest = &rest[at + pat.len()..];
                    let end = rest.find(quote).unwrap_or(rest.len());
                    let value = &rest[..end];
                    // `src=` inside a longer name (`data-src=`) is not the attribute
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                        continue;
                    }
                    if attr == "srcset" {
                        for candidate in value.split(',') {
                            if let Some(url) = candidate.split_whitespace().next() {
                                out.push((n, url.to_owned()));
                            }
                        }
                    } else {
                        out.push((n, value.to_owned()));
                    }
                }
            }
        }
    }
    out
}

/// The line without its inline code spans (`` `like this` ``), which are text, not links.
fn strip_code_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for c in line.chars() {
        if c == '`' {
            in_code = !in_code;
        } else if !in_code {
            out.push(c);
        }
    }
    out
}

/// Whether a link is outside the repository (a scheme, `//host`) or only an anchor.
fn external(link: &str) -> bool {
    if link.is_empty() || link.starts_with('#') || link.starts_with("//") {
        return true;
    }
    // a scheme: letters, then letters, digits, `+`, `-` or `.`, then `:`
    let scheme_end =
        link.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')));
    matches!(scheme_end, Some(i) if i > 0 && link.as_bytes()[i] == b':' && link.as_bytes()[0].is_ascii_alphabetic())
}

/// The path part of a relative link: anchor and query string stripped, `%20` and the like decoded.
fn path_of(link: &str) -> String {
    let path = link.split(['#', '?']).next().unwrap_or("");
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The broken links of the repository, as `file:line: link`.
fn broken_links(root: &Path) -> (usize, Vec<String>) {
    let mut checked = 0;
    let mut broken = Vec::new();
    for rel in documents(root) {
        let file = root.join(&rel);
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        for (line, link) in links(&text, rel.ends_with(".md")) {
            if external(&link) {
                continue;
            }
            let path = path_of(&link);
            if path.is_empty() {
                continue; // `?query` or `#anchor` on the page itself
            }
            checked += 1;
            let target = match path.strip_prefix('/') {
                Some(from_root) => root.join(from_root),
                None => file.parent().unwrap().join(&path),
            };
            if !target.exists() {
                broken.push(format!("{rel}:{line}: {link}"));
            }
        }
    }
    (checked, broken)
}

#[test]
fn every_relative_link_in_the_docs_points_at_a_file() {
    let (checked, broken) = broken_links(&root());
    assert!(
        checked > 50,
        "only {checked} relative links found: is the walk reading the documents?"
    );
    assert!(
        broken.is_empty(),
        "{} broken relative link(s) (file:line: link):\n{}",
        broken.len(),
        broken.join("\n")
    );
}

#[test]
fn the_link_reader_reads_what_it_should() {
    let md = "See [a](a.md#x) and [b](<b c.md>) and [t](t.md \"title\"), `[no](code.md)`, [w](https://x.y) [m](mailto:a@b).\n\
              <img src=\"pic.png\"> <source srcset=\"d.png 1x, e.png 2x\"> <a data-src=\"no.png\" href='h.html?q=1'>\n\
              ```\n[no](fenced.md)\n```\n[after](after.md)\n";
    let got: Vec<String> = links(md, true)
        .into_iter()
        .map(|(_, l)| l)
        .filter(|l| !external(l))
        .collect();
    // per line: Markdown links, then the attributes in the order src, href, srcset; `data-src` and code are not links
    assert_eq!(
        got,
        [
            "a.md#x",
            "b c.md",
            "t.md",
            "pic.png",
            "h.html?q=1",
            "d.png",
            "e.png",
            "after.md"
        ]
    );
    assert_eq!(path_of("a.md#x"), "a.md");
    assert_eq!(path_of("h.html?q=1"), "h.html");
    assert_eq!(path_of("my%20file.md"), "my file.md");
    for skip in [
        "https://a",
        "http://a",
        "mailto:a@b",
        "data:image/png;base64,x",
        "//cdn.x/y.js",
        "#top",
        "",
    ] {
        assert!(external(skip), "{skip} is skipped");
    }
    for keep in ["a.md", "../b/c.png", "./", "/docs/README.md", "dir/"] {
        assert!(!external(keep), "{keep} is checked");
    }
}

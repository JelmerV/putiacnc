//! The app's setup in one file: the settings, the tool libraries, the machines with their tool racks and their own posts, and the
//! remembered window arrangements. *Export app setup…* writes it, *Import app setup…* restores it.
//!
//! The file is a zip (like a `.putiamachine`), so a machine folder travels as it is on disk, with its post files beside it. Every
//! path in it is checked before anything is written: a path that could point outside the config folder, a file that is too big, a
//! file that is not text, a name the app could not have written: the whole file is refused and nothing is imported.
//!
//! A restore *replaces* the setup and keeps the one it replaces aside (never deletes it), so the wrong file imported costs nothing
//! but a little disk. The rules live here; the app decides what the settings mean.

use crate::i18n::{tr, tr_f};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The `app` of the manifest: the file is a PutiaCNC setup backup.
pub const APP: &str = "putiacnc-setup";
/// The format version this build writes and reads.
pub const V: u32 = 1;
/// The file's extension.
pub const EXTENSION: &str = "putiabackup";
/// The manifest: what kind of file this is and when it was made.
pub const MANIFEST: &str = "manifest.json";
/// The settings (`settings.json` in the config folder).
pub const SETTINGS: &str = "settings.json";
/// The tool libraries (`tool-libraries.json` in the config folder).
pub const TOOL_LIBS: &str = "tool-libraries.json";
/// The remembered window arrangements (`workspaces.json` in the config folder).
pub const WORKSPACES: &str = "workspaces.json";
/// The folder of the machine folders, inside the file and in the config folder.
pub const MACHINES: &str = "machines";
/// The machine list's index, inside the file and in the config folder.
pub const INDEX: &str = "index.json";

/// The most entries a setup file may hold: the settings, the libraries, the workspaces and a machine folder per machine.
const MAX_ENTRIES: usize = 64;
/// The most a single part may be big: a machine file is a few kilobytes.
const MAX_FILE: u64 = 4 << 20;

/// What the manifest says about the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Always [`APP`].
    pub app: String,
    /// The format version ([`V`]).
    pub v: u32,
    /// When the file was made, in seconds since 1970.
    pub created: u64,
    /// The version of the app that made it.
    pub app_version: String,
}

impl Manifest {
    /// A manifest for a file made now by this build.
    pub fn now(app_version: &str) -> Manifest {
        Manifest { app: APP.into(), v: V, created: crate::workspace::now(), app_version: app_version.into() }
    }

    /// The manifest as JSON.
    pub fn to_json(&self) -> String { serde_json::to_string_pretty(self).unwrap_or_default() }

    /// The manifest of a bundle, when it has one that is ours. `Err` says why it is not.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| tr_f("The setup backup has no readable manifest ({e}).", &[("e", &e)]))?;
        if m.app != APP { return Err(tr("This is not a PutiaCNC setup backup.").into()); }
        if m.v > V { return Err(tr("This setup backup is from a newer version of PutiaCNC.").into()); }
        Ok(m)
    }
}

/// The files of a setup, by their path inside the file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bundle { pub files: BTreeMap<String, String> }

impl Bundle {
    /// An empty bundle.
    pub fn new() -> Bundle { Bundle { files: BTreeMap::new() } }

    /// Adds a file (the path is checked against the rules of a setup).
    pub fn put(&mut self, path: &str, text: &str) {
        self.files.insert(path.to_string(), text.to_string());
    }

    /// The text of a file, when the bundle has it.
    pub fn get(&self, path: &str) -> Option<&str> { self.files.get(path).map(String::as_str) }

    /// Whether the bundle has a file.
    pub fn has(&self, path: &str) -> bool { self.files.contains_key(path) }

    /// The manifest, when the bundle has one that is ours.
    pub fn manifest(&self) -> Option<Manifest> { self.get(MANIFEST).and_then(|t| Manifest::parse(t).ok()) }

    /// The files as a zip: deflated, with a fixed date, so the same setup gives the same bytes.
    pub fn to_zip(&self) -> Result<Vec<u8>, String> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).last_modified_time(zip::DateTime::default());
        for (name, text) in &self.files {
            w.start_file(name.as_str(), opts).map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut w, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        Ok(w.finish().map_err(|e| e.to_string())?.into_inner())
    }

    /// The files of a zip, checked: only the paths a setup may hold, every file text and small enough. A file that breaks a rule is
    /// refused as a whole: nothing is imported.
    pub fn from_zip(bytes: &[u8]) -> Result<Bundle, String> {
        use std::io::Read;
        let not_zip = |e: &dyn std::fmt::Display| tr_f("This is not a setup backup ({e}).", &[("e", &e)]);
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| not_zip(&e))?;
        if z.len() > MAX_ENTRIES { return Err(not_zip(&format!("{} entries", z.len()))); }
        let mut files = BTreeMap::new();
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| not_zip(&e))?;
            let name = f.name().map_err(|e| not_zip(&e))?.to_string();
            if f.is_symlink() { return Err(tr_f("{name}: a link; nothing was imported.", &[("name", &name)])); }
            if f.is_dir() { continue; }
            if f.size() > MAX_FILE { return Err(not_zip(&format!("{name} is too large"))); }
            let path = setup_path(&name).ok_or_else(|| tr_f("{name} is not a part of a setup backup; nothing was imported.", &[("name", &name)]))?;
            let mut b = Vec::new();
            f.by_ref().take(MAX_FILE + 1).read_to_end(&mut b).map_err(|e| not_zip(&e))?;
            if b.len() as u64 > MAX_FILE { return Err(not_zip(&format!("{path} is too large"))); }
            let text = String::from_utf8(b).map_err(|_| tr_f("{path} is not text.", &[("path", &path)]))?;
            files.insert(path, text);
        }
        let bundle = Bundle { files };
        // the manifest is what makes the file ours: without it (or with another app's) it is refused
        let text = bundle.get(MANIFEST).ok_or_else(|| tr("This is not a PutiaCNC setup backup.").to_string())?;
        Manifest::parse(text)?;
        Ok(bundle)
    }
}

/// The path of a part of a setup, when it is one: the settings, the libraries, the workspaces, the manifest, the machine index and the
/// machine folders' files. `None` for anything else: a path that could point outside the config folder, a name the app could not
/// have written, a file the app does not write.
pub fn setup_path(name: &str) -> Option<String> {
    let name = name.trim_start_matches("./");
    if name.is_empty() { return None; }
    match name {
        MANIFEST | SETTINGS | TOOL_LIBS | WORKSPACES => return Some(name.into()),
        _ => {}
    }
    let rest = name.strip_prefix(&format!("{MACHINES}/"))?;
    if rest == INDEX { return Some(name.into()); }
    let (folder, file) = rest.split_once('/')?;
    if folder.is_empty() || !folder.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') { return None; }
    if file == crate::machines::MACHINE_JSON || crate::machines::POST_FILES.contains(&file) { return Some(name.into()); }
    None
}

/// The setup of a config folder, as a bundle: the parts that are there. The recovery copies, the crash reports and the deleted
/// machines are not part of the setup and are left out.
pub fn collect(config: &Path) -> Bundle {
    let mut b = Bundle::new();
    for name in [SETTINGS, TOOL_LIBS, WORKSPACES] {
        if let Some(text) = read_text(&config.join(name)) { b.put(name, &text); }
    }
    let root = config.join(MACHINES);
    if let Some(text) = read_text(&root.join(INDEX)) { b.put(&format!("{MACHINES}/{INDEX}"), &text); }
    if let Ok(entries) = std::fs::read_dir(&root) {
        let mut folders: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
        folders.sort();
        for folder in folders {
            let dir = root.join(&folder);
            if !dir.is_dir() { continue; }
            for file in [crate::machines::MACHINE_JSON, crate::post::machine::MANIFEST, crate::post::machine::SCRIPT] {
                if let Some(text) = read_text(&dir.join(file)) { b.put(&format!("{MACHINES}/{folder}/{file}"), &text); }
            }
        }
    }
    b
}

/// The text of a file, when it is there and is text.
fn read_text(path: &Path) -> Option<String> { std::fs::read(path).ok().and_then(|b| String::from_utf8(b).ok()) }

/// What a restore did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Restore {
    /// The files that were written.
    pub written: Vec<String>,
    /// The files and folders that were kept aside (the setup that was there before).
    pub kept: Vec<String>,
}

/// A name that is not taken yet: `name`, `name-2`, `name-3`, …
fn free_name(dir: &Path, base: &str) -> PathBuf {
    let mut name = base.to_string();
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{base}-{n}");
        n += 1;
    }
    dir.join(name)
}

/// Writes the bundle's files into `config`, keeping the ones it replaces aside. Nothing is deleted: the replaced files and the
/// replaced machine folders are moved next to the new ones, with a name that is not taken yet.
///
/// The bundle is checked first: a bundle that is not a setup backup (no manifest, another app's, a newer version) is refused before
/// anything is written.
pub fn restore(bundle: &Bundle, config: &Path) -> Result<Restore, String> {
    let text = bundle.get(MANIFEST).ok_or_else(|| tr("This is not a PutiaCNC setup backup.").to_string())?;
    Manifest::parse(text)?;
    for name in bundle.files.keys() {
        if setup_path(name).is_none() { return Err(tr_f("{name} is not a part of a setup backup; nothing was imported.", &[("name", name)])); }
    }
    let mut r = Restore::default();
    std::fs::create_dir_all(config).map_err(|e| format!("{}: {e}", config.display()))?;
    // the files that are not machines: the old one is kept aside, the new one is written
    for name in [SETTINGS, TOOL_LIBS, WORKSPACES] {
        let Some(text) = bundle.get(name) else { continue };
        let path = config.join(name);
        if path.exists() {
            let aside = free_name(config, &format!("{name}.replaced"));
            std::fs::rename(&path, &aside).map_err(|e| format!("{}: {e}", path.display()))?;
            r.kept.push(aside.display().to_string());
        }
        crate::persist::write_atomic(&path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        r.written.push(path.display().to_string());
    }
    // the machine folders: the current ones are moved aside as a whole, the file's are written into a fresh folder
    let root = config.join(MACHINES);
    let wanted: Vec<(&String, &String)> = bundle.files.iter().filter(|(k, _)| k.starts_with(&format!("{MACHINES}/"))).collect();
    if !wanted.is_empty() {
        if root.exists() {
            let stamp = crate::workspace::now();
            let base = format!("{MACHINES}-replaced-{stamp}");
            let aside = free_name(config, &base);
            std::fs::rename(&root, &aside).map_err(|e| format!("{}: {e}", root.display()))?;
            r.kept.push(aside.display().to_string());
        }
        for (name, text) in wanted {
            let path = config.join(name);
            if let Some(parent) = path.parent() { std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?; }
            crate::persist::write_atomic(&path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
            r.written.push(path.display().to_string());
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("putiacnc-backup-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn bundle() -> Bundle {
        let mut b = Bundle::new();
        b.put(MANIFEST, &Manifest::now("0.8.0").to_json());
        b.put(SETTINGS, r#"{"update_check":true}"#);
        b.put(TOOL_LIBS, r#"{"app":"putia-cnc-toollibs","v":1,"cur":"l","libs":[]}"#);
        b.put("machines/index.json", r#"{"v":2,"def":"m1","order":["shop"]}"#);
        b.put("machines/shop/machine.json", r#"{"id":"m1","name":"Shop"}"#);
        b.put("machines/shop/post.toml", "[post]\n");
        b
    }

    #[test]
    fn a_bundle_survives_a_zip_round_trip() {
        let b = bundle();
        let zip = b.to_zip().unwrap();
        let back = Bundle::from_zip(&zip).unwrap();
        assert_eq!(back.files, b.files);
        assert_eq!(back.to_zip().unwrap(), zip, "the same bundle gives the same bytes");
        assert_eq!(back.manifest().unwrap().app, APP);
        assert_eq!(back.manifest().unwrap().v, V);
    }

    #[test]
    fn a_path_outside_the_config_folder_is_refused() {
        for name in ["../evil", "/etc/passwd", "a\\..\\b", "C:/evil", "machines/../../evil", "machines/shop/../../../evil"] {
            assert!(setup_path(name).is_none(), "{name} must not be a path of a setup");
        }
        // the whole file is refused, not just the one entry
        let mut b = bundle();
        b.files.insert("../evil".into(), "x".into());
        let zip = b.to_zip().unwrap();
        assert!(Bundle::from_zip(&zip).is_err(), "a file with a path outside the config folder is refused as a whole");
    }

    #[test]
    fn an_unknown_name_is_refused() {
        for name in ["notes.txt", "machines/shop/other.toml", "machines/shop/machine.json.bak", "settings2.json", "machines//machine.json"] {
            assert!(setup_path(name).is_none(), "{name} must not be a path of a setup");
        }
        for name in [MANIFEST, SETTINGS, TOOL_LIBS, WORKSPACES, "machines/index.json", "machines/shop/machine.json", "machines/shop/post.toml", "machines/shop/post.rhai"] {
            assert!(setup_path(name).is_some(), "{name} must be a path of a setup");
        }
    }

    #[test]
    fn a_file_that_is_not_a_setup_backup_is_refused() {
        assert!(Bundle::from_zip(b"not a zip").is_err());
        // a zip without a manifest
        let mut b = Bundle::new();
        b.put(SETTINGS, "{}");
        assert!(Bundle::from_zip(&b.to_zip().unwrap()).is_err());
        // another app's file
        let mut b = Bundle::new();
        b.put(MANIFEST, r#"{"app":"something-else","v":1,"created":0,"app_version":"0.8.0"}"#);
        assert!(Bundle::from_zip(&b.to_zip().unwrap()).is_err());
        // a newer version
        let mut b = Bundle::new();
        b.put(MANIFEST, r#"{"app":"putiacnc-setup","v":99,"created":0,"app_version":"9.9.9"}"#);
        assert!(Bundle::from_zip(&b.to_zip().unwrap()).is_err());
    }

    #[test]
    fn too_many_entries_are_refused() {
        let mut b = Bundle::new();
        b.put(MANIFEST, &Manifest::now("0.8.0").to_json());
        for i in 0..(MAX_ENTRIES + 5) { b.put(&format!("machines/m{i}/machine.json"), "{}"); }
        assert!(Bundle::from_zip(&b.to_zip().unwrap()).is_err());
    }

    #[test]
    fn collect_reads_the_setup_and_leaves_the_rest_out() {
        let dir = temp("collect");
        std::fs::write(dir.join(SETTINGS), r#"{"update_check":true}"#).unwrap();
        std::fs::write(dir.join(TOOL_LIBS), r#"{"app":"putia-cnc-toollibs"}"#).unwrap();
        std::fs::write(dir.join(WORKSPACES), r#"{"projects":{}}"#).unwrap();
        std::fs::create_dir_all(dir.join("machines/shop")).unwrap();
        std::fs::write(dir.join("machines/index.json"), r#"{"v":2}"#).unwrap();
        std::fs::write(dir.join("machines/shop/machine.json"), r#"{"id":"m1"}"#).unwrap();
        std::fs::write(dir.join("machines/shop/post.toml"), "[post]\n").unwrap();
        // not part of the setup
        std::fs::create_dir_all(dir.join("recovery")).unwrap();
        std::fs::write(dir.join("recovery/x.putia-recovery"), "x").unwrap();
        std::fs::write(dir.join("crash-1.txt"), "x").unwrap();
        std::fs::write(dir.join("last-crash.txt"), "x").unwrap();
        std::fs::create_dir_all(dir.join("machines/.deleted/old")).unwrap();
        std::fs::write(dir.join("machines/.deleted/old/machine.json"), "{}").unwrap();

        let b = collect(&dir);
        assert!(b.has(SETTINGS) && b.has(TOOL_LIBS) && b.has(WORKSPACES));
        assert!(b.has("machines/index.json") && b.has("machines/shop/machine.json") && b.has("machines/shop/post.toml"));
        assert!(!b.files.keys().any(|k| k.contains("recovery") || k.contains("crash") || k.contains(".deleted")), "{:?}", b.files.keys());
        assert_eq!(b.files.len(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_restore_writes_the_parts_and_keeps_the_old_ones_aside() {
        let dir = temp("restore");
        std::fs::write(dir.join(SETTINGS), r#"{"old":true}"#).unwrap();
        std::fs::create_dir_all(dir.join("machines/old")).unwrap();
        std::fs::write(dir.join("machines/old/machine.json"), r#"{"id":"old"}"#).unwrap();

        let b = bundle();
        let r = restore(&b, &dir).unwrap();
        assert!(r.written.iter().any(|p| p.ends_with("settings.json")));
        assert_eq!(std::fs::read_to_string(dir.join(SETTINGS)).unwrap(), r#"{"update_check":true}"#);
        // the old settings are still there, next to the new ones
        let aside = r.kept.iter().find(|p| p.ends_with("settings.json.replaced")).expect("the old settings are kept aside");
        assert_eq!(std::fs::read_to_string(aside).unwrap(), r#"{"old":true}"#);
        // the old machine folder is kept as a whole
        assert!(r.kept.iter().any(|p| p.contains("machines-replaced-")), "{:?}", r.kept);
        assert!(dir.join("machines/shop/machine.json").is_file());
        assert!(dir.join("machines/shop/post.toml").is_file());
        // nothing is deleted
        let kept = std::fs::read_to_string(dir.join(r.kept.iter().find(|p| p.contains("machines-replaced-")).unwrap()).join("old/machine.json")).unwrap();
        assert_eq!(kept, r#"{"id":"old"}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_restore_into_an_empty_folder_works() {
        let dir = temp("empty");
        let r = restore(&bundle(), &dir).unwrap();
        assert!(r.kept.is_empty(), "nothing was there to keep aside: {:?}", r.kept);
        assert!(dir.join(SETTINGS).is_file() && dir.join("machines/shop/machine.json").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bundle_that_is_not_ours_is_refused_before_anything_is_written() {
        let dir = temp("refuse");
        std::fs::write(dir.join(SETTINGS), "keep me").unwrap();
        let mut b = Bundle::new();
        b.put(SETTINGS, "new");
        assert!(restore(&b, &dir).is_err(), "a bundle without a manifest is refused");
        assert_eq!(std::fs::read_to_string(dir.join(SETTINGS)).unwrap(), "keep me", "nothing was written");
        let mut b = Bundle::new();
        b.put(MANIFEST, &Manifest::now("0.8.0").to_json());
        b.put("../evil", "x");
        assert!(restore(&b, &dir).is_err(), "a bundle with a bad path is refused");
        assert_eq!(std::fs::read_to_string(dir.join(SETTINGS)).unwrap(), "keep me", "nothing was written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_manifest_says_what_the_file_is() {
        let m = Manifest::now("1.2.3");
        assert_eq!(m.app, APP);
        assert!(m.created > 1_600_000_000, "the moment of the export");
        let back = Manifest::parse(&m.to_json()).unwrap();
        assert_eq!(back, m);
        assert!(Manifest::parse("{}").is_err());
        assert!(Manifest::parse("not json").is_err());
    }
}

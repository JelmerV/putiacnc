//! The app's setup in one file: the settings, the tool libraries, the machines with their tool racks and their own posts, and the
//! remembered window arrangements. *Export app setup…* writes it, *Import app setup…* restores it.
//!
//! The file is a zip (like a `.patiomachine`), so a machine folder travels as it is on disk, with its post files beside it. Every
//! path in it is checked before anything is written: a path that could point outside the config folder, a file that is too big, a
//! file that is not text, a name the app could not have written: the whole file is refused and nothing is imported.
//!
//! A restore stages the included parts together and retains the parts it replaces. The journal allows an interrupted replacement
//! to be rolled back before the next launch loads any configuration. The GUI decides what its settings mean.

use crate::i18n::{tr, tr_f};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The `app` of the manifest: the file is a PatioCNC setup backup.
pub const APP: &str = "patiocnc-setup";
/// The format version this build writes and reads.
pub const V: u32 = 1;
/// The file's extension.
pub const EXTENSION: &str = "patiobackup";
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
const MAX_ARCHIVE: u64 = 40 << 20;
const MAX_TOTAL: u64 = 32 << 20;
const PARTS: [&str; 4] = [SETTINGS, TOOL_LIBS, WORKSPACES, MACHINES];
const MACHINE_INDEX: &str = "machines/index.json";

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
        Manifest {
            app: APP.into(),
            v: V,
            created: crate::workspace::now(),
            app_version: app_version.into(),
        }
    }

    /// The manifest as JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The manifest of a bundle, when it has one that is ours. `Err` says why it is not.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| {
            tr_f(
                "The setup backup has no readable manifest ({e}).",
                &[("e", &e)],
            )
        })?;
        // compat(L-PUTIA-06): a PutiaCNC setup backup restores like one of PatioCNC's
        if crate::legacy::current_tag(&m.app) != APP {
            return Err(tr("This is not a PatioCNC setup backup.").into());
        }
        if m.v > V {
            return Err(tr("This setup backup is from a newer version of PatioCNC.").into());
        }
        Ok(m)
    }
}

/// The files of a setup, by their path inside the file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bundle {
    pub files: BTreeMap<String, String>,
}

impl Bundle {
    /// An empty bundle.
    pub fn new() -> Bundle {
        Bundle {
            files: BTreeMap::new(),
        }
    }

    /// Adds a file (the path is checked against the rules of a setup).
    pub fn put(&mut self, path: &str, text: &str) {
        self.files.insert(path.to_string(), text.to_string());
    }

    /// The text of a file, when the bundle has it.
    pub fn get(&self, path: &str) -> Option<&str> {
        self.files.get(path).map(String::as_str)
    }

    /// Whether the bundle has a file.
    pub fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// The manifest, when the bundle has one that is ours.
    pub fn manifest(&self) -> Option<Manifest> {
        self.get(MANIFEST).and_then(|t| Manifest::parse(t).ok())
    }

    /// The files as a zip: deflated, with a fixed date, so the same setup gives the same bytes.
    pub fn to_zip(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        self.encode_zip()
    }

    fn encode_zip(&self) -> Result<Vec<u8>, String> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        for (name, text) in &self.files {
            w.start_file(name.as_str(), opts)
                .map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut w, text.as_bytes()).map_err(|e| e.to_string())?;
        }
        let bytes = w.finish().map_err(|e| e.to_string())?.into_inner();
        check_archive_size(bytes.len() as u64)?;
        Ok(bytes)
    }

    /// The files of a zip, checked: only the paths a setup may hold, every file text and small enough. A file that breaks a rule is
    /// refused as a whole: nothing is imported.
    pub fn from_zip(bytes: &[u8]) -> Result<Bundle, String> {
        check_archive_size(bytes.len() as u64)?;
        let not_zip =
            |e: &dyn std::fmt::Display| tr_f("This is not a setup backup ({e}).", &[("e", &e)]);
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| not_zip(&e))?;
        if zip.len() > MAX_ENTRIES || zip.has_duplicate_names() {
            return Err(not_zip(&"too many entries or duplicate names"));
        }
        zip.validate_header_consistency().map_err(|e| not_zip(&e))?;
        let mut files = BTreeMap::new();
        let mut paths = BTreeMap::new();
        let mut total = 0;
        for i in 0..zip.len() {
            let file = zip.by_index(i).map_err(|e| not_zip(&e))?;
            let name = file.name().map_err(|e| not_zip(&e))?.to_string();
            if file.is_dir()
                || file.is_symlink()
                || file
                    .unix_mode()
                    .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000))
            {
                return Err(format!("{name}: expected a regular file"));
            }
            check_path(&name, &mut paths)?;
            let limit = MAX_FILE.min(MAX_TOTAL - total);
            let size = file.size();
            if size > limit {
                return Err(size_error(&name));
            }
            let text = read_limited(file, size, &name)?;
            if text.len() as u64 != size {
                return Err(format!("{name}: incorrect entry size"));
            }
            total += size;
            files.insert(name, text);
        }
        let bundle = Bundle { files };
        bundle.validate()?;
        Ok(bundle)
    }

    /// Reads an archive with a bound on the actual bytes read, even if the file grows.
    pub fn read_zip(path: &Path) -> Result<Self, String> {
        let meta = at(path, fs::metadata(path))?;
        if !meta.is_file() {
            return Err(format!("{}: expected a regular file", path.display()));
        }
        check_archive_size(meta.len())?;
        let file = at(path, fs::File::open(path))?;
        let mut bytes = Vec::new();
        file.take(MAX_ARCHIVE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_zip(&bytes)
    }

    /// Checks the shared archive rules and parses core configuration components.
    /// The GUI additionally parses settings with its own Settings type.
    pub fn validate(&self) -> Result<(), String> {
        if self.files.len() > MAX_ENTRIES {
            return Err(size_error("entry count"));
        }
        let mut paths = BTreeMap::new();
        let mut total = 0;
        for (name, text) in &self.files {
            check_path(name, &mut paths)?;
            let size = text.len() as u64;
            if size > MAX_FILE.min(MAX_TOTAL - total) {
                return Err(size_error(name));
            }
            total += size;
        }
        Manifest::parse(
            self.get(MANIFEST)
                .ok_or_else(|| tr("This is not a PatioCNC setup backup.").to_string())?,
        )?;
        if PARTS.iter().all(|part| !self.includes(part)) {
            return Err("The setup backup contains no configuration components.".into());
        }
        if let Some(text) = self.get(SETTINGS) {
            parse_json::<serde_json::Map<String, serde_json::Value>>(SETTINGS, text)?;
        }
        self.tool_libs()?;
        self.workspaces()?;
        self.validate_machines()
    }

    /// Whether this part is present and will replace the old part.
    pub fn includes(&self, part: &str) -> bool {
        if part == MACHINES {
            self.files.keys().any(|name| name.starts_with("machines/"))
        } else {
            self.has(part)
        }
    }

    /// Parses the tool store and checks the IDs the normal loader would otherwise repair.
    pub fn tool_libs(&self) -> Result<Option<crate::toollib::ToolLibs>, String> {
        let Some(text) = self.get(TOOL_LIBS) else {
            return Ok(None);
        };
        let mut libs =
            crate::toollib::ToolLibs::parse_json(text).map_err(|e| format!("{TOOL_LIBS}: {e}"))?;
        if libs.v != 1 || !libs.libs.iter().any(|lib| lib.id == libs.cur) {
            return Err(format!(
                "{TOOL_LIBS}: invalid version or current library reference"
            ));
        }
        let mut library_ids = BTreeSet::new();
        for lib in &libs.libs {
            if lib.id.is_empty() || !library_ids.insert(&lib.id) {
                return Err(format!("{TOOL_LIBS}: missing or duplicate library ID"));
            }
            let mut tool_ids = BTreeSet::new();
            if lib.tools.is_empty()
                || lib
                    .tools
                    .iter()
                    .any(|tool| tool.id.is_empty() || !tool_ids.insert(&tool.id))
            {
                return Err(format!(
                    "{TOOL_LIBS}: no tools, or missing or duplicate tool IDs in {}",
                    lib.name
                ));
            }
        }
        libs.repair();
        Ok(Some(libs))
    }

    /// Parses the remembered workspace layouts.
    pub fn workspaces(&self) -> Result<Option<crate::workspace::Store>, String> {
        self.get(WORKSPACES)
            .map(|text| parse_json(WORKSPACES, text))
            .transpose()
    }

    fn read_installed(&self, config: &Path) -> Result<Self, String> {
        let mut installed = Bundle::new();
        for (name, expected) in &self.files {
            if name == MANIFEST {
                continue;
            }
            let path = config.join(name);
            let actual = read_limited(
                at(&path, fs::File::open(&path))?,
                expected.len() as u64,
                name,
            )?;
            if actual != *expected {
                return Err(format!("{name}: restored content differs from the backup"));
            }
            installed.files.insert(name.clone(), actual);
        }
        Ok(installed)
    }

    fn validate_machines(&self) -> Result<(), String> {
        use crate::{machines, post::machine as post};
        let index = self
            .get(MACHINE_INDEX)
            .map(|text| parse_json::<machines::Index>(MACHINE_INDEX, text))
            .transpose()?;
        let mut folders = BTreeSet::new();
        for path in self.files.keys() {
            if let Some((folder, _)) = path
                .strip_prefix("machines/")
                .and_then(|path| path.split_once('/'))
            {
                folders.insert(folder);
            }
        }
        let mut ids = BTreeSet::new();
        for folder in &folders {
            let label = format!("{MACHINES}/{folder}");
            let json = self
                .get(&format!("{label}/{}", machines::MACHINE_JSON))
                .ok_or_else(|| format!("{label}: missing {}", machines::MACHINE_JSON))?;
            let posts = machines::POST_FILES
                .into_iter()
                .filter_map(|file| {
                    self.get(&format!("{label}/{file}"))
                        .map(|text| (file.to_string(), text.to_string()))
                })
                .collect();
            let (machine, _) = machines::parse_folder(json, folder, &label, posts)?;
            post::for_machine(&machine)?;
            if let Some(package) = machine
                .post_package
                .as_ref()
                .filter(|_| machine.post.as_deref() != Some("local"))
            {
                post::load_package(package).map_err(|e| e.to_string())?;
            }
            if !ids.insert(machine.id.clone()) {
                return Err(format!("{label}: duplicate machine id {}", machine.id));
            }
        }
        if let Some(index) = index {
            let order: BTreeSet<&str> = index.order.iter().map(String::as_str).collect();
            if index.v != 2
                || order.len() != index.order.len()
                || !order.is_subset(&folders)
                || (!index.def.is_empty() && !ids.contains(&index.def))
            {
                return Err(format!(
                    "{MACHINE_INDEX}: invalid version, folder order or default machine reference"
                ));
            }
        }
        Ok(())
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(name: &str, text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| format!("{name}: {e}"))
}

fn size_error(name: &str) -> String {
    format!("{name}: setup backup size limit exceeded")
}

fn check_archive_size(size: u64) -> Result<(), String> {
    if size > MAX_ARCHIVE {
        Err(size_error("archive"))
    } else {
        Ok(())
    }
}

fn read_limited(input: impl Read, limit: u64, name: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    input
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    if bytes.len() as u64 > limit {
        return Err(size_error(name));
    }
    String::from_utf8(bytes).map_err(|e| format!("{name}: {e}"))
}

fn check_path(name: &str, paths: &mut BTreeMap<String, String>) -> Result<(), String> {
    setup_path(name).ok_or_else(|| format!("{name}: unexpected setup backup path"))?;
    let mut insert = |path: &str| match paths.entry(path.to_ascii_lowercase()) {
        std::collections::btree_map::Entry::Vacant(e) => {
            e.insert(path.to_string());
            Ok(())
        }
        std::collections::btree_map::Entry::Occupied(e) if path != name && e.get() == path => {
            Ok(())
        }
        _ => Err(format!("{name}: duplicate path or filename collision")),
    };
    if let Some((dir, _)) = name.rsplit_once('/') {
        insert(dir)?;
    }
    insert(name)
}

/// The path of a part of a setup, when it is one: the settings, the libraries, the workspaces, the manifest, the machine index and the
/// machine folders' files. `None` for anything else: a path that could point outside the config folder, a name the app could not
/// have written, a file the app does not write.
pub fn setup_path(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    match name {
        MANIFEST | SETTINGS | TOOL_LIBS | WORKSPACES => return Some(name.into()),
        _ => {}
    }
    let rest = name.strip_prefix("machines/")?;
    if rest == INDEX {
        return Some(name.into());
    }
    let (folder, file) = rest.split_once('/')?;
    let stem = folder.split('.').next()?.to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
        });
    if folder.is_empty()
        || folder.len() > 255
        || folder.starts_with('.')
        || folder.ends_with('.')
        || folder.eq_ignore_ascii_case(INDEX)
        || reserved
        || !folder
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    {
        return None;
    }
    if file == crate::machines::MACHINE_JSON || crate::machines::POST_FILES.contains(&file) {
        return Some(name.into());
    }
    None
}

/// The setup of a config folder, as a bundle: the parts that are there. The recovery copies, the crash reports and the deleted
/// machines are not part of the setup and are left out.
pub fn collect(config: &Path) -> Result<Bundle, String> {
    collect_parts(config, true)
}

/// Saves the in-memory machine list to a snapshot while retaining its current on-disk posts.
pub fn snapshot_machines(
    config: &Path,
    snapshot: &Path,
    store: &crate::machines::Store,
    machines: &crate::machines::Machines,
) -> Result<(), String> {
    let bundle = collect_parts(config, false)?;
    for (name, text) in bundle.files {
        stage_file(&snapshot.join(name), text.as_bytes())?;
    }
    let mut store = store.clone();
    store.relocate(snapshot);
    let mut machines = machines.clone();
    machines.repair();
    store.save(&mut machines)
}

fn collect_parts(config: &Path, include_other_parts: bool) -> Result<Bundle, String> {
    let mut bundle = Bundle::new();
    let mut total = 0;
    let mut paths = BTreeMap::new();
    let mut add = |name: &str| -> Result<(), String> {
        let path = config.join(name);
        let Some(meta) = metadata(&path)? else {
            return Ok(());
        };
        if !regular(&meta, false) {
            return Err(format!("{}: expected a regular file", path.display()));
        }
        check_path(name, &mut paths)?;
        let limit = MAX_FILE.min(MAX_TOTAL - total);
        if meta.len() > limit || bundle.files.len() >= MAX_ENTRIES - 1 {
            return Err(size_error(name));
        }
        let text = read_limited(
            at(&path, fs::File::open(&path))?,
            limit,
            &path.display().to_string(),
        )?;
        total += text.len() as u64;
        bundle.files.insert(name.to_string(), text);
        Ok(())
    };
    if include_other_parts {
        for name in [SETTINGS, TOOL_LIBS, WORKSPACES] {
            add(name)?;
        }
    }
    let root = config.join(MACHINES);
    if let Some(meta) = metadata(&root)? {
        if !regular(&meta, true) {
            return Err(format!("{}: expected a directory", root.display()));
        }
        add(MACHINE_INDEX)?;
        for entry in at(&root, fs::read_dir(&root))? {
            let entry = at(&root, entry)?;
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let meta = at(&path, fs::symlink_metadata(&path))?;
            if !regular(&meta, true) && !regular(&meta, false) {
                return Err(format!(
                    "{}: expected a regular file or directory",
                    path.display()
                ));
            }
            if !meta.is_dir() {
                continue;
            }
            let folder = name
                .to_str()
                .ok_or_else(|| format!("{}: filename is not UTF-8", path.display()))?;
            for file in
                std::iter::once(crate::machines::MACHINE_JSON).chain(crate::machines::POST_FILES)
            {
                add(&format!("{MACHINES}/{folder}/{file}"))?;
            }
        }
    }
    Ok(bundle)
}

fn at<T>(path: &Path, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{}: {e}", path.display()))
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn regular(meta: &fs::Metadata, directory: bool) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reparse points include junctions, which are not reported as symlinks.
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    }
}

fn stage_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| format!("{}: staged file has no parent directory", path.display()))?;
    at(parent, fs::create_dir_all(parent))?;
    at(path, crate::persist::write_atomic(path, bytes))
}

/// What a restore did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Restore {
    /// The files that were written.
    pub written: Vec<String>,
    /// The files and folders that were kept aside.
    pub kept: Vec<String>,
    /// Location of the original files and captured in-memory values, when retained.
    pub recovery_dir: Option<PathBuf>,
}

const JOURNAL: &str = ".setup-restore";
const PLAN: &str = "plan.json";
const STAGED: &str = "new";
const PREVIOUS: &str = "previous";

fn restore_lock(config: &Path) -> Result<crate::persist::FileLock, String> {
    let path = config.join(".setup-restore.lock");
    crate::persist::try_lock_file(&path).map_err(|e| {
        format!(
            "{}: could not lock setup restoration ({e}). Close any other restore and try again.",
            path.display()
        )
    })
}

fn rename(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|e| format!("{} → {}: {e}", from.display(), to.display()))
}

fn unused_path(config: &Path, base: &str) -> Result<PathBuf, String> {
    for n in 1.. {
        let path = config.join(format!("{base}-{n}"));
        if metadata(&path)?.is_none() {
            return Ok(path);
        }
    }
    unreachable!()
}

fn rollback(config: &Path, journal: &Path) -> Result<(), String> {
    let plan = journal.join(PLAN);
    if metadata(&plan)?.is_some() {
        let parts: Vec<String> = parse_json(PLAN, &at(&plan, fs::read_to_string(&plan))?)?;
        if parts.is_empty()
            || parts.iter().any(|name| !PARTS.contains(&name.as_str()))
            || parts.iter().collect::<BTreeSet<_>>().len() != parts.len()
        {
            return Err("Invalid setup restore plan.".into());
        }
        for name in parts.iter().rev() {
            let staged = journal.join(STAGED).join(name);
            let previous = journal.join(PREVIOUS).join(name);
            let active = config.join(name);
            // After moving the new part back to staging, repeating this step is safe.
            if metadata(&staged)?.is_none() {
                rename(&active, &staged)?;
            }
            if metadata(&previous)?.is_some() {
                if metadata(&active)?.is_some() {
                    return Err(format!(
                        "{} was changed during restoration",
                        active.display()
                    ));
                }
                rename(&previous, &active)?;
            }
        }
    }
    Ok(())
}

fn finish_rollback(config: &Path, journal: &Path, interrupted: bool) -> Result<PathBuf, String> {
    // Move the marker away before cleanup. Interruption during deletion must not replay rollback.
    let base = if interrupted {
        "setup-recovered"
    } else {
        ".setup-restore-discarded"
    };
    let finished = unused_path(config, base)?;
    rename(journal, &finished)?;
    if interrupted {
        let _ = fs::remove_dir_all(finished.join(STAGED));
    } else {
        let _ = fs::remove_dir_all(&finished);
    }
    Ok(finished)
}

fn recovery_error(journal: &Path, error: &str) -> String {
    format!("Could not recover the previous setup: {error}. Keep {} and close other PatioCNC windows. Resolve the filesystem error and restart PatioCNC to retry.",
        journal.display())
}

/// Rolls back an interrupted restore before the application reads or writes its settings.
/// The returned location retains the captured in-memory values.
pub fn recover(config: &Path) -> Result<Option<PathBuf>, String> {
    let journal = config.join(JOURNAL);
    if metadata(&journal)?.is_none() {
        return Ok(None);
    }
    let _lock = restore_lock(config)?;
    let Some(meta) = metadata(&journal)? else {
        return Ok(None);
    };
    if !regular(&meta, true) {
        return Err(recovery_error(&journal, "expected a recovery directory"));
    }
    rollback(config, &journal)
        .and_then(|()| finish_rollback(config, &journal, true))
        .map(Some)
        .map_err(|e| recovery_error(&journal, &e))
}

/// Checks whether a pending recovery requires an application restart.
pub fn ensure_ready(config: &Path) -> Result<(), String> {
    let journal = config.join(JOURNAL);
    if metadata(&journal)?.is_some() {
        return Err(format!("Setup restoration is pending in {}. Close other PatioCNC windows and restart to recover.", journal.display()));
    }
    Ok(())
}

/// Restores the included parts. Absent parts retain their live values.
pub fn restore(bundle: &Bundle, config: &Path) -> Result<Restore, String> {
    restore_and_load(bundle, config, |_| Ok(()), |_, _| Ok(())).map(|(restored, ())| restored)
}

/// Loads the replacement while the old setup is still available for rollback.
/// The callbacks must leave application state untouched until this returns successfully.
pub fn restore_and_load<T>(
    bundle: &Bundle,
    config: &Path,
    preserve: impl FnOnce(&Path) -> Result<(), String>,
    load: impl FnOnce(&Path, &Bundle) -> Result<T, String>,
) -> Result<(Restore, T), String> {
    bundle.validate()?;
    at(config, fs::create_dir_all(config))?;
    let _lock = restore_lock(config)?;
    ensure_ready(config)?;
    let parts: Vec<_> = PARTS
        .into_iter()
        .filter(|name| bundle.includes(name))
        .collect();
    for &name in &parts {
        let path = config.join(name);
        if metadata(&path)?.is_some_and(|meta| !regular(&meta, name == MACHINES)) {
            return Err(format!("{}: unexpected file type", path.display()));
        }
    }
    let journal = config.join(JOURNAL);
    let staged = journal.join(STAGED);
    let previous = journal.join(PREVIOUS);
    at(&journal, fs::create_dir(&journal))?;
    let result = (|| {
        at(&previous, fs::create_dir(&previous))?;
        let mut restored = Restore::default();
        for (name, text) in &bundle.files {
            if name == MANIFEST {
                continue;
            }
            let path = staged.join(name);
            stage_file(&path, text.as_bytes())?;
            restored
                .written
                .push(config.join(name).display().to_string());
        }
        let unsaved = journal.join("unsaved");
        at(&unsaved, fs::create_dir(&unsaved))?;
        preserve(&unsaved)?;
        let plan = journal.join(PLAN);
        at(
            &plan,
            crate::persist::write_atomic(
                &plan,
                &serde_json::to_vec(&parts).map_err(|e| e.to_string())?,
            ),
        )?;
        let retained = unused_path(
            config,
            &format!("setup-replaced-{}", crate::workspace::now()),
        )?;
        for name in parts {
            let active = config.join(name);
            if metadata(&active)?.is_some() {
                rename(&active, &previous.join(name))?;
                restored
                    .kept
                    .push(retained.join(PREVIOUS).join(name).display().to_string());
            }
            rename(&staged.join(name), &active)?;
        }
        let installed = bundle.read_installed(config)?;
        let loaded = load(config, &installed)?;
        if at(&unsaved, fs::read_dir(&unsaved))?.next().is_some() {
            restored
                .kept
                .push(retained.join("unsaved").display().to_string());
        }
        rename(&journal, &retained)?;
        if restored.kept.is_empty() {
            let _ = fs::remove_dir_all(retained);
        } else {
            restored.recovery_dir = Some(retained);
        }
        Ok((restored, loaded))
    })();
    match result {
        Ok(value) => Ok(value),
        Err(error) => match rollback(config, &journal)
            .and_then(|()| finish_rollback(config, &journal, false))
        {
            Ok(_) => Err(error),
            Err(rollback) => Err(format!("{error}. {}", recovery_error(&journal, &rollback))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("patiocnc-backup-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn bundle() -> Bundle {
        let mut b = Bundle::new();
        b.put(MANIFEST, &Manifest::now("0.8.0").to_json());
        b.put(SETTINGS, r#"{"update_check":true}"#);
        b.put(TOOL_LIBS, &crate::toollib::ToolLibs::default().to_json());
        b.put(
            "machines/index.json",
            r#"{"v":2,"def":"m1","order":["shop"]}"#,
        );
        b.put(
            "machines/shop/machine.json",
            &crate::machines::machine_json(&crate::model::Machine {
                id: "m1".into(),
                name: "Shop".into(),
                ..Default::default()
            }),
        );
        b
    }

    #[test]
    fn rejects_special_machine_folder_names() {
        for name in [".", "..", ".deleted", "CON", "LPT1.foo", "shop."] {
            assert!(
                setup_path(&format!("machines/{name}/machine.json")).is_none(),
                "{name}"
            );
        }
    }

    #[test]
    fn refuses_malformed_components_before_replacing_settings() {
        let dir = temp("malformed");
        std::fs::write(dir.join(SETTINGS), "{}").unwrap();
        let mut b = bundle();
        b.put(WORKSPACES, "[]");
        assert!(restore(&b, &dir).is_err());
        assert_eq!(std::fs::read_to_string(dir.join(SETTINGS)).unwrap(), "{}");
    }

    #[test]
    fn export_refuses_too_many_entries() {
        let mut b = bundle();
        for i in 0..MAX_ENTRIES {
            b.put(&format!("machines/m{i}/machine.json"), "{}");
        }
        assert!(b.to_zip().is_err());
    }

    #[test]
    fn a_bundle_survives_a_zip_round_trip() {
        let b = bundle();
        let zip = b.to_zip().unwrap();
        let back = Bundle::from_zip(&zip).unwrap();
        assert_eq!(back.files, b.files);
        assert_eq!(
            back.to_zip().unwrap(),
            zip,
            "the same bundle gives the same bytes"
        );
        assert_eq!(back.manifest().unwrap().app, APP);
        assert_eq!(back.manifest().unwrap().v, V);
    }

    #[test]
    fn a_path_outside_the_config_folder_is_refused() {
        for name in [
            "../evil",
            "/etc/passwd",
            "a\\..\\b",
            "C:/evil",
            "machines/../../evil",
            "machines/shop/../../../evil",
        ] {
            assert!(
                setup_path(name).is_none(),
                "{name} must not be a path of a setup"
            );
        }
        // the whole file is refused, not just the one entry
        let mut b = bundle();
        b.files.insert("../evil".into(), "x".into());
        let zip = b.encode_zip().unwrap();
        assert!(
            Bundle::from_zip(&zip).is_err(),
            "a file with a path outside the config folder is refused as a whole"
        );
    }

    #[test]
    fn an_unknown_name_is_refused() {
        for name in [
            "notes.txt",
            "machines/shop/other.toml",
            "machines/shop/machine.json.bak",
            "settings2.json",
            "machines//machine.json",
        ] {
            assert!(
                setup_path(name).is_none(),
                "{name} must not be a path of a setup"
            );
        }
        for name in [
            MANIFEST,
            SETTINGS,
            TOOL_LIBS,
            WORKSPACES,
            "machines/index.json",
            "machines/shop/machine.json",
            "machines/shop/post.toml",
            "machines/shop/post.rhai",
        ] {
            assert!(
                setup_path(name).is_some(),
                "{name} must be a path of a setup"
            );
        }
    }

    #[test]
    fn a_file_that_is_not_a_setup_backup_is_refused() {
        assert!(Bundle::from_zip(b"not a zip").is_err());
        // a zip without a manifest
        let mut b = Bundle::new();
        b.put(SETTINGS, "{}");
        assert!(Bundle::from_zip(&b.encode_zip().unwrap()).is_err());
        // another app's file
        let mut b = Bundle::new();
        b.put(
            MANIFEST,
            r#"{"app":"something-else","v":1,"created":0,"app_version":"0.8.0"}"#,
        );
        assert!(Bundle::from_zip(&b.encode_zip().unwrap()).is_err());
        // a newer version
        let mut b = Bundle::new();
        b.put(
            MANIFEST,
            r#"{"app":"patiocnc-setup","v":99,"created":0,"app_version":"9.9.9"}"#,
        );
        assert!(Bundle::from_zip(&b.encode_zip().unwrap()).is_err());
    }

    #[test]
    fn too_many_entries_are_refused() {
        let mut b = Bundle::new();
        b.put(MANIFEST, &Manifest::now("0.8.0").to_json());
        for i in 0..(MAX_ENTRIES + 5) {
            b.put(&format!("machines/m{i}/machine.json"), "{}");
        }
        assert!(Bundle::from_zip(&b.encode_zip().unwrap()).is_err());
    }

    #[test]
    fn collect_reads_the_setup_and_leaves_the_rest_out() {
        let dir = temp("collect");
        std::fs::write(dir.join(SETTINGS), r#"{"update_check":true}"#).unwrap();
        std::fs::write(dir.join(TOOL_LIBS), r#"{"app":"patio-cnc-toollibs"}"#).unwrap();
        std::fs::write(dir.join(WORKSPACES), r#"{"projects":{}}"#).unwrap();
        std::fs::create_dir_all(dir.join("machines/shop")).unwrap();
        std::fs::write(dir.join("machines/index.json"), r#"{"v":2}"#).unwrap();
        std::fs::write(dir.join("machines/shop/machine.json"), r#"{"id":"m1"}"#).unwrap();
        std::fs::write(dir.join("machines/shop/post.toml"), "[post]\n").unwrap();
        // not part of the setup
        std::fs::create_dir_all(dir.join("recovery")).unwrap();
        std::fs::write(dir.join("recovery/x.patio-recovery"), "x").unwrap();
        std::fs::write(dir.join("crash-1.txt"), "x").unwrap();
        std::fs::write(dir.join("last-crash.txt"), "x").unwrap();
        std::fs::create_dir_all(dir.join("machines/.deleted/old")).unwrap();
        std::fs::write(dir.join("machines/.deleted/old/machine.json"), "{}").unwrap();

        let b = collect(&dir).unwrap();
        assert!(b.has(SETTINGS) && b.has(TOOL_LIBS) && b.has(WORKSPACES));
        assert!(
            b.has("machines/index.json")
                && b.has("machines/shop/machine.json")
                && b.has("machines/shop/post.toml")
        );
        assert!(
            !b.files
                .keys()
                .any(|k| k.contains("recovery") || k.contains("crash") || k.contains(".deleted")),
            "{:?}",
            b.files.keys()
        );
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
        assert_eq!(
            std::fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            r#"{"update_check":true}"#
        );
        // the old settings are still there, next to the new ones
        let aside = r
            .kept
            .iter()
            .find(|p| p.ends_with(SETTINGS))
            .expect("the old settings are kept aside");
        assert_eq!(std::fs::read_to_string(aside).unwrap(), r#"{"old":true}"#);
        // the old machine folder is kept as a whole
        assert!(
            r.kept
                .iter()
                .any(|p| p.contains("setup-replaced-") && p.ends_with(MACHINES)),
            "{:?}",
            r.kept
        );
        assert!(dir.join("machines/shop/machine.json").is_file());
        // nothing is deleted
        let kept = std::fs::read_to_string(
            r.recovery_dir
                .unwrap()
                .join("previous/machines/old/machine.json"),
        )
        .unwrap();
        assert_eq!(kept, r#"{"id":"old"}"#);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_restore_into_an_empty_folder_works() {
        let dir = temp("empty");
        let r = restore(&bundle(), &dir).unwrap();
        assert!(
            r.kept.is_empty(),
            "nothing was there to keep aside: {:?}",
            r.kept
        );
        assert!(dir.join(SETTINGS).is_file() && dir.join("machines/shop/machine.json").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bundle_that_is_not_ours_is_refused_before_anything_is_written() {
        let dir = temp("refuse");
        std::fs::write(dir.join(SETTINGS), "keep me").unwrap();
        let mut b = Bundle::new();
        b.put(SETTINGS, "new");
        assert!(
            restore(&b, &dir).is_err(),
            "a bundle without a manifest is refused"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            "keep me",
            "nothing was written"
        );
        let mut b = Bundle::new();
        b.put(MANIFEST, &Manifest::now("0.8.0").to_json());
        b.put("../evil", "x");
        assert!(
            restore(&b, &dir).is_err(),
            "a bundle with a bad path is refused"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            "keep me",
            "nothing was written"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_every_malformed_core_component() {
        for (name, value) in [
            (SETTINGS, "[]"),
            (TOOL_LIBS, r#"{"app":"other"}"#),
            (
                TOOL_LIBS,
                r#"{"app":"patio-cnc-toollibs","v":1,"cur":"missing","libs":[]}"#,
            ),
            (WORKSPACES, r#"{"projects":false}"#),
            (MACHINE_INDEX, r#"{"v":2,"order":["missing"]}"#),
            ("machines/shop/machine.json", "{"),
            ("machines/shop/post.toml", "[post]"),
            ("machines/shop/post.rhai", "fn {"),
        ] {
            let mut candidate = bundle();
            candidate.put(name, value);
            assert!(candidate.to_zip().is_err(), "{name}");
            assert!(
                Bundle::from_zip(&candidate.encode_zip().unwrap()).is_err(),
                "{name}"
            );
        }
    }

    #[test]
    fn refuses_zip_entries_that_collide_or_are_not_regular_files() {
        use std::io::Write;
        let opts = zip::write::SimpleFileOptions::default();
        for name in [
            "./settings.json",
            "machines/./machine.json",
            "machines/SHOP/post.toml",
            "machines/index.json/machine.json",
        ] {
            let mut b = bundle();
            b.put(name, "{}");
            assert!(b.to_zip().is_err(), "{name}");
            assert!(
                Bundle::from_zip(&b.encode_zip().unwrap()).is_err(),
                "{name}"
            );
        }
        let mut b = bundle();
        b.put("settings.jsox", "{}");
        let mut bytes = b.encode_zip().unwrap();
        for offset in 0..bytes.len() {
            if bytes[offset..].starts_with(b"settings.jsox") {
                bytes[offset..offset + SETTINGS.len()].copy_from_slice(SETTINGS.as_bytes());
            }
        }
        assert!(Bundle::from_zip(&bytes).unwrap_err().contains("duplicate"));

        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.add_directory("../unexpected/", opts).unwrap();
        assert!(Bundle::from_zip(&zip.finish().unwrap().into_inner())
            .unwrap_err()
            .contains("regular file"));
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.add_symlink(SETTINGS, "target", opts).unwrap();
        zip.start_file(MANIFEST, opts).unwrap();
        zip.write_all(Manifest::now("0.8.0").to_json().as_bytes())
            .unwrap();
        assert!(Bundle::from_zip(&zip.finish().unwrap().into_inner())
            .unwrap_err()
            .contains("regular file"));
    }

    #[test]
    fn aggregate_and_per_file_limits_match_for_import_and_export() {
        let mut b = bundle();
        let limit = MAX_FILE as usize;
        b.put(SETTINGS, &format!("{{}}{}", " ".repeat(limit - 2)));
        assert!(Bundle::from_zip(&b.to_zip().unwrap()).is_ok());
        b.files.get_mut(SETTINGS).unwrap().push(' ');
        assert!(b.to_zip().is_err());
        assert!(Bundle::from_zip(&b.encode_zip().unwrap()).is_err());

        b.put(SETTINGS, "{}");
        let padding = format!("{{}}{}", " ".repeat(limit - 2));
        for n in 0..MAX_TOTAL / MAX_FILE {
            b.put(&format!("machines/extra-{n}/machine.json"), &padding);
        }
        assert!(b.to_zip().unwrap_err().contains("size limit"));
        assert!(Bundle::from_zip(&b.encode_zip().unwrap())
            .unwrap_err()
            .contains("size limit"));
        assert!(Bundle::from_zip(&vec![0; MAX_ARCHIVE as usize + 1])
            .unwrap_err()
            .contains("size limit"));
    }

    #[test]
    fn collection_reports_read_errors_instead_of_skipping_a_component() {
        let dir = temp("read-failure");
        fs::write(dir.join(SETTINGS), "{}").unwrap();
        fs::create_dir(dir.join(TOOL_LIBS)).unwrap();
        assert!(collect(&dir).unwrap_err().contains(TOOL_LIBS));
        fs::remove_dir(dir.join(TOOL_LIBS)).unwrap();
        fs::write(dir.join(TOOL_LIBS), [0xff]).unwrap();
        assert!(collect(&dir).unwrap_err().contains(TOOL_LIBS));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn snapshot_failure_leaves_every_live_file_untouched() {
        let dir = temp("snapshot-failure");
        fs::write(dir.join(SETTINGS), "old settings").unwrap();
        fs::write(dir.join(TOOL_LIBS), "old libraries").unwrap();
        let error = restore_and_load(
            &bundle(),
            &dir,
            |snapshot| {
                fs::create_dir(snapshot.join(TOOL_LIBS)).unwrap();
                stage_file(&snapshot.join(SETTINGS), b"unsaved settings")?;
                stage_file(&snapshot.join(TOOL_LIBS), b"unsaved libraries")
            },
            |_, _| -> Result<(), String> { panic!("the snapshot failed") },
        )
        .unwrap_err();
        assert!(error.contains(TOOL_LIBS));
        assert_eq!(
            fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            "old settings"
        );
        assert_eq!(
            fs::read_to_string(dir.join(TOOL_LIBS)).unwrap(),
            "old libraries"
        );
        assert!(!dir.join(JOURNAL).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rolls_back_all_parts_when_loading_fails() {
        let dir = temp("rollback");
        fs::write(dir.join(SETTINGS), "old settings").unwrap();
        fs::create_dir(dir.join(MACHINES)).unwrap();
        fs::write(dir.join(MACHINES).join("other"), "original machine file").unwrap();
        let b = bundle();
        let error = restore_and_load(
            &b,
            &dir,
            |_| Ok(()),
            |path, _| {
                assert_eq!(
                    fs::read_to_string(path.join(SETTINGS)).unwrap(),
                    b.get(SETTINGS).unwrap()
                );
                assert!(path.join(TOOL_LIBS).is_file());
                Err::<(), _>("could not load restored setup".into())
            },
        )
        .unwrap_err();
        assert_eq!(error, "could not load restored setup");
        assert_eq!(
            fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            "old settings"
        );
        assert_eq!(
            fs::read_to_string(dir.join(MACHINES).join("other")).unwrap(),
            "original machine file"
        );
        assert!(!dir.join(TOOL_LIBS).exists());
        assert!(recover(&dir).unwrap().is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn startup_recovers_an_interrupted_partial_promotion() {
        let dir = temp("interrupted");
        let journal = dir.join(JOURNAL);
        let stage = journal.join(STAGED);
        let previous = journal.join(PREVIOUS);
        fs::create_dir_all(&stage).unwrap();
        fs::create_dir_all(&previous).unwrap();
        fs::write(
            journal.join(PLAN),
            serde_json::to_vec(&[SETTINGS, TOOL_LIBS, WORKSPACES, MACHINES]).unwrap(),
        )
        .unwrap();
        fs::write(previous.join(SETTINGS), "old settings").unwrap();
        fs::write(dir.join(SETTINGS), "installed settings").unwrap();
        fs::write(
            dir.join(TOOL_LIBS),
            "installed libraries with no predecessor",
        )
        .unwrap();
        fs::write(previous.join(WORKSPACES), "old workspaces").unwrap();
        fs::write(stage.join(WORKSPACES), "staged workspaces").unwrap();
        fs::create_dir(stage.join(MACHINES)).unwrap();
        fs::create_dir(dir.join(MACHINES)).unwrap();

        assert!(recover(&dir).unwrap().is_some());
        assert!(recover(&dir).unwrap().is_none());
        assert_eq!(
            fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            "old settings"
        );
        assert_eq!(
            fs::read_to_string(dir.join(WORKSPACES)).unwrap(),
            "old workspaces"
        );
        assert!(!dir.join(TOOL_LIBS).exists());
        assert!(dir.join(MACHINES).is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_blocked_rollback_can_be_retried_without_losing_the_previous_file() {
        let dir = temp("blocked-recovery");
        let journal = dir.join(JOURNAL);
        fs::create_dir_all(journal.join(STAGED)).unwrap();
        fs::create_dir_all(journal.join(PREVIOUS)).unwrap();
        fs::write(journal.join(PLAN), r#"["settings.json"]"#).unwrap();
        fs::write(journal.join(STAGED).join(SETTINGS), "staged").unwrap();
        fs::write(journal.join(PREVIOUS).join(SETTINGS), "previous").unwrap();
        fs::write(dir.join(SETTINGS), "conflicting write").unwrap();
        let error = recover(&dir).unwrap_err();
        assert!(error.contains(JOURNAL) && error.contains("restart"));
        assert_eq!(
            fs::read_to_string(journal.join(PREVIOUS).join(SETTINGS)).unwrap(),
            "previous"
        );

        fs::remove_file(dir.join(SETTINGS)).unwrap();
        assert!(recover(&dir).unwrap().is_some());
        assert_eq!(fs::read_to_string(dir.join(SETTINGS)).unwrap(), "previous");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_components_are_left_alone_even_if_unreadable() {
        let dir = temp("missing");
        fs::create_dir(dir.join(TOOL_LIBS)).unwrap();
        fs::write(dir.join(MACHINES), "leave it alone").unwrap();
        let mut b = Bundle::new();
        b.put(MANIFEST, &Manifest::now("0.8.0").to_json());
        b.put(SETTINGS, "{}");
        restore(&b, &dir).unwrap();
        assert!(dir.join(TOOL_LIBS).is_dir());
        assert_eq!(
            fs::read_to_string(dir.join(MACHINES)).unwrap(),
            "leave it alone"
        );
        fs::remove_dir_all(dir).unwrap();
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

    #[test]
    fn stage_file_errors_when_path_has_no_parent() {
        for bad in [Path::new("/"), Path::new("settings.json")] {
            let err = stage_file(bad, b"{}").unwrap_err();
            assert!(err.contains("no parent directory"), "{err}");
        }
    }

    #[test]
    fn restore_and_recover_respect_the_restore_lock() {
        let dir = temp("lock");
        fs::write(dir.join(SETTINGS), "live settings").unwrap();
        let guard = restore_lock(&dir).unwrap();

        let err = restore(&bundle(), &dir).unwrap_err();
        assert!(err.contains("could not lock setup restoration"), "{err}");
        assert_eq!(
            fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            "live settings"
        );

        let journal = dir.join(JOURNAL);
        fs::create_dir_all(journal.join(STAGED)).unwrap();
        fs::create_dir_all(journal.join(PREVIOUS)).unwrap();
        fs::write(journal.join(PLAN), r#"["settings.json"]"#).unwrap();
        fs::write(journal.join(PREVIOUS).join(SETTINGS), "recovered settings").unwrap();

        let err = recover(&dir).unwrap_err();
        assert!(err.contains("could not lock setup restoration"), "{err}");
        assert!(
            journal.is_dir(),
            "locked recovery must leave the journal intact"
        );

        drop(guard);
        assert!(recover(&dir).unwrap().is_some());
        assert_eq!(
            fs::read_to_string(dir.join(SETTINGS)).unwrap(),
            "recovered settings"
        );
        assert!(restore(&bundle(), &dir).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }
}

//! Machine library: named machines (rapid rate, time correction, work area, the post that writes their G-code and its property
//! values). A project stores a copy of the machine it was made for.
//!
//! Each machine is a folder, `<config dir>/machines/<folder>/`, holding `machine.json` (a [`Machine`]) and, when the machine has its
//! own post, the post package (`post.toml` and optional `post.rhai`). `machines/index.json` keeps the order of the list and the default
//! machine (`Machines.def`). [`Store`] reads and writes the folders. A `.putiamachine` file is one folder as a zip ([`export_folder`],
//! [`Store::import`]).
//!
//! Nothing from before v0.8.0 is converted: the machine list of those versions (`<config dir>/machines.json`) is not read (one note
//! says so, and the file is left as it is), and a project whose machine copy has no post reference opens with a note and cannot export
//! until its machine is chosen again ([`old_machine_note`]). See `docs/devlog/post-processors-and-machines/phase-4c-machine-manager.md`,
//! "After the sprint".
use crate::i18n::{tr, tr_f};
use crate::model::{Machine, PostPackage, ProjectData};
use crate::post::machine::{MANIFEST, PostChoice};
use crate::post::PropValue;
use crate::toollib::new_id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Machines {
    #[serde(default = "one")] pub v: u32,
    /// Machine preselected for new projects (the last one the user picked).
    #[serde(default)] pub def: String,
    #[serde(default)] pub list: Vec<Machine>,
}
fn one() -> u32 { 1 }

/// What to tell the person about a project whose machine copy is from a version before 0.8.0 (its post is not `"builtin:<name>"` or
/// `"local"`: none at all, or an old dialect name such as "" or "mach"): its machine is not converted, so it must be chosen again, and
/// until then the project cannot export (`post::for_machine` refuses the value, naming it). `None` for a project in the current form,
/// and for one without a machine copy (it uses the default machine).
pub fn old_machine_note(d: &ProjectData) -> Option<String> {
    let m = d.machine.as_ref()?;
    crate::post::machine::invalid_post(m)?;
    Some(tr("This project was made with an older version of PutiaCNC: choose its machine again (File → Machines). It cannot be exported until then.").into())
}

/// What to tell the person about a project whose manual tabs were anchored by shape index (`tabPts[].l` without `s`), as versions
/// before stable shape ids wrote them: those anchors are not read and are dropped on load (`load_project`), so the tabs must be
/// placed again. Names every operation that had such tabs; `None` when none did (or the text is not a project).
pub fn old_tab_note(json: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct File { #[serde(default)] data: Option<Data> }
    #[derive(Deserialize)]
    struct Data { #[serde(default)] ops: Vec<Op> }
    #[derive(Deserialize)]
    struct Op { #[serde(default)] name: String, #[serde(default)] p: Params }
    #[derive(Deserialize, Default)]
    struct Params {
        #[serde(default)] kind: String,
        #[serde(default, rename = "tabPts")] tab_pts: Option<Vec<serde_json::Map<String, serde_json::Value>>>,
    }
    let f: File = serde_json::from_str(json).ok()?;
    let d = f.data?;
    let mut names: Vec<String> = Vec::new();
    for (i, o) in d.ops.iter().enumerate() {
        let Some(pts) = &o.p.tab_pts else { continue };
        if !pts.iter().any(|t| t.contains_key("l") && !t.contains_key("s")) { continue; }
        let label = if o.name.trim().is_empty() {
            format!("{} {}", crate::objects::op_kind_label(&o.p.kind), i + 1)
        } else {
            o.name.trim().to_string()
        };
        names.push(label);
    }
    if names.is_empty() { return None; }
    let list = match names.len() {
        1 => names[0].clone(),
        2 => format!("{} and {}", names[0], names[1]),
        n => format!("{}, and {}", names[..n - 1].join(", "), names[n - 1]),
    };
    Some(tr_f("Manual tabs of {ops} were placed by an older version and are not read: place them again.", &[("ops", &list)]))
}

/// The value of a true/false property of the machine's post: the machine's (`post_props`), else the post's default; `None` when the
/// post has no such property (or does not load). The GUI's line-number and arcs switches show this.
pub fn bool_prop(m: &Machine, key: &str) -> Option<bool> {
    use crate::post::Post;
    let p = crate::post::for_machine(m).ok()?;
    let def = p.properties().iter().find(|d| d.key == key)?;
    match m.post_props.get(key).unwrap_or(&def.default) { PropValue::Bool(b) => Some(*b), _ => None }
}

/// Sets a property value of the machine's post. A value equal to the post's default is not stored (the machine keeps only what
/// differs), so switching a setting on and off again gives back the same `machine.json`.
pub fn set_prop(m: &mut Machine, key: &str, v: PropValue) {
    use crate::post::Post;
    let def = crate::post::for_machine(m).ok().and_then(|p| p.properties().iter().find(|d| d.key == key).map(|d| d.default.clone()));
    if def.as_ref() == Some(&v) { m.post_props.remove(key); } else { m.post_props.insert(key.to_string(), v); }
}

/// The machine as a project carries it (`ProjectData.machine`): the machine's own post package only when it uses it.
pub fn project_copy(m: &Machine) -> Machine {
    let mut c = m.clone();
    if crate::post::machine::choice(c.post.as_deref()) != PostChoice::Local { c.post_package = None; }
    c
}

/// Puts a machine on a project, as choosing it in the app does: the project's machine copy (`project_copy`: the post, its property
/// values, the tool rack, the machine's own post package) and the safe height the machine decides.
pub fn apply_to_project(d: &mut ProjectData, m: &Machine) {
    let c = project_copy(m);
    if let Some(s) = c.safe { d.job.safe = s; }
    d.machine = Some(c);
}

/// When a project's machine copy has its own post and the installed machine of the same id (in `installed`) has another one, what to
/// tell the person: the copy is used for this project (it gives the same G-code anywhere), and where the installed one is.
pub fn installed_post_note(copy: &Machine, installed: &Machines) -> Option<String> {
    let d = post_difference(copy, installed)?;
    let h = |h: &str| if h.is_empty() { "none".to_string() } else { h.to_string() };
    Some(format!("{}: this project's copy of its post (hash {}) differs from the installed machine's (post {}, hash {}{}); the project's copy is used. \
                  To use the installed one, choose the machine again in File → Machines, or give its folder with --machine.",
                 crate::post::machine::machine_label(copy), h(&d.project_hash), d.installed_ref, h(&d.installed_hash),
                 if d.installed_folder.is_empty() { String::new() } else { format!(", {}", d.installed_folder) }))
}

/// Positive numbers only, sensible defaults otherwise (same rules as the browser app). The post value is left as it is: one that is
/// not a reference is refused where the machine is read or exported (`post::machine::invalid_post`).
pub fn normalize(m: &mut Machine) {
    // positive, and not so large that a time or size calculation overflows
    let n = |x: f64, d: f64| if x.is_finite() && x > 0.0 && x <= 1e6 { x } else { d };
    if m.id.is_empty() { m.id = new_id("m"); }
    m.name = { let t: String = m.name.trim().chars().take(60).collect(); if t.is_empty() { "Machine".into() } else { t } };
    m.rapid = n(m.rapid, 2000.0);
    m.tsc = n(m.tsc, 1.2);
    m.x = n(m.x, 300.0);
    m.y = n(m.y, 200.0);
    m.z = n(m.z, 60.0);
    if let Some(s) = m.safe { m.safe = Some(if s.is_finite() && s > 0.0 { s.min(200.0) } else { 5.0 }); }
    for l in [&mut m.rpm_min, &mut m.rpm_max, &mut m.feed_max, &mut m.plunge_max] { if !l.is_none_or(|v| v.is_finite() && v > 0.0) { *l = None; } }
    if !m.holder.is_none_or(|v| v.is_finite() && v > 0.0) { m.holder = None; }
    if let Some(h) = m.holder { m.holder = Some(h.min(1000.0)); }
    if let (Some(a), Some(b)) = (m.rpm_min, m.rpm_max) { if a > b { m.rpm_min = Some(b); m.rpm_max = Some(a); } }
}

impl Default for Machines {
    fn default() -> Self {
        let mut m = Machine::default();
        m.id = new_id("m");
        Machines { v: 1, def: m.id.clone(), list: vec![m] }
    }
}

impl Machines {
    /// `base` made different from the name of every other machine ("Mill", "Mill (2)", ...); `except` is the id of the machine being named.
    pub fn unique_name(&self, base: &str, except: Option<&str>) -> String {
        let base = if base.trim().is_empty() { "Machine" } else { base.trim() };
        let taken: Vec<&str> = self.list.iter().filter(|m| Some(m.id.as_str()) != except).map(|m| m.name.as_str()).collect();
        let mut nm = base.to_string();
        let mut n = 2;
        while taken.contains(&nm.as_str()) { nm = format!("{base} ({n})"); n += 1; }
        nm
    }

    /// Adds a machine under a name no other machine has. Returns its id.
    pub fn push_unique(&mut self, mut m: Machine) -> String {
        m.name = self.unique_name(&m.name, None);
        let id = m.id.clone();
        self.list.push(m);
        id
    }

    /// Fix ids, names, ranges and the default so the list is always usable.
    pub fn repair(&mut self) {
        let mut seen: Vec<String> = vec![];
        for m in self.list.iter_mut() {
            normalize(m);
            if seen.contains(&m.id) { m.id = new_id("m"); }
            seen.push(m.id.clone());
        }
        // two machines with one name: the later ones get a number
        for i in 0..self.list.len() {
            let id = self.list[i].id.clone();
            let name = self.list[i].name.clone();
            if self.list[..i].iter().any(|m| m.name == name) { self.list[i].name = self.unique_name(&name, Some(&id)); }
        }
        if self.list.is_empty() { *self = Machines::default(); }
        if !self.list.iter().any(|m| m.id == self.def) { self.def = self.list[0].id.clone(); }
        self.v = 1;
    }

    pub fn get(&self, id: &str) -> Option<&Machine> { self.list.iter().find(|m| m.id == id) }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Machine> { self.list.iter_mut().find(|m| m.id == id) }
    /// The machine with this id, or the default one.
    pub fn resolve(&self, id: &str) -> &Machine { self.get(id).or_else(|| self.get(&self.def)).unwrap_or(&self.list[0]) }

    /// "New machine" or, with `copy`, a copy of `base`. Returns the new id.
    pub fn add(&mut self, base: Option<&str>, copy: bool) -> String {
        let b = base.and_then(|id| self.get(id)).cloned().unwrap_or_default();
        let mut m = if copy { Machine { name: format!("{} copy", b.name), ..b } } else { Machine { name: "New machine".into(), ..Machine::default() } };
        m.id = new_id("m");
        self.push_unique(m)
    }

    /// Delete a machine; at least one always stays. Returns the id to select next.
    pub fn delete(&mut self, id: &str) -> Result<String, String> {
        if self.list.len() < 2 { return Err(tr("Keep at least one machine.").into()); }
        self.list.retain(|m| m.id != id);
        if self.def == id { self.def = self.list[0].id.clone(); }
        Ok(self.def.clone())
    }

    /// Add a machine that came with a project if the list doesn't know it yet. Returns true when added. A machine without a safe Z gets
    /// [`DEFAULT_SAFE_Z`] (see [`Machines::adopt_from_project`] for the project's own). A machine whose post is not a reference (from a
    /// version before 0.8.0) is never added.
    pub fn adopt(&mut self, m: &Machine) -> bool {
        if m.id.is_empty() || self.get(&m.id).is_some() || crate::post::machine::invalid_post(m).is_some() { return false; }
        let mut m = m.clone();
        normalize(&mut m);
        if m.safe.is_none() { m.safe = Some(DEFAULT_SAFE_Z); }
        self.push_unique(m);
        true
    }

    /// Adds the machine a project brought along (its machine copy) if the list does not know it yet. A copy without a safe Z takes the
    /// safe Z of that project, the one it was made with (not of whatever project is open when the list loads: [`DEFAULT_SAFE_Z`]).
    pub fn adopt_from_project(&mut self, d: &ProjectData) -> bool {
        let Some(m) = &d.machine else { return false };
        let mut m = m.clone();
        if m.safe.is_none() && d.job.safe.is_finite() && d.job.safe > 0.0 { m.safe = Some(d.job.safe.min(200.0)); }
        self.adopt(&m)
    }
}

// ================================================================================================================================
// Machine folders
// ================================================================================================================================

/// The folder of the machine folders, under the config dir.
pub const MACHINES_DIR: &str = "machines";
/// The order of the list and the default machine, in `MACHINES_DIR`.
pub const INDEX: &str = "index.json";
/// A machine's settings, in its folder.
pub const MACHINE_JSON: &str = "machine.json";
/// The machine list of versions before 0.8.0, in the config dir. It is not read: [`Store::load`] says so once and leaves it alone.
pub const OLD_LIST: &str = "machines.json";
/// The files of a post package a machine folder may hold.
pub const POST_FILES: [&str; 2] = [MANIFEST, crate::post::machine::SCRIPT];
/// The extension of a machine exported as one file.
pub const EXTENSION: &str = "putiamachine";

/// Where PutiaCNC keeps its settings (machines, tool libraries, preferences): `PUTIACNC_CONFIG_DIR` when set, else the system's
/// config folder (`$XDG_CONFIG_HOME/putiacnc`, `~/.config/putiacnc`, `%APPDATA%\PutiaCNC`, `~/Library/Application Support/PutiaCNC`).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("PUTIACNC_CONFIG_DIR") { return Some(PathBuf::from(d)); }
    if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") { return Some(PathBuf::from(x).join("putiacnc")); }
    if cfg!(windows) { return std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("PutiaCNC")); }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(if cfg!(target_os = "macos") { home.join("Library/Application Support/PutiaCNC") } else { home.join(".config/putiacnc") })
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Index {
    #[serde(default)] pub(crate) v: u32,
    /// The default machine's id.
    #[serde(default)] pub(crate) def: String,
    /// The folders in the order of the list.
    #[serde(default)] pub(crate) order: Vec<String>,
}

/// The machine folders on disk and which folder holds which machine.
#[derive(Debug, Clone, Default)]
pub struct Store {
    /// `<config dir>/machines`; `None`: nothing is read or written (no config dir).
    root: Option<PathBuf>,
    /// Machine id → folder name.
    folders: BTreeMap<String, String>,
}

/// What `Store::load` found.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub machines: Machines,
    pub store: Store,
    /// What the person should know: an old machine list that is not read, a folder that could not be read (it is left alone), a machine
    /// whose own post is missing.
    pub notes: Vec<String>,
}

/// A folder name from any text: letters, digits, `.`, `-` and `_` (others become `_`), not starting with a dot, at most 60 long.
fn folder_name(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).take(60).collect();
    let t = t.trim_start_matches('.').to_string();
    if t.is_empty() { "machine".into() } else { t }
}

/// How a machine's folder is named in messages and in `PostPackage.folder`: `machines/<folder>`.
fn folder_label(folder: &str) -> String { format!("{MACHINES_DIR}/{folder}") }

fn read_opt(p: &Path) -> Result<Option<String>, String> {
    match std::fs::read(p) {
        Ok(b) => String::from_utf8(b).map(Some).map_err(|_| format!("{}: not a text file (UTF-8)", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// Writes `text` to `p` atomically unless the file already holds exactly that.
fn write_if_changed(p: &Path, text: &str) -> Result<(), String> {
    crate::persist::write_if_changed(p, text.as_bytes()).map(|_| ()).map_err(|e| format!("{}: {e}", p.display()))
}

/// `machine.json` of a machine: its settings, without the post package (its files are beside it in the folder).
pub fn machine_json(m: &Machine) -> String {
    let mut c = m.clone();
    c.post_package = None;
    serde_json::to_string_pretty(&c).unwrap_or_default() + "\n"
}

/// The post files in a machine folder (`post.toml`, `post.rhai`), by name; none when it has none.
fn read_post_files(dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    for f in POST_FILES { if let Some(t) = read_opt(&dir.join(f))? { files.insert(f.to_string(), t); } }
    Ok(files)
}

/// Reads one machine folder: `machine.json` and the post files. `label` names the folder in messages and in the machine's
/// `PostPackage.folder` ("machines/tx35", or the path given to `putia-gcode --machine`). Notes: the machine uses its own post but
/// the folder has none.
pub fn read_folder(dir: &Path, label: &str) -> Result<(Machine, Vec<String>), String> {
    let json = read_opt(&dir.join(MACHINE_JSON))?.ok_or_else(|| format!("{label}: no {MACHINE_JSON} (a machine folder holds {MACHINE_JSON}, and {MANIFEST} for a post of its own)"))?;
    let folder = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    parse_folder(&json, folder, label, read_post_files(dir)?)
}

pub(crate) fn parse_folder(json: &str, folder: &str, label: &str, files: BTreeMap<String, String>) -> Result<(Machine, Vec<String>), String> {
    let mut notes = vec![];
    let mut m: Machine = serde_json::from_str(json).map_err(|e| format!("{label}/{MACHINE_JSON}: not a machine ({e})"))?;
    if let Some(e) = crate::post::machine::invalid_post(&m) { return Err(format!("{label}/{MACHINE_JSON}: {e}")); }
    if m.id.trim().is_empty() { m.id = format!("m-{}", folder_name(folder)); }
    normalize(&mut m);
    m.post_package = if files.is_empty() { None } else { Some(PostPackage::new(label, files)) };
    if crate::post::machine::choice(m.post.as_deref()) == PostChoice::Local && m.post_package.as_ref().is_none_or(|p| !p.files.contains_key(MANIFEST)) {
        notes.push(tr_f("{machine} uses its own post, but {folder} has no {file}: it cannot export until the file is there.", &[("machine", &crate::post::machine::machine_label(&m)), ("folder", &label), ("file", &MANIFEST)]));
    }
    Ok((m, notes))
}

impl Store {
    /// A store that reads and writes nothing (no config dir).
    pub fn none() -> Store { Store::default() }

    pub(crate) fn relocate(&mut self, config: &Path) {
        self.root = Some(config.join(MACHINES_DIR));
    }

    /// The folder of the machine folders (`<config dir>/machines`).
    pub fn root(&self) -> Option<&Path> { self.root.as_deref() }

    /// The folder of a machine, once it has one.
    pub fn folder_of(&self, id: &str) -> Option<PathBuf> { Some(self.root.as_ref()?.join(self.folders.get(id)?)) }

    /// Reads the machine folders under `config` (`<config>/machines/`). A folder that cannot be read (also one whose machine names no
    /// post reference) is left alone and noted. No machine at all gives the default list (written by the first `save`). The machine list
    /// of a version before 0.8.0 (`<config>/machines.json`) is not read: while there are no machine folders yet, one note names it, and
    /// the file is never changed.
    pub fn load(config: &Path) -> Loaded {
        let root = config.join(MACHINES_DIR);
        let mut store = Store { root: Some(root.clone()), folders: BTreeMap::new() };
        let mut notes: Vec<String> = vec![];
        if !root.join(INDEX).exists() && !has_machine_folders(&root) && config.join(OLD_LIST).is_file() {
            notes.push(tr_f("The machine list of an older version of PutiaCNC ({file}) is not read: this version keeps each machine in a folder of its own. \
                             The list starts with the default machine; set your machines up again in File → Machines. The file is left as it is.",
                            &[("file", &config.join(OLD_LIST).display())]));
        }
        let index: Index = std::fs::read_to_string(root.join(INDEX)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut dirs: Vec<String> = std::fs::read_dir(&root).map(|rd| rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.')).collect()).unwrap_or_default();
        dirs.sort();
        // the index's order first, then folders it does not list (added by hand) by name
        let mut order: Vec<String> = index.order.iter().filter(|f| dirs.contains(f)).cloned().collect();
        order.extend(dirs.into_iter().filter(|d| !index.order.contains(d)));
        let mut list: Vec<Machine> = vec![];
        for f in order {
            let dir = root.join(&f);
            if !dir.join(MACHINE_JSON).exists() { continue; }
            match read_folder(&dir, &folder_label(&f)) {
                Ok((mut m, n)) => {
                    notes.extend(n);
                    if list.iter().any(|o| o.id == m.id) {
                        let old = std::mem::replace(&mut m.id, new_id("m"));
                        notes.push(tr_f("{folder}: the machine id {id} is also another folder's: this machine gets a new one.", &[("folder", &folder_label(&f)), ("id", &old)]));
                    }
                    store.folders.insert(m.id.clone(), f);
                    list.push(m);
                }
                Err(e) => notes.push(tr_f("Machine folder left out: {e}", &[("e", &e)])),
            }
        }
        let mut machines = if list.is_empty() { Machines::default() } else { Machines { v: 1, def: index.def, list } };
        let ids: Vec<String> = machines.list.iter().map(|m| m.id.clone()).collect();
        machines.repair();
        fill_list_defaults(&mut machines);
        // `repair` keeps the ids it was given (they are unique by now); if it made a new list, no folder belongs to it yet
        if machines.list.iter().map(|m| m.id.clone()).collect::<Vec<_>>() != ids { store.folders.clear(); }
        Loaded { machines, store, notes }
    }

    /// Writes the list: each machine's `machine.json` (only when it changed), its post files when its folder has none yet (a copy of
    /// a machine with its own post, an import; an existing `post.toml` is never overwritten: the folder is where the post is edited),
    /// and `index.json`. A machine without a folder gets one named after its id. The folder of a machine no longer in the list is moved
    /// to `machines/.deleted/` (never deleted). The machines' `PostPackage.folder` is set to their folder.
    pub fn save(&mut self, ms: &mut Machines) -> Result<(), String> {
        let Some(root) = self.root.clone() else { return Ok(()) };
        std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
        let mut first_err: Option<String> = None;
        let mut keep = |r: Result<(), String>| if let Err(e) = r { first_err.get_or_insert(e); };
        let mut order = vec![];
        for m in ms.list.iter_mut() {
            let f = match self.folders.get(&m.id) {
                Some(f) => f.clone(),
                None => {
                    let f = self.free_folder(&root, &folder_name(&m.id));
                    self.folders.insert(m.id.clone(), f.clone());
                    f
                }
            };
            let dir = root.join(&f);
            if let Err(e) = std::fs::create_dir_all(&dir) { keep(Err(format!("{}: {e}", dir.display()))); continue; }
            if let Some(pkg) = m.post_package.as_mut() {
                if !dir.join(MANIFEST).exists() {
                    for (name, text) in &pkg.files { if POST_FILES.contains(&name.as_str()) && !dir.join(name).exists() { keep(write_if_changed(&dir.join(name), text)); } }
                }
                pkg.folder = folder_label(&f);
            }
            keep(write_if_changed(&dir.join(MACHINE_JSON), &machine_json(m)));
            order.push(f);
        }
        let index = Index { v: 2, def: ms.def.clone(), order };
        keep(write_if_changed(&root.join(INDEX), &(serde_json::to_string_pretty(&index).unwrap_or_default() + "\n")));
        // machines that left the list: their folders go aside, with everything in them
        let gone: Vec<String> = self.folders.keys().filter(|id| !ms.list.iter().any(|m| &m.id == *id)).cloned().collect();
        for id in gone {
            let Some(f) = self.folders.remove(&id) else { continue };
            let from = root.join(&f);
            if !from.exists() { continue; }
            let bin = root.join(".deleted");
            keep(std::fs::create_dir_all(&bin).map_err(|e| format!("{}: {e}", bin.display())));
            let mut to = bin.join(&f);
            let mut n = 2;
            while to.exists() { to = bin.join(format!("{f}-{n}")); n += 1; }
            keep(std::fs::rename(&from, &to).map_err(|e| format!("{}: {e}", from.display())));
        }
        match first_err { Some(e) => Err(e), None => Ok(()) }
    }

    /// A folder name not taken on disk or by another machine: `base`, `base-2`, `base-3`...
    fn free_folder(&self, root: &Path, base: &str) -> String {
        let taken = |f: &str| root.join(f).exists() || self.folders.values().any(|v| v == f);
        let mut f = base.to_string();
        let mut n = 2;
        while taken(&f) { f = format!("{base}-{n}"); n += 1; }
        f
    }

    /// Adds the machine of a `.putiamachine` file (`bytes`) to the list and writes its folder. Its id and name are kept unless another
    /// machine has them (then a new id, a numbered name); the folder is named after the zip's own folder or `name_hint` (the file name),
    /// numbered when taken. A zip with a path outside the machine's folder imports nothing. A post that does not load is imported as it
    /// is and reported in the notes (fix it in the folder; the machine cannot export until then).
    pub fn import(&mut self, ms: &mut Machines, bytes: &[u8], name_hint: &str) -> Result<Imported, String> {
        let unzipped = unzip_folder(bytes)?;
        let mut notes = unzipped.notes;
        let json = unzipped.files.get(MACHINE_JSON).ok_or_else(|| tr_f("This is not a machine file: it has no {file}.", &[("file", &MACHINE_JSON)]))?;
        let mut m: Machine = serde_json::from_str(json).map_err(|e| tr_f("{file} is not a machine ({e}).", &[("file", &MACHINE_JSON), ("e", &e)]))?;
        if let Some(e) = crate::post::machine::invalid_post(&m) { return Err(e); }
        if m.id.trim().is_empty() || ms.get(&m.id).is_some() {
            if let Some(o) = ms.get(&m.id) { notes.push(tr_f("Machine \"{name}\" has the same id: the imported machine gets a new one.", &[("name", &o.name)])); }
            m.id = new_id("m");
        }
        normalize(&mut m);
        if m.safe.is_none() { m.safe = Some(DEFAULT_SAFE_Z); }
        let name = ms.unique_name(&m.name, None);
        if name != m.name { notes.push(tr_f("Another machine is called \"{old}\": the imported one is \"{new}\".", &[("old", &m.name), ("new", &name)])); m.name = name; }
        let files: BTreeMap<String, String> = unzipped.files.iter().filter(|(k, _)| POST_FILES.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        let base = folder_name(unzipped.folder.as_deref().unwrap_or(if name_hint.trim().is_empty() { &m.id } else { name_hint }));
        let folder = match &self.root { Some(r) => self.free_folder(r, &base), None => base };
        m.post_package = if files.is_empty() { None } else { Some(PostPackage::new(&folder_label(&folder), files)) };
        if let Some(pkg) = m.post_package.as_ref().filter(|p| p.files.contains_key(MANIFEST)) {
            if let Err(e) = crate::post::machine::load_package(pkg) {
                let file = e.file.rsplit('/').next().unwrap_or(MANIFEST);
                notes.push(tr_f("Imported, but its post does not load: {e}. Fix {file} in its folder; until then the machine cannot export or be exported.", &[("e", &e), ("file", &file)]));
            }
        }
        if crate::post::machine::choice(m.post.as_deref()) == PostChoice::Local && m.post_package.as_ref().is_none_or(|p| !p.files.contains_key(MANIFEST)) {
            notes.push(tr_f("Imported, but the machine uses its own post and the file has no {file}.", &[("file", &MANIFEST)]));
        }
        let id = m.id.clone();
        self.folders.insert(id.clone(), folder.clone());
        ms.list.push(m);
        self.save(ms)?;
        Ok(Imported { id, folder, notes })
    }
}

/// The installed machines under `config`, read only (nothing is moved or written): `None` while the machine list has no folders yet.
/// For `putia-gcode`, which compares a project's copy of a machine's own post with the installed one.
pub fn installed(config: &Path) -> Option<Machines> {
    let root = config.join(MACHINES_DIR);
    if !root.join(INDEX).exists() && !has_machine_folders(&root) { return None; }
    Some(Store::load(config).machines)
}

fn has_machine_folders(root: &Path) -> bool {
    std::fs::read_dir(root).map(|rd| rd.flatten().any(|e| e.path().join(MACHINE_JSON).is_file())).unwrap_or(false)
}

/// What `Store::import` did.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub id: String,
    /// The folder's name under `machines/`.
    pub folder: String,
    pub notes: Vec<String>,
}

/// The largest file a `.putiamachine` may hold, and the most entries: a machine file is a few kilobytes.
const MAX_FILE: u64 = 4 << 20;
const MAX_ENTRIES: usize = 64;

/// One machine folder as a `.putiamachine` (a zip): `machine.json` and the post files at the top level, as they are on disk. Refused
/// when `machine.json` is not a machine, or when the folder's post does not load or the machine uses its own post and has none: a
/// file someone else imports must work.
pub fn export_folder(dir: &Path) -> Result<Vec<u8>, String> {
    let label = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dir.display().to_string());
    let (m, _) = read_folder(dir, &label)?;
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    files.insert(MACHINE_JSON.into(), read_opt(&dir.join(MACHINE_JSON))?.unwrap_or_default());
    if let Some(p) = &m.post_package {
        if p.files.contains_key(MANIFEST) {
            crate::post::machine::load_package(p).map_err(|e| tr_f("Not exported: its post does not load: {e}", &[("e", &e)]))?;
        }
        files.extend(p.files.clone());
    }
    if crate::post::machine::choice(m.post.as_deref()) == PostChoice::Local && !files.contains_key(MANIFEST) {
        return Err(tr_f("Not exported: the machine uses its own post, but its folder has no {file}.", &[("file", &MANIFEST)]));
    }
    zip_files(&files)
}

/// The files as a zip, at the top level, deflated, with a fixed date (the same files give the same bytes).
pub fn zip_files(files: &BTreeMap<String, String>) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).last_modified_time(zip::DateTime::default());
    for (name, text) in files {
        w.start_file(name.as_str(), opts).map_err(|e| e.to_string())?;
        w.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(w.finish().map_err(|e| e.to_string())?.into_inner())
}

/// What a `.putiamachine` holds, read and checked.
struct Unzipped {
    /// By name, at the folder's top level.
    files: BTreeMap<String, String>,
    /// The zip's own top folder, when every file is in one.
    folder: Option<String>,
    notes: Vec<String>,
}

/// Reads a `.putiamachine`. Every path must stay inside the folder: an absolute path, a drive, `..`, a backslash or a link refuses the
/// whole file. The files may sit at the top level or all in one folder; anything but `machine.json` and the post files is left out
/// (and noted).
fn unzip_folder(bytes: &[u8]) -> Result<Unzipped, String> {
    use std::io::Read;
    let not_zip = |e: &dyn std::fmt::Display| tr_f("This is not a machine file ({e}).", &[("e", &e)]);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| not_zip(&e))?;
    if z.len() > MAX_ENTRIES { return Err(not_zip(&format!("{} entries", z.len()))); }
    let mut raw: Vec<(String, String)> = vec![];
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| not_zip(&e))?;
        let name = f.name().map_err(|e| not_zip(&e))?.to_string();
        let outside = name.starts_with('/') || name.contains('\\') || name.contains(':') || name.split('/').any(|c| c == "..") || f.enclosed_name().is_none();
        if outside || f.is_symlink() {
            return Err(tr_f("{name}: a path outside the machine's folder; nothing was imported.", &[("name", &name)]));
        }
        if f.is_dir() { continue; }
        if f.size() > MAX_FILE { return Err(not_zip(&format!("{name} is too large"))); }
        let mut b = Vec::new();
        f.by_ref().take(MAX_FILE + 1).read_to_end(&mut b).map_err(|e| not_zip(&e))?;
        if b.len() as u64 > MAX_FILE { return Err(not_zip(&format!("{name} is too large"))); }
        let text = String::from_utf8(b).map_err(|_| not_zip(&format!("{name} is not text")))?;
        raw.push((name.trim_start_matches("./").to_string(), text));
    }
    // all in one folder: that folder is the machine's
    let top = |n: &str| n.split_once('/').map(|(a, _)| a.to_string());
    let folder = match raw.first().and_then(|(n, _)| top(n)) {
        Some(t) if raw.iter().all(|(n, _)| top(n).as_deref() == Some(t.as_str())) => Some(t),
        _ => None,
    };
    let mut files = BTreeMap::new();
    let mut notes = vec![];
    for (n, t) in raw {
        let name = match &folder { Some(f) => n[f.len() + 1..].to_string(), None => n };
        if name == MACHINE_JSON || POST_FILES.contains(&name.as_str()) { files.insert(name, t); } else { notes.push(tr_f("{name} left out: a machine folder holds {files}.", &[("name", &name), ("files", &format!("{MACHINE_JSON}, {}", POST_FILES.join(", ")))])); }
    }
    Ok(Unzipped { files, folder, notes })
}

// ================================================================================================================================
// What the machine manager decides: the post of a machine, its own copy, the project's copy, an import
// ================================================================================================================================

/// The safe Z of a machine that has none (mm). A machine in the list always has one (in the app the machine decides the projects' safe
/// Z): a machine loaded without one gets this, never the safe Z of whatever project happens to be open.
pub const DEFAULT_SAFE_Z: f64 = 5.0;

/// The settings every machine of the list has: a safe Z ([`DEFAULT_SAFE_Z`]).
fn fill_list_defaults(ms: &mut Machines) {
    for m in ms.list.iter_mut() { if m.safe.is_none() { m.safe = Some(DEFAULT_SAFE_Z); } }
}

/// Changes a machine's post (`"builtin:<name>"` or `"local"`) and keeps the property values the new post shares (of a kind it accepts,
/// and not its default, which is not stored); the others are dropped, and their names returned. When the new post does not load (a broken
/// post of its own) the values stay as they are: nothing can be said about them.
pub fn set_post(m: &mut Machine, post: &str) -> Vec<String> {
    m.post = Some(post.to_string());
    match crate::post::for_machine(m) {
        Ok(p) => {
            let (kept, dropped) = crate::post::props::carry_over(&m.post_props, &p);
            m.post_props = kept;
            dropped
        }
        Err(_) => vec![],
    }
}

/// Something that stops a machine from exporting, for the Post tab: where (the post's file and line, when known) and what is wrong, with the
/// fix.
#[derive(Debug, Clone, PartialEq)]
pub struct PostIssue {
    pub file: Option<String>,
    pub line: Option<usize>,
    pub message: String,
}

/// What stops a machine from exporting: its post does not load (the load error with its file, line and fix; a missing or changed copy; an
/// unknown built-in), or a property value its post does not accept (the check the export makes). Empty when it can export.
pub fn post_issues(m: &Machine) -> Vec<PostIssue> {
    if crate::post::machine::choice(m.post.as_deref()) == PostChoice::Local {
        if let Some(pkg) = &m.post_package {
            if pkg.files.contains_key(MANIFEST) && crate::post::package_hash(&pkg.files) == pkg.hash {
                if let Err(e) = crate::post::machine::load_package(pkg) { return vec![PostIssue { file: Some(e.file), line: e.line, message: e.message }]; }
            }
        }
    }
    let post = match crate::post::for_machine(m) {
        Ok(p) => p,
        Err(e) => return vec![PostIssue { file: None, line: None, message: e }],
    };
    m.post_props.iter().filter_map(|(k, v)| post.check_prop(k, v).err().map(|p| PostIssue { file: None, line: None,
        message: tr_f("Setting {key} = {value}: {problem}", &[("key", k), ("value", &v.to_string()), ("problem", &p.message())]) })).collect()
}

/// What `Store::customise` did.
#[derive(Debug, Clone, PartialEq)]
pub enum Customised {
    /// The built-in is now the machine's own post; the property values the copy does not take (none: it has the built-in's).
    Done { dropped: Vec<String> },
    /// The machine's folder has a `post.toml` already: nothing was written. Ask whether to replace it, or use it (`Store::use_own_post`).
    Exists,
}

impl Store {
    /// The name of a machine's folder, giving it one first (a `save`) when it has none yet.
    fn folder_for(&mut self, ms: &mut Machines, id: &str) -> Result<(PathBuf, String), String> {
        if self.root.is_none() { return Err(tr("PutiaCNC has no settings folder on this computer, so a machine has no folder for a post of its own.").into()); }
        if !self.folders.contains_key(id) { self.save(ms)?; }
        let f = self.folders.get(id).cloned().ok_or_else(|| tr("The machine has no folder yet.").to_string())?;
        Ok((self.root.as_ref().map(|r| r.join(&f)).unwrap_or_default(), f))
    }

    /// "Customise": the machine's built-in post copied into its folder as a post of its own (`post.toml`), and the machine switched to it
    /// (`"post": "local"`). The copy is the built-in's text, name included, so the G-code stays the same until the file is edited.
    /// `Store::save` never overwrites a `post.toml` (the folder is where the post is edited), so this writes it itself, and replaces one that
    /// is there only with `replace` (else nothing is written: `Customised::Exists`).
    pub fn customise(&mut self, ms: &mut Machines, id: &str, replace: bool) -> Result<Customised, String> {
        let m = ms.get(id).ok_or_else(|| tr("No such machine.").to_string())?;
        let PostChoice::Builtin(d) = crate::post::machine::choice(m.post.as_deref()) else {
            return Err(tr("Only a built-in post can be customised: this machine already has a post of its own.").into());
        };
        let (dir, folder) = self.folder_for(ms, id)?;
        let file = dir.join(MANIFEST);
        if file.exists() && !replace { return Ok(Customised::Exists); }
        crate::persist::write_atomic(&file, d.source().as_bytes()).map_err(|e| format!("{}: {e}", file.display()))?;
        let files = read_post_files(&dir)?;
        let m = ms.get_mut(id).ok_or_else(|| tr("No such machine.").to_string())?;
        m.post_package = Some(PostPackage::new(&folder_label(&folder), files));
        Ok(Customised::Done { dropped: set_post(m, "local") })
    }

    /// "Reload": the post files read again from the machine's folder (after `post.toml` was edited there) onto the list machine; the
    /// project's copy follows through `apply_to_project`. The notes say when a machine that uses its own post has none in its folder.
    pub fn reload(&mut self, ms: &mut Machines, id: &str) -> Result<Vec<String>, String> {
        let (dir, folder) = self.folder_for(ms, id)?;
        let files = read_post_files(&dir)?;
        let m = ms.get_mut(id).ok_or_else(|| tr("No such machine.").to_string())?;
        m.post_package = if files.is_empty() { None } else { Some(PostPackage::new(&folder_label(&folder), files)) };
        let mut notes = vec![];
        if crate::post::machine::choice(m.post.as_deref()) == PostChoice::Local && m.post_package.as_ref().is_none_or(|p| !p.files.contains_key(MANIFEST)) {
            notes.push(tr_f("{machine} uses its own post, but {folder} has no {file}: it cannot export until the file is there.", &[("machine", &crate::post::machine::machine_label(m)), ("folder", &folder_label(&folder)), ("file", &MANIFEST)]));
        }
        Ok(notes)
    }

    /// The `post.toml` already in the machine's folder as its post (Customise found one there and the person keeps it): read, and the
    /// machine switched to it. Returns the property values dropped.
    pub fn use_own_post(&mut self, ms: &mut Machines, id: &str) -> Result<Vec<String>, String> {
        self.reload(ms, id)?;
        let m = ms.get_mut(id).ok_or_else(|| tr("No such machine.").to_string())?;
        if m.post_package.as_ref().is_none_or(|p| !p.files.contains_key(MANIFEST)) { return Err(tr_f("The machine's folder has no {file}.", &[("file", &MANIFEST)])); }
        Ok(set_post(m, "local"))
    }
}

/// A project's copy of its machine's own post against the installed machine of the same id: the facts the question "Use the machine's
/// current post / Keep the project's post" shows when such a project opens, and that `installed_post_note` says on the command line.
#[derive(Debug, Clone, PartialEq)]
pub struct PostDifference {
    /// The machine's name.
    pub machine: String,
    /// The post in the project's copy: its name (as its manifest says) and the first 12 characters of its hash.
    pub project_post: String,
    pub project_hash: String,
    /// What the installed machine selects (`"local"`, `"builtin:mach"`), the name of that post, its hash (12 characters, empty for a
    /// built-in) and its folder label.
    pub installed_ref: String,
    pub installed_post: String,
    pub installed_hash: String,
    pub installed_folder: String,
    /// What differs, in a few words each: the built-in now selected, the post's name, the lines of each file, the property values.
    pub summary: Vec<String>,
}

/// Lines removed from `a` and added in `b` (a longest common subsequence of the lines; both texts are a few hundred lines).
fn line_changes(a: &str, b: &str) -> (usize, usize) {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    if a.len() * b.len() > 16_000_000 { return (a.iter().filter(|l| !b.contains(l)).count(), b.iter().filter(|l| !a.contains(l)).count()); }
    let mut row = vec![0usize; b.len() + 1];
    for x in &a {
        let mut prev = 0;
        for (j, y) in b.iter().enumerate() {
            let keep = row[j + 1];
            row[j + 1] = if x == y { prev + 1 } else { row[j + 1].max(row[j]) };
            prev = keep;
        }
    }
    let common = row[b.len()];
    (a.len() - common, b.len() - common)
}

/// The name a machine's post gives itself, or "?" when it does not load.
fn post_name_of(m: &Machine) -> String { crate::post::for_machine(m).map(|p| { use crate::post::Post; p.name().to_string() }).unwrap_or_else(|_| "?".into()) }

/// When a project's machine copy has its own post and the installed machine of the same id (in `installed`) selects another post (a
/// built-in, or a post of its own with other files), what differs. `None` when they are the same, when the copy uses a built-in, or when
/// the machine is not installed.
pub fn post_difference(copy: &Machine, installed: &Machines) -> Option<PostDifference> {
    let mine = copy.post_package.as_ref().filter(|_| crate::post::machine::choice(copy.post.as_deref()) == PostChoice::Local)?;
    let other = installed.get(&copy.id)?;
    let local = crate::post::machine::choice(other.post.as_deref()) == PostChoice::Local;
    // a built-in can have unused post.toml files beside it: their hash does not identify the post the machine uses
    let theirs = other.post_package.as_ref().filter(|_| local);
    if theirs.is_some_and(|p| p.hash == mine.hash) { return None; }
    let short = |h: &str| -> String { h.chars().take(12).collect() };
    let (project_post, installed_post) = (post_name_of(copy), post_name_of(other));
    let mut summary = vec![];
    match theirs {
        None => summary.push(tr_f("The installed machine now uses the built-in post {name}.", &[("name", &installed_post)])),
        Some(p) => {
            if project_post != installed_post { summary.push(tr_f("Post name: {a} in the project, {b} installed.", &[("a", &project_post), ("b", &installed_post)])); }
            let names: std::collections::BTreeSet<&String> = mine.files.keys().chain(p.files.keys()).collect();
            for f in names {
                match (mine.files.get(f), p.files.get(f)) {
                    (Some(a), Some(b)) if a != b => {
                        let (removed, added) = line_changes(a, b);
                        summary.push(tr_f("{file}: {removed} lines of the project's copy differ from {added} lines of the installed one.", &[("file", f), ("removed", &removed), ("added", &added)]));
                    }
                    (Some(_), None) => summary.push(tr_f("{file}: only in the project's copy.", &[("file", f)])),
                    (None, Some(_)) => summary.push(tr_f("{file}: only in the installed folder.", &[("file", f)])),
                    _ => {}
                }
            }
        }
    }
    let keys: std::collections::BTreeSet<&String> = copy.post_props.keys().chain(other.post_props.keys()).filter(|k| copy.post_props.get(*k) != other.post_props.get(*k)).collect();
    if !keys.is_empty() { summary.push(tr_f("Settings that differ: {keys}.", &[("keys", &keys.into_iter().cloned().collect::<Vec<_>>().join(", "))])); }
    Some(PostDifference {
        machine: copy.name.clone(), project_post, project_hash: short(&mine.hash), installed_ref: other.post.clone().unwrap_or_default(), installed_post,
        installed_hash: theirs.map(|p| short(&p.hash)).unwrap_or_default(), installed_folder: theirs.map(|p| p.folder.clone()).unwrap_or_default(), summary,
    })
}

/// Puts machine `m` on a project but keeps the post of the project's own copy `keep` (the post, its property values and its package):
/// "Keep the project's post". Everything else (the tool rack, the safe Z, the rates) is the machine's.
pub fn apply_keeping_post(d: &mut ProjectData, m: &Machine, keep: &Machine) {
    let mut c = m.clone();
    c.post = keep.post.clone();
    c.post_props = keep.post_props.clone();
    c.post_package = keep.post_package.clone();
    apply_to_project(d, &c);
}

/// What a `.putiamachine` holds, read before anything is imported, for the import window: the machine, its post (and whether it loads), its
/// property values and its tool rack, and the machine of the list that has the same id (importing would replace it, if the person says so).
#[derive(Debug, Clone, PartialEq)]
pub struct ImportPreview {
    pub name: String,
    pub id: String,
    /// `"local"` or `"builtin:<name>"`.
    pub post_ref: String,
    /// The post's name when it loads.
    pub post_name: Option<String>,
    /// Why the post does not load (file, line, fix): it is imported as it is, and the machine cannot export until it is fixed.
    pub post_error: Option<String>,
    /// The property values, as `key = value`.
    pub props: Vec<(String, String)>,
    /// The tool rack (tool ids: the window shows the tools' names from the library).
    pub rack: Vec<crate::model::ToolSlot>,
    /// The files that will be imported.
    pub files: Vec<String>,
    /// The name of the machine in the list with the same id.
    pub same_id: Option<String>,
    /// Files left out and the like.
    pub notes: Vec<String>,
}

/// Reads a `.putiamachine` without importing it (the same checks as `Store::import`: a path outside the folder, not a machine, ...).
pub fn preview_import(bytes: &[u8], ms: &Machines) -> Result<ImportPreview, String> {
    let u = unzip_folder(bytes)?;
    let json = u.files.get(MACHINE_JSON).ok_or_else(|| tr_f("This is not a machine file: it has no {file}.", &[("file", &MACHINE_JSON)]))?;
    let mut m: Machine = serde_json::from_str(json).map_err(|e| tr_f("{file} is not a machine ({e}).", &[("file", &MACHINE_JSON), ("e", &e)]))?;
    if let Some(e) = crate::post::machine::invalid_post(&m) { return Err(e); }
    let id = m.id.clone();
    normalize(&mut m);
    let files: BTreeMap<String, String> = u.files.iter().filter(|(k, _)| POST_FILES.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    m.post_package = if files.is_empty() { None } else { Some(PostPackage::new("", files)) };
    let (post_name, post_error) = match crate::post::for_machine(&m) { Ok(p) => { use crate::post::Post; (Some(p.name().to_string()), None) } Err(e) => (None, Some(e)) };
    Ok(ImportPreview {
        name: m.name.clone(), id: id.clone(), post_ref: m.post.clone().unwrap_or_default(), post_name, post_error,
        props: m.post_props.iter().map(|(k, v)| (k.clone(), v.to_string())).collect(), rack: m.tool_table.clone(),
        files: u.files.keys().cloned().collect(), same_id: if id.trim().is_empty() { None } else { ms.get(&id).map(|o| o.name.clone()) }, notes: u.notes,
    })
}

impl Store {
    /// Imports a `.putiamachine` in place of the machine of the list with the same id (the person said so): that machine's folder goes to
    /// `machines/.deleted/` (as a deleted machine's does) and the imported one keeps the id. Without such a machine, a plain `import`.
    pub fn import_replacing(&mut self, ms: &mut Machines, bytes: &[u8], name_hint: &str) -> Result<Imported, String> {
        let p = preview_import(bytes, ms)?;
        if p.same_id.is_some() {
            let def = ms.def == p.id;
            ms.list.retain(|m| m.id != p.id);
            self.save(ms)?;
            let r = self.import(ms, bytes, name_hint)?;
            if def { ms.def = r.id.clone(); self.save(ms)?; }
            return Ok(r);
        }
        self.import(ms, bytes, name_hint)
    }
}

#[cfg(test)]
mod tests_4c {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("putia-machines4c-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn tx35_dir() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/machines/tx35") }
    const GRBL: &str = include_str!("post/builtin/grbl/post.toml");

    #[test]
    fn a_machine_without_a_safe_z_gets_the_default_not_the_open_projects() {
        let cfg = temp("safe");
        let dir = cfg.join("machines/old");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MACHINE_JSON), r#"{"id":"old","name":"Old","rapid":3000,"tsc":1.1,"x":400,"y":300,"z":80,"post":"builtin:grbl"}"#).unwrap();
        let l = Store::load(&cfg);
        assert_eq!(l.machines.get("old").unwrap().safe, Some(DEFAULT_SAFE_Z));
        // a list filled in, an import: the same
        let mut ms = Machines::default();
        ms.list[0].safe = None;
        fill_list_defaults(&mut ms);
        assert_eq!(ms.list[0].safe, Some(DEFAULT_SAFE_Z));
        let zip = zip_files(&BTreeMap::from([(MACHINE_JSON.to_string(), r#"{"name":"X","rapid":1,"tsc":1,"x":1,"y":1,"z":1,"post":"builtin:grbl"}"#.to_string())])).unwrap();
        let id = Store::none().import(&mut ms, &zip, "x").unwrap().id;
        assert_eq!(ms.get(&id).unwrap().safe, Some(DEFAULT_SAFE_Z));
        // a project's own machine without one keeps that project's safe Z (the project it came with)
        let mut d = crate::shapes::blank_project().data;
        d.job.safe = 9.0;
        d.machine = Some(Machine { id: "proj".into(), safe: None, ..Machine::default() });
        assert!(ms.adopt_from_project(&d));
        assert_eq!(ms.get("proj").unwrap().safe, Some(9.0));
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn customise_copies_the_built_in_and_asks_before_replacing() {
        let cfg = temp("customise");
        let mut l = Store::load(&cfg);
        let id = l.machines.list[0].id.clone();
        set_prop(l.machines.get_mut(&id).unwrap(), crate::post::LINE_NUMBERS, PropValue::Bool(true));
        let before = { let mut d = crate::shapes::blank_project().data; d.loops.push(crate::shapes::new_rect([5.0, 5.0], [20.0, 15.0], 0.0, 0));
            crate::ids::normalize(&mut d); let sel = [d.loops[0].id].into_iter().collect(); crate::shapes::add_operation(&mut d, &sel, crate::opkind::OpKind::Outside); d };
        let gcode = |m: &Machine| { let mut d = before.clone(); apply_to_project(&mut d, m); crate::generate(&d, crate::Units::Metric).unwrap().lines };
        let was = gcode(l.machines.get(&id).unwrap());
        // the machine has no folder yet: customising gives it one, writes post.toml and switches to it, with the same G-code
        assert_eq!(l.store.customise(&mut l.machines, &id, false).unwrap(), Customised::Done { dropped: vec![] });
        let dir = l.store.folder_of(&id).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(MANIFEST)).unwrap(), GRBL);
        let m = l.machines.get(&id).unwrap().clone();
        assert_eq!((m.post.as_deref(), m.post_props.len()), (Some("local"), 1));
        assert_eq!(gcode(&m), was, "the copy writes what the built-in wrote");
        assert!(post_issues(&m).is_empty());
        // a built-in again, then Customise: the folder's post.toml is not replaced without asking
        set_post(l.machines.get_mut(&id).unwrap(), "builtin:mach");
        std::fs::write(dir.join(MANIFEST), GRBL.replace("name = \"GRBL\"", "name = \"Mine\"")).unwrap();
        assert_eq!(l.store.customise(&mut l.machines, &id, false).unwrap(), Customised::Exists);
        assert!(std::fs::read_to_string(dir.join(MANIFEST)).unwrap().contains("Mine"));
        // keep it: the machine uses the folder's post
        l.store.use_own_post(&mut l.machines, &id).unwrap();
        assert_eq!(post_name_of(l.machines.get(&id).unwrap()), "Mine");
        // or replace it with a fresh copy of the built-in
        set_post(l.machines.get_mut(&id).unwrap(), "builtin:mach");
        assert!(matches!(l.store.customise(&mut l.machines, &id, true).unwrap(), Customised::Done { .. }));
        assert_eq!(post_name_of(l.machines.get(&id).unwrap()), "Mach3 / LinuxCNC");
        // a machine with its own post cannot be customised again
        assert!(l.store.customise(&mut l.machines, &id, true).is_err());
        // a store with no folder cannot customise
        let mut none = Store::none();
        let mut ms = Machines::default();
        let mid = ms.list[0].id.clone();
        assert!(none.customise(&mut ms, &mid, false).is_err());
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn reload_reads_the_edited_post_and_issues_name_file_line_and_fix() {
        let cfg = temp("reload");
        let mut l = Store::load(&cfg);
        let id = l.machines.list[0].id.clone();
        l.store.customise(&mut l.machines, &id, false).unwrap();
        let dir = l.store.folder_of(&id).unwrap();
        // edited in the folder: the list machine has the old copy until Reload
        std::fs::write(dir.join(MANIFEST), GRBL.replace("name = \"GRBL\"", "name = \"Edited\"")).unwrap();
        assert_eq!(post_name_of(l.machines.get(&id).unwrap()), "GRBL");
        assert!(l.store.reload(&mut l.machines, &id).unwrap().is_empty());
        assert_eq!(post_name_of(l.machines.get(&id).unwrap()), "Edited");
        // a broken edit: the issue has the file, the line and the fix
        std::fs::write(dir.join(MANIFEST), "[post]\nformat_version = 1\nname = \"B\"\n[caps]\narcs = \"spiral\"\n").unwrap();
        l.store.reload(&mut l.machines, &id).unwrap();
        let issues = post_issues(l.machines.get(&id).unwrap());
        assert_eq!(issues.len(), 1);
        assert!(issues[0].file.as_deref().is_some_and(|f| f.ends_with("/post.toml")) && issues[0].line == Some(5), "{issues:?}");
        // the file gone: a note, and the issue
        std::fs::remove_file(dir.join(MANIFEST)).unwrap();
        assert!(l.store.reload(&mut l.machines, &id).unwrap()[0].contains("has no post.toml"));
        assert!(post_issues(l.machines.get(&id).unwrap())[0].message.contains("carries no copy"));
        // a property value the post does not accept
        let mut m = Machine::default();
        m.post_props.insert(crate::post::ARCS.into(), PropValue::Text("yes".into()));
        m.post_props.insert("park_z".into(), PropValue::Number(3.0));
        let i = post_issues(&m);
        assert_eq!(i.len(), 2, "{i:?}");
        assert!(i[0].message.starts_with("Setting arcs = yes: Must be true or false.") && i[1].message.contains("no such setting"), "{i:?}");
        // set_post on the same post drops them
        assert_eq!(set_post(&mut m, "builtin:grbl"), vec!["arcs".to_string(), "park_z".to_string()]);
        assert!(post_issues(&m).is_empty());
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn the_difference_between_the_projects_post_and_the_installed_one() {
        let tx = std::fs::read_to_string(tx35_dir().join(MANIFEST)).unwrap();
        let own = |src: &str| { let mut m = Machine { name: "TX-35 ATC".into(), post: Some("local".into()), ..Machine::default() }; m.id = "tx35".into();
            m.post_package = Some(PostPackage::new("machines/tx35", BTreeMap::from([(MANIFEST.to_string(), src.to_string())]))); m };
        let installed = Machines { v: 1, def: "tx35".into(), list: vec![own(&tx)] };
        assert_eq!(post_difference(&own(&tx), &installed), None);
        let edited = tx.replace("park_z = { type = \"number\", default = 29.52", "park_z = { type = \"number\", default = 40.0").replace("name = \"TX-35 ATC\"", "name = \"TX-35 old\"");
        let mut copy = own(&edited);
        copy.post_props.insert("park_z".into(), PropValue::Number(31.0));
        let d = post_difference(&copy, &installed).unwrap();
        assert_eq!((d.machine.as_str(), d.project_post.as_str(), d.installed_post.as_str(), d.installed_ref.as_str(), d.installed_folder.as_str()), ("TX-35 ATC", "TX-35 old", "TX-35 ATC", "local", "machines/tx35"));
        assert_eq!((d.project_hash.len(), d.installed_hash.len()), (12, 12));
        assert_eq!(d.summary, vec!["Post name: TX-35 old in the project, TX-35 ATC installed.".to_string(),
                                   "post.toml: 2 lines of the project's copy differ from 2 lines of the installed one.".to_string(), "Settings that differ: park_z.".to_string()]);
        // the command line's note says the same facts
        let n = installed_post_note(&copy, &installed).unwrap();
        assert!(n.contains(&format!("hash {}", d.project_hash)) && n.contains(&format!("hash {}, machines/tx35", d.installed_hash)), "{n}");
        // the installed machine on a built-in now
        let mut b = installed.clone();
        b.list[0].post = Some("builtin:mach".into());
        let d = post_difference(&own(&tx), &b).unwrap();
        assert_eq!((d.installed_hash.as_str(), d.summary[0].as_str()), ("", "The installed machine now uses the built-in post Mach3 / LinuxCNC."));
        // keeping the project's post: the rest of the machine is the installed one
        let mut proj = crate::shapes::blank_project().data;
        let mut inst = own(&tx);
        inst.tool_table = vec![crate::model::ToolSlot { tool_id: "a".into(), number: 3, length_offset: None }];
        inst.safe = Some(12.0);
        apply_keeping_post(&mut proj, &inst, &copy);
        let c = proj.machine.as_ref().unwrap();
        assert_eq!((c.post_package.as_ref().unwrap().hash.as_str(), c.post_props.get("park_z"), c.tool_table.len(), proj.job.safe),
                   (copy.post_package.as_ref().unwrap().hash.as_str(), Some(&PropValue::Number(31.0)), 1, 12.0));
        assert_eq!(line_changes("a\nb\nc", "a\nx\nc\nd"), (1, 2));
    }

    #[test]
    fn the_import_window_shows_what_a_machine_file_holds_and_can_replace_a_machine() {
        let zip = export_folder(&tx35_dir()).unwrap();
        let cfg = temp("import");
        let mut l = Store::load(&cfg);
        let p = preview_import(&zip, &l.machines).unwrap();
        assert_eq!((p.name.as_str(), p.id.as_str(), p.post_ref.as_str(), p.post_name.as_deref(), p.post_error.as_ref(), p.same_id.as_ref()),
                   ("TX-35 ATC", "tx35", "local", Some("TX-35 ATC"), None, None));
        assert_eq!(p.props, vec![("preselect_next_tool".to_string(), "false".to_string()), ("stop_spindle_before_tool_change".to_string(), "true".to_string())]);
        assert_eq!(p.rack.iter().map(|s| s.number).collect::<Vec<_>>(), vec![11, 10]);
        assert_eq!(p.files, vec![MACHINE_JSON.to_string(), MANIFEST.to_string()]);
        l.store.import(&mut l.machines, &zip, "tx35").unwrap();
        // again: the same id is in the list now
        let p = preview_import(&zip, &l.machines).unwrap();
        assert_eq!(p.same_id.as_deref(), Some("TX-35 ATC"));
        // replacing it: one TX-35, the id kept, the old folder set aside
        l.machines.get_mut("tx35").unwrap().rapid = 1234.0;
        l.store.save(&mut l.machines).unwrap();
        let r = l.store.import_replacing(&mut l.machines, &zip, "tx35").unwrap();
        assert_eq!(r.id, "tx35");
        assert_eq!(l.machines.list.iter().filter(|m| m.name.starts_with("TX-35")).count(), 1);
        assert_eq!(l.machines.get("tx35").unwrap().rapid, 5000.0);
        assert!(cfg.join("machines/.deleted/tx35").exists());
        assert_eq!(Store::load(&cfg).machines.list.len(), 2);
        // a broken post is shown, and imported as it is
        let broken = zip_files(&BTreeMap::from([(MACHINE_JSON.to_string(), std::fs::read_to_string(tx35_dir().join(MACHINE_JSON)).unwrap()),
                                                (MANIFEST.to_string(), "[post]\nformat_version = 1\nname = \"B\"\n[caps]\narcs = \"spiral\"\n".to_string())])).unwrap();
        let p = preview_import(&broken, &l.machines).unwrap();
        assert!(p.post_name.is_none() && p.post_error.as_deref().is_some_and(|e| e.contains("post.toml:5")), "{p:?}");
        assert!(preview_import(b"nonsense", &l.machines).is_err());
        let _ = std::fs::remove_dir_all(&cfg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_machines_share_a_name() {
        let mut ms = Machines::default();
        let first = ms.list[0].name.clone();
        let b = ms.add(None, true);
        assert_ne!(ms.get(&b).unwrap().name, first);
        // a copy of a copy, a new machine twice, and the same machine imported twice
        let c = ms.add(Some(&b), true);
        let (d, e) = (ms.add(None, false), ms.add(None, false));
        assert_ne!(ms.get(&d).unwrap().name, ms.get(&e).unwrap().name);
        let file = zip_files(&BTreeMap::from([(MACHINE_JSON.to_string(), machine_json(ms.get(&c).unwrap()))])).unwrap();
        let mut store = Store::none();
        store.import(&mut ms, &file, "c").unwrap();
        store.import(&mut ms, &file, "c").unwrap();
        let names: Vec<_> = ms.list.iter().map(|m| m.name.clone()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(names.len(), sorted.len(), "{names:?}");
        // a list saved with two of one name is repaired; renaming keeps a machine's own name
        let mut dup = Machines::default();
        let mut m = dup.list[0].clone();
        m.id = "other".into();
        dup.list.push(m);
        dup.repair();
        assert_ne!(dup.list[0].name, dup.list[1].name);
        let id = dup.list[0].id.clone();
        assert_eq!(dup.unique_name(&dup.list[0].name.clone(), Some(&id)), dup.list[0].name);
    }

    #[test]
    fn a_machine_keeps_its_post_value_and_writes_no_empty_keys() {
        // a machine without a safe Z, properties or a rack: its JSON does not grow those keys
        let m = Machine { id: "a".into(), name: "Old".into(), safe: None, ..Machine::default() };
        let j = machine_json(&m);
        assert!(!j.contains("safe") && !j.contains("post_props") && !j.contains("toolTable") && j.contains("\"post\": \"builtin:grbl\""), "{j}");
        // repair fixes numbers, never the post value: one that is not a reference stays, and is refused where it is read or exported
        for v in ["builtin:fanuc", "mach", ""] {
            let mut ms = Machines::default();
            ms.list[0].post = Some(v.into()); ms.list[0].safe = Some(-3.0);
            ms.repair();
            assert_eq!((ms.list[0].post.as_deref(), ms.list[0].safe), (Some(v), Some(5.0)));
        }
    }

    #[test]
    fn an_old_project_opens_with_the_note_and_cannot_export_until_its_machine_is_chosen() {
        // a project of v0.7.6 (tests/fixtures/old-project/README.md): its job holds the dialect, and so does its machine copy
        let old = include_str!("../tests/fixtures/old-project/rack_two_tools-v0.7.6.project.json");
        assert!(old.contains("\"job\":{\"safe\":5,\"air\":false,\"post\":\"mach\"}"), "the fixture has the old keys");
        let mut f = crate::load_project(old).unwrap();
        // the drawing, the tools and the operations load as they are
        assert!(!f.data.loops.is_empty() && f.data.tools.len() >= 2 && f.data.ops.len() >= 2);
        // the machine copy is kept as it was, not converted, and named in the note
        assert_eq!(f.data.machine.as_ref().and_then(|m| m.post.as_deref()), Some("mach"));
        assert!(old_machine_note(&f.data).unwrap().contains("choose its machine again"));
        // no G-code: the error names the value, never a silent GRBL
        let e = crate::generate(&f.data, crate::Units::Metric).unwrap_err();
        assert!(e.contains("its post \"mach\" is not a post of this PutiaCNC") && e.contains("choose the machine again"), "{e}");
        // saved, the job's old key is gone, the machine copy is still the old one
        let s = crate::save_project(&f).unwrap();
        assert!(s.contains("\"job\":{\"safe\":5.0,\"air\":false}") && s.contains("\"post\":\"mach\""), "{s}");
        // a machine chosen: the note is gone and it exports with that machine's post
        apply_to_project(&mut f.data, &Machine { post: Some("builtin:mach".into()), ..Machine::default() });
        assert_eq!(old_machine_note(&f.data), None);
        let o = crate::generate(&f.data, crate::Units::Metric).unwrap();
        assert!(o.lines[0].contains("Mach3 / LinuxCNC"), "{}", o.lines[0]);
        // the list never takes an old machine copy in
        let mut ms = Machines::default();
        let old_copy = crate::load_project(old).unwrap().data;
        assert!(!ms.adopt_from_project(&old_copy) && ms.list.len() == 1);
        // the upstream app's GRBL project (v0.7.0, "post": ""): the same, not GRBL by default
        let grbl = crate::load_project(include_str!("../tests/fixtures/old-project/slow_inlay-v0.7.0.project.json")).unwrap().data;
        assert!(old_machine_note(&grbl).is_some());
        assert!(crate::generate(&grbl, crate::Units::Metric).unwrap_err().contains("its post \"\" is not a post of this PutiaCNC"));
    }

    #[test]
    fn an_old_project_without_a_machine_copy_but_with_a_job_dialect_is_old_too() {
        let load = |job: &str, machine: &str| {
            let j = format!(r#"{{"app":"putia-cnc","data":{{"stock":{{"w":100,"h":50,"t":10}},"job":{job}{machine}}}}}"#);
            crate::load_project(&j).unwrap().data
        };
        // nothing old: no machine copy, the default machine
        let d = load(r#"{"safe":5,"air":false}"#, "");
        assert!(d.machine.is_none() && old_machine_note(&d).is_none());
        // the job's dialect or line numbers of a version before 0.8.0, with no machine copy: a machine copy without a post, so the note
        for job in [r#"{"safe":5,"air":false,"post":"mach"}"#, r#"{"safe":5,"air":false,"numbered":true}"#, r#"{"safe":5,"post":""}"#] {
            let d = load(job, "");
            assert_eq!(d.machine.as_ref().map(|m| m.post.clone()), Some(None), "{job}");
            assert!(old_machine_note(&d).is_some(), "{job}");
            assert!(crate::generate(&d, crate::Units::Metric).unwrap_err().contains("it names no post"), "{job}");
        }
        // an old machine copy, with or without the job's keys: kept as it is
        let d = load(r#"{"safe":5,"air":false,"post":"mach"}"#, r#","machine":{"id":"m","name":"M","rapid":1000,"tsc":1,"x":1,"y":1,"z":1,"post":"marlin","arcs":true}"#);
        let m = d.machine.as_ref().unwrap();
        assert_eq!((m.post.as_deref(), m.post_props.is_empty()), (Some("marlin"), true));
        assert!(old_machine_note(&d).is_some());
        // a machine copy in the current form: no note
        let d = load(r#"{"safe":5}"#, r#","machine":{"id":"m","name":"M","rapid":1000,"tsc":1,"x":1,"y":1,"z":1,"post":"builtin:marlin"}"#);
        assert!(old_machine_note(&d).is_none());
    }

    #[test]
    fn old_tab_note_names_operations_with_index_anchored_tabs_only() {
        let legacy = r#"{"app":"putia-cnc","data":{"ops":[
            {"id":1,"name":"","p":{"kind":"outside","tabPts":[{"l":0,"u":0.5,"v":0.0}]}},
            {"id":2,"name":"Inner cutout","p":{"kind":"inside","tabPts":[{"l":1,"u":0.25,"v":1.0}]}},
            {"id":3,"name":"Modern","p":{"kind":"outside","tabPts":[{"s":4,"u":0.5,"v":0.5}]}}
        ]}}"#;
        let note = old_tab_note(legacy).expect("legacy tabs produce a note");
        assert!(note.contains("Profile outside 1") && note.contains("Inner cutout"), "{note}");
        assert!(!note.contains("Modern"), "id-anchored tabs are not flagged: {note}");

        let modern = r#"{"app":"putia-cnc","data":{"ops":[
            {"id":1,"name":"Outer","p":{"kind":"outside","tabPts":[{"s":1,"u":0.5,"v":0.0}]}}
        ]}}"#;
        assert_eq!(old_tab_note(modern), None);
        assert_eq!(old_tab_note("not json"), None);
    }

    #[test]
    fn properties_are_read_set_and_kept_minimal() {
        let mut m = Machine::default();
        assert_eq!((bool_prop(&m, "line_numbers"), bool_prop(&m, "nope")), (Some(false), None));
        set_prop(&mut m, "line_numbers", PropValue::Bool(true));
        assert_eq!(bool_prop(&m, "line_numbers"), Some(true));
        set_prop(&mut m, "line_numbers", PropValue::Bool(false));
        assert!(m.post_props.is_empty(), "the default is not stored");
        set_prop(&mut m, "start_code", PropValue::Text("M8".into()));
        assert_eq!(m.post_props.get("start_code"), Some(&PropValue::Text("M8".into())));
    }

    #[test]
    fn default_has_one_machine() {
        let m = Machines::default();
        assert_eq!(m.list.len(), 1);
        assert_eq!(m.def, m.list[0].id);
    }

    #[test]
    fn add_duplicate_delete() {
        let mut m = Machines::default();
        let first = m.def.clone();
        let c = m.add(Some(&first), true);
        assert_eq!(m.get(&c).unwrap().name, "My CNC machine copy");
        let n = m.add(None, false);
        assert_eq!(m.get(&n).unwrap().name, "New machine");
        assert_eq!(m.list.len(), 3);
        m.delete(&c).unwrap();
        m.delete(&n).unwrap();
        assert!(m.delete(&first).is_err());
        assert_eq!(m.list.len(), 1);
    }

    #[test]
    fn repair_fixes_numbers_names_and_the_default() {
        let mut m = Machines::default();
        m.list[0].x = -5.0;
        m.list[0].name = "   ".into();
        m.def = "nope".into();
        m.repair();
        assert_eq!(m.list[0].x, 300.0);
        assert_eq!(m.list[0].name, "Machine");
        assert_eq!(m.def, m.list[0].id);
    }

    #[test]
    fn adopt_unknown_machine_once() {
        let mut m = Machines::default();
        let mut p = Machine::default();
        p.id = "other".into();
        p.name = "Shop router".into();
        assert!(m.adopt(&p));
        assert!(!m.adopt(&p));
        assert_eq!(m.resolve("other").name, "Shop router");
        assert_eq!(m.resolve("missing").id, m.def);
    }

    // ---------- machine folders ----------

    /// A fresh, empty folder of its own for one test.
    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("putia-machines-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// Every file under `d` with its bytes, by path relative to `d`.
    fn snapshot(d: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(base: &Path, d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { walk(base, &p, out); } else { out.insert(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap()); }
            }
        }
        let mut out = BTreeMap::new();
        walk(d, d, &mut out);
        out
    }
    const GRBL: &str = include_str!("post/builtin/grbl/post.toml");

    #[test]
    fn an_old_machine_list_is_ignored_with_one_note_and_left_untouched() {
        let cfg = temp("old-list");
        let old = r#"{"v":1,"def":"m1","list":[{"id":"m1","name":"Router","rapid":3000,"tsc":1.1,"x":400,"y":300,"z":80,"post":"mach","numbered":true}]}"#;
        std::fs::write(cfg.join(OLD_LIST), old).unwrap();
        let mut l = Store::load(&cfg);
        // the default machine, not the old list's
        assert_eq!(l.machines.list.len(), 1);
        assert_eq!((l.machines.list[0].name.as_str(), l.machines.list[0].post.as_deref()), ("My CNC machine", Some("builtin:grbl")));
        assert!(l.machines.get("m1").is_none());
        assert_eq!(l.notes.len(), 1, "{:?}", l.notes);
        assert!(l.notes[0].contains(&cfg.join(OLD_LIST).display().to_string()) && l.notes[0].contains("is not read"), "{:?}", l.notes);
        // saved: the folders are written, the old file is not touched, and the note is not said again
        l.store.save(&mut l.machines).unwrap();
        assert_eq!(std::fs::read_to_string(cfg.join(OLD_LIST)).unwrap(), old);
        let files = snapshot(&cfg);
        assert!(files.keys().all(|k| k == OLD_LIST || k.starts_with("machines/")) && !files.keys().any(|k| k.contains(".bak")), "{:?}", files.keys());
        let l2 = Store::load(&cfg);
        assert!(l2.notes.is_empty(), "{:?}", l2.notes);
        assert_eq!(l2.machines.list, l.machines.list);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn a_machine_folder_with_an_old_post_value_is_left_out_naming_it() {
        let cfg = temp("old-folder");
        let dir = cfg.join("machines/old");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MACHINE_JSON), r#"{"id":"old","name":"Old","rapid":3000,"tsc":1,"x":400,"y":300,"z":80,"post":"grblhal"}"#).unwrap();
        let l = Store::load(&cfg);
        assert!(l.machines.get("old").is_none());
        assert!(l.notes.iter().any(|n| n.contains("machines/old/machine.json") && n.contains("its post \"grblhal\" is not a post")), "{:?}", l.notes);
        // putia-gcode --machine and an import say the same
        assert!(read_folder(&dir, "old").unwrap_err().contains("\"grblhal\""));
        let zip = zip_files(&BTreeMap::from([(MACHINE_JSON.to_string(), std::fs::read_to_string(dir.join(MACHINE_JSON)).unwrap())])).unwrap();
        let mut ms = Machines::default();
        assert!(Store::none().import(&mut ms, &zip, "old").unwrap_err().contains("\"grblhal\""));
        assert!(preview_import(&zip, &ms).unwrap_err().contains("\"grblhal\""));
        assert_eq!(ms.list.len(), 1);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn folders_are_saved_read_ordered_and_deleted_aside() {
        let cfg = temp("folders");
        let mut l = Store::load(&cfg);
        assert_eq!(l.machines.list.len(), 1, "no list yet: the default machine");
        let first = l.machines.list[0].id.clone();
        let copy = l.machines.add(Some(&first), true);
        // a machine with its own post: its files go into its folder with it
        let mut own = Machine { name: "Own".into(), post: Some("local".into()), ..Machine::default() };
        own.id = "own/../x".into();
        own.post_package = Some(PostPackage::new("elsewhere", BTreeMap::from([(MANIFEST.to_string(), GRBL.to_string())])));
        l.machines.list.push(own);
        l.store.save(&mut l.machines).unwrap();
        let own_dir = l.store.folder_of("own/../x").unwrap();
        assert_eq!(own_dir.file_name().unwrap(), "own_.._x", "a safe folder name from any id");
        assert_eq!(std::fs::read_to_string(own_dir.join(MANIFEST)).unwrap(), GRBL);
        assert!(!std::fs::read_to_string(own_dir.join(MACHINE_JSON)).unwrap().contains("post_package"), "the package is beside machine.json, not in it");
        assert_eq!(l.machines.list[2].post_package.as_ref().unwrap().folder, "machines/own_.._x");
        // the folder's post.toml is where the post is edited: a save never overwrites it
        std::fs::write(own_dir.join(MANIFEST), "edited").unwrap();
        l.store.save(&mut l.machines).unwrap();
        assert_eq!(std::fs::read_to_string(own_dir.join(MANIFEST)).unwrap(), "edited");
        // read back in the list's order, with the files of the folder
        let back = Store::load(&cfg);
        assert_eq!(back.machines.list.iter().map(|m| m.id.clone()).collect::<Vec<_>>(), [first.clone(), copy.clone(), "own/../x".into()]);
        assert_eq!(back.machines.list[2].post_package.as_ref().unwrap().files[MANIFEST], "edited");
        // a folder added by hand comes after the listed ones; one that is not a machine is left out and said
        std::fs::create_dir_all(cfg.join("machines/aaa")).unwrap();
        std::fs::write(cfg.join("machines/aaa/machine.json"), machine_json(&Machine { name: "By hand".into(), ..Machine::default() })).unwrap();
        std::fs::create_dir_all(cfg.join("machines/bad")).unwrap();
        std::fs::write(cfg.join("machines/bad/machine.json"), "[1, 2]").unwrap();
        let back = Store::load(&cfg);
        assert_eq!(back.machines.list.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["My CNC machine", "My CNC machine copy", "Own", "By hand"]);
        assert_eq!(back.machines.list[3].id, "m-aaa", "an id from the folder when machine.json has none");
        assert!(back.notes.iter().any(|n| n.contains("machines/bad/machine.json: not a machine")), "{:?}", back.notes);
        assert_eq!(std::fs::read_to_string(cfg.join("machines/bad/machine.json")).unwrap(), "[1, 2]", "left alone");
        // deleting a machine moves its folder aside, with its post
        let mut l = back;
        l.machines.delete("own/../x").unwrap();
        l.store.save(&mut l.machines).unwrap();
        assert!(!own_dir.exists());
        assert_eq!(std::fs::read_to_string(cfg.join("machines/.deleted/own_.._x").join(MANIFEST)).unwrap(), "edited");
        assert_eq!(Store::load(&cfg).machines.list.len(), 3);
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn a_putiamachine_round_trips_with_its_post() {
        let cfg = temp("zip");
        let mut l = Store::load(&cfg);
        let mut m = Machine { name: "TX-35".into(), post: Some("local".into()), rapid: 5000.0, ..Machine::default() };
        m.id = "tx35".into();
        m.post_props.insert("line_numbers".into(), PropValue::Bool(true));
        m.post_package = Some(PostPackage::new("", BTreeMap::from([(MANIFEST.to_string(), GRBL.to_string())])));
        l.machines.list.push(m);
        l.store.save(&mut l.machines).unwrap();
        let zip = export_folder(&l.store.folder_of("tx35").unwrap()).unwrap();
        assert_eq!(export_folder(&l.store.folder_of("tx35").unwrap()).unwrap(), zip, "the same folder, the same bytes");
        // on another computer
        let other = temp("zip-other");
        let mut o = Store::load(&other);
        let r = o.store.import(&mut o.machines, &zip, "tx35-machine").unwrap();
        assert_eq!((r.id.as_str(), r.folder.as_str(), r.notes.len()), ("tx35", "tx35-machine", 0), "{r:?}");
        let got = o.machines.get("tx35").unwrap();
        assert_eq!((got.name.as_str(), got.rapid, got.post.as_deref(), got.post_props.len()), ("TX-35", 5000.0, Some("local"), 1));
        assert_eq!(got.post_package.as_ref().unwrap().hash, l.machines.get("tx35").unwrap().post_package.as_ref().unwrap().hash, "the same post");
        assert_eq!(std::fs::read_to_string(other.join("machines/tx35-machine").join(MANIFEST)).unwrap(), GRBL);
        // the same G-code with the copy as with the original
        let out = |m: &Machine| { let mut d = crate::shapes::blank_project().data; d.loops.push(crate::shapes::new_rect([5.0, 5.0], [20.0, 15.0], 0.0, 0));
            crate::ids::normalize(&mut d); let sel = [d.loops[0].id].into_iter().collect(); crate::shapes::add_operation(&mut d, &sel, crate::opkind::OpKind::Outside); apply_to_project(&mut d, m); crate::generate(&d, crate::Units::Metric).unwrap().lines };
        assert_eq!(out(got), out(l.machines.get("tx35").unwrap()));
        // imported again: the id and the folder are taken, so both are new, and the name gets a number
        let r2 = o.store.import(&mut o.machines, &zip, "tx35-machine").unwrap();
        assert_ne!(r2.id, "tx35");
        assert_eq!(r2.folder, "tx35-machine-2");
        assert_eq!(o.machines.get(&r2.id).unwrap().name, "TX-35 (2)");
        assert!(r2.notes.iter().any(|n| n.contains("same id")) && r2.notes.iter().any(|n| n.contains("TX-35 (2)")), "{:?}", r2.notes);
        // and both are there after a restart
        assert_eq!(Store::load(&other).machines.list.len(), 3);
        let _ = std::fs::remove_dir_all(&cfg);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn a_putiamachine_with_a_path_outside_its_folder_imports_nothing() {
        let cfg = temp("evil");
        let mut l = Store::load(&cfg);
        let json = machine_json(&Machine { name: "Evil".into(), ..Machine::default() });
        for bad in ["../post.toml", "/etc/post.toml", "a/../../post.toml", "C:/post.toml", "..\\post.toml"] {
            let zip = zip_files(&BTreeMap::from([(MACHINE_JSON.to_string(), json.clone()), (bad.to_string(), "x".to_string())])).unwrap();
            let e = l.store.import(&mut l.machines, &zip, "evil").unwrap_err();
            assert!(e.contains("outside the machine's folder") && e.contains("nothing was imported"), "{bad}: {e}");
        }
        assert_eq!(l.machines.list.len(), 1);
        assert!(!cfg.join("machines/evil").exists() && !cfg.join("post.toml").exists());
        // not a zip, no machine.json, a machine.json that is not a machine
        assert!(l.store.import(&mut l.machines, b"PK nonsense", "x").unwrap_err().contains("not a machine file"));
        let zip = zip_files(&BTreeMap::from([(MANIFEST.to_string(), GRBL.to_string())])).unwrap();
        assert!(l.store.import(&mut l.machines, &zip, "x").unwrap_err().contains("no machine.json"));
        let zip = zip_files(&BTreeMap::from([(MACHINE_JSON.to_string(), "{\"x\": 1}".to_string())])).unwrap();
        assert!(l.store.import(&mut l.machines, &zip, "x").unwrap_err().contains("machine.json is not a machine"));
        // all in one folder (a folder zipped by hand) is fine, and other files are left out with a note
        let zip = zip_files(&BTreeMap::from([("shop/machine.json".to_string(), json.clone()), ("shop/readme.txt".to_string(), "hi".to_string())])).unwrap();
        let r = l.store.import(&mut l.machines, &zip, "ignored").unwrap();
        assert_eq!(r.folder, "shop");
        assert!(r.notes.iter().any(|n| n.contains("readme.txt left out")), "{:?}", r.notes);
        assert!(!cfg.join("machines/shop/readme.txt").exists());
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn a_broken_post_is_imported_and_reported_but_not_exported() {
        let cfg = temp("brokenpost");
        let mut l = Store::load(&cfg);
        let mut m = Machine { name: "Broken".into(), post: Some("local".into()), ..Machine::default() };
        m.id = "b".into();
        let broken = "[post]\nformat_version = 1\nname = \"B\"\n[caps]\narcs = \"spiral\"\n";
        let zip = zip_files(&BTreeMap::from([(MACHINE_JSON.to_string(), machine_json(&m)), (MANIFEST.to_string(), broken.to_string())])).unwrap();
        let r = l.store.import(&mut l.machines, &zip, "broken").unwrap();
        assert!(r.notes.iter().any(|n| n.contains("its post does not load") && n.contains("machines/broken/post.toml:5")), "{:?}", r.notes);
        let dir = l.store.folder_of("b").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(MANIFEST)).unwrap(), broken, "imported as it is, to be fixed there");
        let e = export_folder(&dir).unwrap_err();
        assert!(e.contains("Not exported") && e.contains("post.toml:5"), "{e}");
        // the export of the project names the machine and the folder
        let e = crate::post::for_machine(l.machines.get("b").unwrap()).unwrap_err();
        assert!(e.contains("machine \"Broken\" (folder machines/broken)"), "{e}");
        // no post.toml at all: not exported either
        std::fs::remove_file(dir.join(MANIFEST)).unwrap();
        assert!(export_folder(&dir).unwrap_err().contains("has no post.toml"));
        let _ = std::fs::remove_dir_all(&cfg);
    }

    #[test]
    fn a_project_copy_that_differs_from_the_installed_post_is_noted() {
        let src = |name: &str| GRBL.replace("name = \"GRBL\"", &format!("name = \"{name}\""));
        let own = |s: &str| { let mut m = Machine { name: "TX".into(), post: Some("local".into()), ..Machine::default() }; m.id = "tx".into();
            m.post_package = Some(PostPackage::new("machines/tx", BTreeMap::from([(MANIFEST.to_string(), s.to_string())]))); m };
        let installed = Machines { v: 1, def: "tx".into(), list: vec![own(&src("A"))] };
        assert_eq!(installed_post_note(&own(&src("A")), &installed), None);
        let n = installed_post_note(&own(&src("B")), &installed).unwrap();
        assert!(n.contains("machine \"TX\"") && n.contains("machines/tx") && n.contains("project's copy is used"), "{n}");
        // Selecting a built-in leaves the local files on disk, but it changes the effective post even with an identical hash.
        let mut switched = installed.clone();
        switched.list[0].post = Some("builtin:mach".into());
        let n = installed_post_note(&own(&src("A")), &switched).unwrap();
        assert!(n.contains("post builtin:mach, hash none") && n.contains("project's copy is used"), "{n}");
        // a built-in post, or a machine that is not installed: nothing to say
        assert_eq!(installed_post_note(&Machine { id: "tx".into(), ..Machine::default() }, &installed), None);
        assert_eq!(installed_post_note(&Machine { id: "other".into(), ..own(&src("B")) }, &installed), None);
        // the project copy carries the package only when the machine uses it
        let mut b = own(&src("A"));
        b.post = Some("builtin:grbl".into());
        assert!(project_copy(&b).post_package.is_none() && project_copy(&own("x")).post_package.is_some());
    }
}

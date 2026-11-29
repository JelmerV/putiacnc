//! Separate, atomic recovery copies. Active windows hold OS locks; a later process only offers abandoned copies.
use crate::app::{Action,App};
use eframe::egui;
use putiacnc_core::{model::ProjectFile, load_project, save_project};
use putiacnc_core::i18n::{tr,tr_f};
use serde::{Deserialize,Serialize};
use std::{fs::{self,File,OpenOptions},path::{Path,PathBuf},sync::{Arc,Mutex,mpsc},time::{Duration,Instant,SystemTime,UNIX_EPOCH}};

#[derive(Serialize,Deserialize)]
struct Snapshot { format:String, saved:u64, original:String, project:ProjectFile }
#[derive(Clone)]
pub struct Candidate { pub file:PathBuf, pub name:String, pub original:String, pub saved:u64 }
struct Job { rx:mpsc::Receiver<Result<u64,String>> }
pub struct State {
    saved_at:Option<SystemTime>, failed:bool,
    dir:Option<PathBuf>, own:PathBuf, _owner:Option<File>, generation:Arc<Mutex<u64>>,
    job:Option<Job>, scan:Option<mpsc::Receiver<Vec<Candidate>>>, hash:Option<u64>, next:Instant, armed:bool,
    adopted:Option<(PathBuf,File)>, pub candidates:Vec<Candidate>, pub open:bool, pub error:Option<String>,
}
impl Default for State {
    fn default()->Self { Self {saved_at:None,failed:false,dir:None,own:PathBuf::new(),_owner:None,generation:Arc::new(Mutex::new(0)),job:None,scan:None,hash:None,next:Instant::now()+Duration::from_secs(30),armed:false,adopted:None,candidates:Vec::new(),open:false,error:None} }
}
fn now()->u64 {SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
fn lock_path(path:&Path)->PathBuf {path.with_extension("lock")}
fn lock(path:&Path)->std::io::Result<File> {
    let f=OpenOptions::new().read(true).write(true).create(true).truncate(false).open(lock_path(path))?;
    f.try_lock().map_err(std::io::Error::other)?;
    Ok(f)
}
fn read(path:&Path)->Result<Snapshot,String> {
    let mut s:Snapshot=serde_json::from_slice(&fs::read(path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    if s.format!="putia-recovery-v1" {return Err("Unknown recovery format".into());}
    s.project=load_project(&save_project(&s.project)? )?;
    Ok(s)
}
fn scan(dir:&Path)->Vec<Candidate> {
    let mut entries=Vec::new();
    if let Ok(files)=fs::read_dir(dir) {
        for entry in files.flatten() {
            let file=entry.path();
            if file.extension().is_none_or(|e|e!="putia-recovery") {continue;}
            let Ok(_guard)=lock(&file) else {continue}; // active windows stay private
            if let Ok(s)=read(&file) {entries.push(Candidate {file,name:s.project.name,original:s.original,saved:s.saved});}
        }
    }
    entries.sort_by_key(|a|std::cmp::Reverse(a.saved));
    entries
}
#[cfg(not(target_os="windows"))]
fn replace(from:&Path,to:&Path)->std::io::Result<()> {fs::rename(from,to)}
#[cfg(target_os="windows")]
fn replace(from:&Path,to:&Path)->std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name="kernel32")] extern "system" {fn MoveFileExW(from:*const u16,to:*const u16,flags:u32)->i32;}
    let a:Vec<u16>=from.as_os_str().encode_wide().chain(Some(0)).collect();
    let b:Vec<u16>=to.as_os_str().encode_wide().chain(Some(0)).collect();
    // Replace existing + write through; never remove the last valid snapshot before the replacement is ready.
    if unsafe{MoveFileExW(a.as_ptr(),b.as_ptr(),9)}==0 {Err(std::io::Error::last_os_error())} else {Ok(())}
}
impl State {
    pub fn start(dir:Option<PathBuf>)->Self {
        let mut s=Self::default();
        let Some(dir)=dir else {s.error=Some(tr("Recovery copies are unavailable: no configuration folder.").into());return s};
        let directory=dir.join("recovery");
        let unique=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        s.own=directory.join(format!("{}-{unique}.putia-recovery",std::process::id()));
        match fs::create_dir_all(&directory).and_then(|_|lock(&s.own)) {
            Ok(owner)=>{s._owner=Some(owner);s.dir=Some(directory.clone());}
            Err(e)=>{s.error=Some(tr_f("Cannot create recovery copies: {error}",&[("error",&e)]));return s;}
        }
        let (tx,rx)=mpsc::channel();
        std::thread::spawn(move||{let _=tx.send(scan(&directory));});
        s.scan=Some(rx);
        s
    }
    pub fn poll(&mut self) {
        if let Some(rx)=&self.scan {
            if let Ok(candidates)=rx.try_recv() {self.candidates=candidates;self.open = !self.candidates.is_empty();self.scan=None;}
        }
        if let Some(job)=&self.job {
            match job.rx.try_recv() {
                Ok(Ok(hash))=>{self.hash=Some(hash);self.saved_at=fs::metadata(&self.own).and_then(|m|m.modified()).ok();self.failed=false;self.job=None;}
                Ok(Err(e))=>{self.failed=true;self.error=Some(tr_f("Recovery copy could not be saved: {error}",&[("error",&e)]));self.job=None;}
                Err(mpsc::TryRecvError::Disconnected)=>{self.failed=true;self.error=Some(tr("The recovery writer stopped unexpectedly.").into());self.job=None;}
                _=>{}
            }
        }
    }
    pub fn clear(&mut self) {
        if self.dir.is_none(){return;}
        let mut generation=self.generation.lock().unwrap_or_else(|e|e.into_inner());
        *generation+=1; // invalidates any in-flight snapshot before it can commit
        self.saved_at=None;self.failed=false;self.job=None;self.hash=None;self.armed=false;
        let _=fs::remove_file(&self.own);
        if let Some((file,guard))=self.adopted.take() {let _=fs::remove_file(&file);drop(guard);let _=fs::remove_file(lock_path(&file));}
        self.next=Instant::now()+Duration::from_secs(30);
    }
    pub fn tick(&mut self,project:&ProjectFile,path:&str,modified:bool,enabled:bool,seconds:u64,busy:bool) {
        self.poll();
        if !modified {if self.armed || self.adopted.is_some(){self.clear();}return;}
        if enabled && self.dir.is_some() && !busy && self.job.is_none() && Instant::now()>=self.next {
            self.queue(project,path);
            self.next=Instant::now()+Duration::from_secs(seconds.clamp(10,600));
        }
    }
    fn queue(&mut self,project:&ProjectFile,path:&str) {
        if self.dir.is_none(){return;}
        let mut project=project.clone();project.data.gcode.clear(); // regenerate from restored geometry, never replay a stale cache
        let snapshot=Snapshot {format:"putia-recovery-v1".into(),saved:now(),original:path.into(),project};
        let destination=self.own.clone();let guard=self.generation.clone();let previous=self.hash;
        let token={let mut g=guard.lock().unwrap_or_else(|e|e.into_inner());*g+=1;*g};
        let temporary=destination.with_extension(format!("pending-{token}"));
        let (tx,rx)=mpsc::channel();self.job=Some(Job{rx});self.armed=true;
        std::thread::spawn(move|| {
            let result=(||->Result<u64,String>{
                use std::hash::{Hash,Hasher};use std::io::Write;
                let mut hasher=std::collections::hash_map::DefaultHasher::new();
                // The timestamp must not cause unchanged projects to be rewritten.
                let body=serde_json::to_vec(&(&snapshot.project,&snapshot.original)).map_err(|e|e.to_string())?;
                body.hash(&mut hasher);let hash=hasher.finish();
                if previous==Some(hash){return Ok(hash);}
                let bytes=serde_json::to_vec(&snapshot).map_err(|e|e.to_string())?;
                serde_json::from_slice::<Snapshot>(&bytes).map_err(|e|e.to_string())?;
                let mut file=File::create(&temporary).map_err(|e|e.to_string())?;
                file.write_all(&bytes).and_then(|_|file.sync_all()).map_err(|e|e.to_string())?;drop(file);
                let generation=guard.lock().unwrap_or_else(|e|e.into_inner());
                if *generation==token {replace(&temporary,&destination).map_err(|e|e.to_string())?;}
                Ok(hash)
            })();
            let _=fs::remove_file(temporary);
            let _=tx.send(result);
        });
    }
    pub fn restore(&mut self,path:&Path)->Result<ProjectFile,String> {
        let guard=lock(path).map_err(|_|tr("This recovery copy is already open in another window.").to_string())?;
        let snapshot=read(path)?;
        self.clear();
        self.adopted=Some((path.to_path_buf(),guard));
        self.candidates.retain(|c|c.file!=path);self.open=false;
        self.next=Instant::now();
        Ok(snapshot.project)
    }
    pub fn status(&self,modified:bool,path:&str,enabled:bool)->String {
        if !modified{return tr(if path.is_empty(){"New project"}else{"Saved"}).into();}
        let detail=if !enabled {tr("Recovery off").to_string()}else if self.failed {tr("Recovery failed").into()}else if self.dir.is_none(){tr("Recovery unavailable").into()}else if self.job.is_some(){tr("Saving recovery copy…").into()}else if let Some(saved)=self.saved_at{
            tr_f("Recovery copy {seconds}s ago",&[("seconds",&saved.elapsed().unwrap_or_default().as_secs())])
        }else{tr("Recovery pending").into()};
        format!("{} · {detail}",tr("Unsaved changes"))
    }
    pub fn prompt(&self)->bool {self.open && !self.candidates.is_empty()}
}

pub fn dialog(ctx:&egui::Context,app:&mut App) {
    if !app.recovery.prompt(){return;}
    let mut restore=None;let mut later=false;
    egui::Area::new(egui::Id::new("recovery_shield")).movable(false).order(egui::Order::Foreground).fixed_pos(ctx.screen_rect().min).show(ctx,|ui| {
        let (r,_)=ui.allocate_exact_size(ctx.screen_rect().size(),egui::Sense::click_and_drag());
        ui.painter().rect_filled(r,0.0,egui::Color32::from_black_alpha(90));
    });
    let dialog_id=egui::Id::new("recovery_dialog");
    egui::Area::new(dialog_id).order(egui::Order::Foreground).movable(false).anchor(egui::Align2::CENTER_CENTER,egui::Vec2::ZERO).show(ctx,|ui| {
      egui::Frame::popup(ui.style()).show(ui,crate::csd::trapped(|ui| {
        ui.set_width(crate::csd::dialog_w(440.0));
        if crate::csd::dialog_header(ui,tr("Recover unsaved work"),true){later=true;}
        ui.label(tr("A previous session left recovery copies. Restore one as an unsaved copy; your saved project will stay untouched."));
        ui.add_space(8.0);
        egui::ScrollArea::vertical().max_height(280.0).show(ui,|ui| {
            for candidate in &app.recovery.candidates {
                ui.group(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(if candidate.name.is_empty(){tr("Untitled")}else{&candidate.name}).strong()).truncate(true));
                    if !candidate.original.is_empty(){ui.add(egui::Label::new(&candidate.original).truncate(true)).on_hover_text(&candidate.original);}
                    ui.weak(tr_f("Recovery saved {minutes} minutes ago",&[("minutes",&(now().saturating_sub(candidate.saved)/60))]));
                    if ui.button(tr("Restore copy")).clicked(){restore=Some(candidate.file.clone());}
                });
            }
        });
        ui.add_space(8.0);
        if ui.button(tr("Later")).clicked(){later=true;}
      }));
    });
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground,dialog_id));
    if ctx.input(|i|i.key_pressed(egui::Key::Escape)){later=true;}
    if later{app.recovery.open=false;}
    if let Some(path)=restore{app.recovery.open=false;app.request(Action::Recover(path));}
}

#[cfg(test)] mod tests {
    use super::*;
    fn temp()->PathBuf {let p=std::env::temp_dir().join(format!("putia-recovery-test-{}",SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir_all(&p).unwrap();p}
    fn finish(s:&mut State){for _ in 0..300 {s.poll();if s.job.is_none() && s.scan.is_none(){return;}std::thread::sleep(Duration::from_millis(5));}panic!("writer did not finish");}
    #[test] fn recovery_survives_a_crash_and_skips_active_windows() {
        let directory=temp();let original=directory.join("job.putia");fs::write(&original,"saved original").unwrap();
        let mut a=State::start(Some(directory.clone()));let mut project=putiacnc_core::shapes::blank_project();project.name="Unsaved design".into();project.data.gcode="stale program".into();
        a.queue(&project,original.to_str().unwrap());finish(&mut a);
        assert!(scan(&directory.join("recovery")).is_empty(),"active windows are not offered");
        let snapshot=a.own.clone();drop(a); // OS releases its lock after a crash
        let mut b=State::start(Some(directory.clone()));finish(&mut b);
        assert_eq!(b.candidates.len(),1);assert!(b.prompt());
        let restored=b.restore(&snapshot).unwrap();assert_eq!(restored.name,project.name);assert!(restored.data.gcode.is_empty());
        assert_eq!(fs::read_to_string(&original).unwrap(),"saved original");
        b.clear();assert!(!snapshot.exists());drop(b);fs::remove_dir_all(directory).unwrap();
    }
    #[test] fn status_reports_only_successfully_written_recovery(){
        let directory=temp();let mut s=State::start(Some(directory.clone()));
        assert_eq!(s.status(false,"example.putia",true),"Saved");assert!(s.status(true,"",true).contains("pending"));
        s.queue(&putiacnc_core::shapes::blank_project(),"");finish(&mut s);assert!(s.status(true,"",true).contains("Recovery copy"));
        assert!(s.status(true,"",false).contains("off"));s.clear();assert!(s.saved_at.is_none());drop(s);fs::remove_dir_all(directory).unwrap();
    }
    #[test] fn restoring_is_guarded_and_keeps_the_copy_until_a_deliberate_save() {
        let directory=temp();let mut source=State::start(Some(directory.clone()));
        let mut project=putiacnc_core::shapes::blank_project();project.name="Recovered copy".into();
        source.queue(&project,"/never-overwrite.putia");finish(&mut source);
        let snapshot=source.own.clone();drop(source);
        let mut app=App::new(None);app.recovery=State::start(Some(directory.clone()));finish(&mut app.recovery);
        app.modified=true;app.request(Action::Recover(snapshot.clone()));
        assert!(app.pending.is_some());assert_ne!(app.project.name,project.name);
        let action=app.pending.take().unwrap();app.perform(action);
        assert_eq!(app.project.name,project.name);assert!(app.path.is_empty());assert!(app.modified);assert!(snapshot.exists());
        assert_eq!(app.mode,crate::app::Mode::Select);
        app.recovery.clear();assert!(!snapshot.exists());drop(app);fs::remove_dir_all(directory).unwrap();
    }
    #[test] fn save_or_new_project_invalidates_a_pending_writer() {
        let directory=temp();let mut s=State::start(Some(directory.clone()));
        s.queue(&putiacnc_core::shapes::blank_project(),"");s.clear();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!s.own.exists(),"a late worker must not resurrect a recovery file after Save");
        // Incomplete temporary files and malformed files never become offered projects.
        fs::write(directory.join("recovery/broken.putia-recovery"),"broken").unwrap();
        fs::write(directory.join("recovery/unfinished.pending-1"),"broken").unwrap();
        assert!(scan(&directory.join("recovery")).is_empty());drop(s);fs::remove_dir_all(directory).unwrap();
    }
}

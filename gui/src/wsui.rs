//! Reopening a project puts the window back as it was for that project (`putiacnc_core::workspace`): the view's position and zoom, the
//! split and its orientation, the folded operation cards, what is shown, the folded side-panel sections and the right panel's tab. The
//! arrangement is noted while the project is open (written at most every two seconds, and at once before another project opens or the
//! window closes) and applied when the project is opened again.
use crate::app::{App, RightTab};
use crate::view3d::ViewTab;
use putiacnc_core::workspace::{Shown, Store, Workspace};

/// Where the remembered workspaces live: the settings folder.
pub fn load() -> Store { crate::toolmgr::config_dir().map(|d| Store::load(&d)).unwrap_or_default() }

impl App {
    /// The window's arrangement for the open project, as it is now.
    pub fn capture_workspace(&self) -> Workspace {
        Workspace {
            scale: self.scale, offset: [self.offset.x, self.offset.y],
            view: match self.view_tab { ViewTab::Design => "design", ViewTab::Split => "split", ViewTab::Preview => "preview" }.into(),
            split_vertical: self.prefs.split_vertical,
            collapsed: self.collapsed.iter().copied().collect(),
            shown: Shown { toolpath: self.show_toolpath, rapids: self.show_rapids, machine_area: self.show_machine_area, rulers: self.show_rulers, axes: self.show_axes, badges: self.show_badges, clamps: self.show_clamps },
            sidebar_collapsed: self.prefs.sidebar_collapsed.clone(),
            right_tab: match self.tab { RightTab::Ops => "ops", RightTab::Gcode => "gcode", RightTab::Info => "notes" }.into(),
        }
    }

    /// Puts the window back the way `ws` says (a view with no zoom, from an entry that never had one, keeps the fit to the stock).
    pub fn apply_workspace(&mut self, ws: &Workspace) {
        if ws.scale.is_finite() && ws.scale > 0.0 && ws.offset.iter().all(|v| v.is_finite()) {
            self.scale = ws.scale.clamp(0.05, 500.0);
            self.offset = eframe::egui::vec2(ws.offset[0], ws.offset[1]);
            self.fit_pending = false;
            self.view_touched = true;
        }
        self.view_tab = match ws.view.as_str() { "split" => ViewTab::Split, "preview" => ViewTab::Preview, _ => ViewTab::Design };
        self.prefs.split_vertical = ws.split_vertical;
        self.collapsed = ws.collapsed.iter().copied().filter(|id| self.doc.project.data.ops.iter().any(|o| o.id == *id)).collect();
        let s = &ws.shown;
        (self.show_toolpath, self.show_rapids, self.show_machine_area, self.show_rulers, self.show_axes, self.show_badges, self.show_clamps) = (s.toolpath, s.rapids, s.machine_area, s.rulers, s.axes, s.badges, s.clamps);
        self.prefs.sidebar_collapsed = ws.sidebar_collapsed.clone();
        self.tab = match ws.right_tab.as_str() { "gcode" => RightTab::Gcode, "notes" => RightTab::Info, _ => RightTab::Ops };
        self.ws_written = Some(ws.clone());
    }

    /// The workspace remembered for the project at `path`, applied. True when there was one.
    pub fn restore_workspace(&mut self, path: &str) -> bool {
        match self.workspaces.recall(path).cloned() { Some(ws) => { self.apply_workspace(&ws); true } None => { self.ws_written = None; false } }
    }

    /// Notes the open project's arrangement and writes it to the settings folder when it changed: at once with `now`, otherwise once it
    /// has stayed the same for two seconds (a pan or a zoom changes it every frame).
    pub fn remember_workspace(&mut self, now: bool) {
        if self.doc.path.trim().is_empty() { return; }
        let ws = self.capture_workspace();
        if self.ws_written.as_ref() == Some(&ws) { self.ws_dirty = None; return; }
        let since = *self.ws_dirty.get_or_insert_with(std::time::Instant::now);
        if !now && since.elapsed().as_secs_f32() < 2.0 { return; }
        self.workspaces.remember(&self.doc.path, ws.clone(), putiacnc_core::workspace::now());
        if let Some(dir) = crate::toolmgr::config_dir() { let _ = self.workspaces.save(&dir); }
        self.ws_written = Some(ws);
        self.ws_dirty = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_opens_the_way_it_was_left() {
        let dir = std::env::temp_dir().join(format!("putiacnc-wsui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sign.project.json");
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/data/two_ops_toolchange.project.json"), &path).unwrap();
        let path = path.display().to_string();
        let mut a = App::new(None);
        a.doc.path = path.clone();
        a.open(&path);
        assert!(a.fit_pending, "a project seen for the first time is fitted to the view");
        let first = a.doc.project.data.ops[0].id;
        a.scale = 4.25; a.offset = eframe::egui::vec2(-120.0, 33.0);
        a.view_tab = ViewTab::Split; a.prefs.split_vertical = true;
        a.collapsed = [first].into();
        a.show_rapids = true; a.show_rulers = false;
        a.prefs.sidebar_collapsed = vec!["stock".into()];
        a.tab = RightTab::Gcode;
        a.remember_workspace(true);
        // another project in between, then this one again in a fresh window
        a.perform(crate::app::Action::New);
        let mut b = App::new(None);
        b.doc.path = path.clone();
        b.open(&path);
        assert!(!b.fit_pending && b.view_touched);
        assert_eq!((b.scale, b.offset), (4.25, eframe::egui::vec2(-120.0, 33.0)));
        assert_eq!(b.view_tab, ViewTab::Split);
        assert!(b.prefs.split_vertical);
        assert_eq!(b.collapsed, [first].into());
        assert!(b.show_rapids && !b.show_rulers);
        assert_eq!(b.prefs.sidebar_collapsed, vec!["stock".to_string()]);
        assert_eq!(b.tab, RightTab::Gcode);
        let _ = std::fs::remove_file(&path);
    }
}

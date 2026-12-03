use super::*;
use eframe::egui::{self,Event,Modifiers,PointerButton,Pos2,Rect,Vec2};
struct Rig {app:App,ctx:egui::Context,t:f64,text:Vec<(String,Pos2)>}
impl Rig {
    fn new()->Self {
        let mut app=App::new(None);
        app.doc.project=putiacnc_core::load_project(include_str!("../../../tests/data/two_ops_toolchange.project.json")).unwrap();
        app.doc.project.data.loops.truncate(1);app.doc.sel=[app.doc.project.data.loops[0].id].into_iter().collect();app.ui.show_left=true;app.ui.show_right=true;
        app.ui.collapsed.insert(1);app.regenerate();
        let mut r=Self{app,ctx:egui::Context::default(),t:0.0,text:vec![]};r.settle();r
    }
    fn frame(&mut self,events:Vec<Event>) {
        self.t+=0.1;self.text.clear();
        let out=self.ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(1600.0,1000.0))),time:Some(self.t),events,..Default::default()},|ctx|self.app.ui_frame(ctx));
        for s in out.shapes {if let egui::Shape::Text(t)=s.shape {self.text.push((t.galley.text().to_string(),t.pos+t.galley.size()/2.0));}}
    }
    fn settle(&mut self){for _ in 0..4{self.frame(vec![]);}}
    fn click(&mut self,text:&str) {
        let p=self.text.iter().find(|(s,_)|s==text).unwrap_or_else(||panic!("missing UI text {text}: {:?}",self.text.iter().map(|(s,_)|s).collect::<Vec<_>>())).1;
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![Event::PointerButton{pos:p,button:PointerButton::Primary,pressed:true,modifiers:Modifiers::NONE}]);
        self.frame(vec![Event::PointerButton{pos:p,button:PointerButton::Primary,pressed:false,modifiers:Modifiers::NONE}]);self.settle();
    }
}
#[test]
fn edit_shapes_menu_reuses_one_outline_and_undo_redo_restore_its_links() {
    let mut r=Rig::new();r.click("Edit shapes…");r.click("Add selected shapes");
    assert_eq!(r.app.doc.project.data.loops.len(),1);assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2]);
    assert!(r.text.iter().any(|(s,_)|s=="1,2"),"the badge shows both operations");
    assert!(r.text.iter().any(|(s,_)|s.contains("shared shape")));
    r.app.do_undo();assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1]);
    r.app.do_redo();assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2]);r.settle();
    r.click("Edit shapes…");r.click("Remove selected shapes");assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1]);
    r.app.do_undo();assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2]);
    r.app.regenerate();assert!(r.app.tp.state.output.as_ref().unwrap().moves.iter().any(|m|m.cut && m.op==1));
}
#[test]
fn duplicate_delete_and_drawing_undo_preserve_shared_references() {
    let mut r=Rig::new();r.app.doc.project.data.loops[0].add_operation(2);r.app.doc.hist=History::default();
    r.app.duplicate_selection();assert_eq!(r.app.doc.project.data.loops.len(),2);assert!(r.app.doc.project.data.loops.iter().all(|l|l.ops==vec![1,2]));
    r.app.do_undo();assert_eq!(r.app.doc.project.data.loops.len(),1);assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2]);
    r.app.doc.sel=[r.app.doc.project.data.loops[0].id].into_iter().collect();r.app.delete_selection();assert!(r.app.doc.project.data.loops.is_empty());assert_eq!(r.app.doc.project.data.ops.len(),2);
    r.app.do_undo();assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2]);
    r.app.doc.hist.record(&r.app.doc.project.data);shapes::remove_operation(&mut r.app.doc.project.data,1);r.app.touch();
    assert_eq!(r.app.doc.project.data.loops[0].ops,vec![2]);r.app.do_undo();assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2]);
}

#[test]
fn creating_a_third_operation_reuses_the_outline_before_new_timings_are_ready() {
    let mut r=Rig::new();r.app.doc.project.data.loops[0].add_operation(2);r.app.regenerate();r.settle();
    r.click("Profile");
    assert_eq!(r.app.doc.project.data.ops.len(),3);assert_eq!(r.app.doc.project.data.loops.len(),1);
    assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2,3]);
    r.app.do_undo();assert_eq!(r.app.doc.project.data.ops.len(),2);assert_eq!(r.app.doc.project.data.loops[0].ops,vec![1,2]);
}

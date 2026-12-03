//! Searchable entry points into the same actions as the menus and toolbar.
use crate::app::{Action,App,Mode,RightTab};
use eframe::egui::{self,Key};
use putiacnc_core::{i18n::{n_,tr},shapes};
#[derive(Default)]pub struct State{pub open:bool,query:String,index:usize,focus:bool}
#[derive(Clone,Copy,Debug,PartialEq)]enum Command{MirrorX,MirrorY,Pocket,Profile,Stock,Duplicate,Fit,Save,Open,New,Export,Undo,Select,Rect,Ellipse,Measure,Toolpaths,History,Compare}
const COMMANDS:&[(Command,&str,&str)]=&[
(Command::MirrorX,n_("Mirror horizontally"),"flip horizontal x"),(Command::MirrorY,n_("Mirror vertically"),"flip vertical y"),
(Command::Pocket,n_("Add pocket operation"),"machine cut geometry"),(Command::Profile,n_("Add profile operation"),"outline outside cut"),
(Command::Stock,n_("Change stock"),"material size zero thickness project"),(Command::Duplicate,n_("Duplicate selection"),"copy clone"),
(Command::Fit,n_("Fit to stock"),"zoom view bed"),(Command::Save,n_("Save project"),"file write"),(Command::Open,n_("Open project"),"file load"),(Command::New,n_("New project"),"file blank"),
(Command::Export,n_("Export G-code"),"nc save machine"),(Command::Undo,n_("Undo"),"edit back"),(Command::Select,n_("Select and move"),"tool selection"),
(Command::Rect,n_("Draw rectangle"),"square shape"),(Command::Ellipse,n_("Draw ellipse"),"circle shape"),(Command::Measure,n_("Measure"),"distance angle"),(Command::Toolpaths,n_("Toggle toolpaths"),"show hide view"),(Command::History,n_("Show history"),"undo redo steps changes"),(Command::Compare,n_("Compare with saved"),"diff changes file last version")];
fn matches(query:&str,label:&'static str,aliases:&str)->bool{let hay=format!("{} {label} {aliases}",tr(label)).to_lowercase();query.to_lowercase().split_whitespace().all(|word|hay.contains(word))}
/// Why a command cannot run now, if it cannot (the reasons are the ones the menus give).
fn why(app:&App,c:Command)->Option<&'static str>{
 let d=app.doc.data();
 match c{
  Command::MirrorX|Command::MirrorY=>putiacnc_core::why::editable(d,app.doc.selection()).map(tr),
  Command::Duplicate=>putiacnc_core::why::selection(d,app.doc.selection()).map(tr),
  Command::Pocket=>putiacnc_core::why::add_operation(d,app.doc.selection(),"pocket").map(tr),
  Command::Profile=>putiacnc_core::why::add_operation(d,app.doc.selection(),"outside").map(tr),
  Command::Undo=>putiacnc_core::why::undo(app.doc.history().can_undo(crate::app::Scope::All)).map(tr),
  Command::Export=>putiacnc_core::why::toolpath(app.tp.state.output.is_some(),false,app.tp.state.gen_error.as_deref()).map(tr),
  Command::Compare=>crate::compareui::why_not(app),
  _=>None,
 }
}
fn enabled(app:&App,c:Command)->bool{why(app,c).is_none()}
pub fn keyboard(ctx:&egui::Context,state:&mut State){
 if ctx.input_mut(|i|i.consume_key(egui::Modifiers::COMMAND,Key::K)){state.open= !state.open;state.focus=true;state.query.clear();state.index=0;}
}
fn execute(ctx:&egui::Context,app:&mut App,c:Command){match c{
 Command::MirrorX=>app.mirror_selection(true),Command::MirrorY=>app.mirror_selection(false),Command::Duplicate=>app.duplicate_selection(),Command::Undo=>app.do_undo(),
 Command::Pocket|Command::Profile=>{let kind=if c==Command::Pocket{"pocket"}else{"outside"};if let Some(why)=shapes::tool_missing(app.doc.data(),kind){app.ui.note=Some(why.to_string());return;}let sel=app.doc.selection().clone();app.edit(None,|d|{shapes::add_operation(d,&sel,kind);});app.ui.show_right=true;app.ui.tab=RightTab::Ops;},
 Command::Stock=>{app.ui.show_left=true;let mut folded=crate::widgets::sidebar_collapsed(ctx);folded.retain(|s|s!="stock");crate::widgets::set_sidebar_collapsed(ctx,folded);},Command::Fit=>{app.canvas.fit_pending=true;app.canvas.fit3d_pending=true;},
 Command::Save=>app.save(),Command::Open=>app.open_dialog(),Command::New=>app.request(Action::New),Command::Export=>app.export_gcode_dialog(),Command::Toolpaths=>app.canvas.overlays.toolpath= !app.canvas.overlays.toolpath,Command::History=>app.ui.win.history=true,Command::Compare=>app.ui.win.compare=true,
 Command::Select|Command::Rect|Command::Ellipse|Command::Measure=>{crate::canvas::choose_tool(app,match c{Command::Rect=>Mode::Rect,Command::Ellipse=>Mode::Ellipse,Command::Measure=>Mode::Measure,_=>Mode::Select});}
}}
pub fn window(ctx:&egui::Context,app:&mut App){
 if !app.ui.commands.open{return;}
 let (run,down,up,escape)=ctx.input_mut(|i|(i.consume_key(egui::Modifiers::NONE,Key::Enter),i.consume_key(egui::Modifiers::NONE,Key::ArrowDown),i.consume_key(egui::Modifiers::NONE,Key::ArrowUp),i.consume_key(egui::Modifiers::NONE,Key::Escape)));
 let mut chosen=None;let mut close=false;
 egui::Area::new(egui::Id::new("commands_shield")).order(egui::Order::Foreground).fixed_pos(ctx.screen_rect().min).show(ctx,|ui|{let(r,_)=ui.allocate_exact_size(ctx.screen_rect().size(),egui::Sense::click_and_drag());ui.painter().rect_filled(r,0.0,egui::Color32::from_black_alpha(80));});
 egui::Area::new(egui::Id::new("command_palette")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_TOP,egui::vec2(0.0,90.0)).show(ctx,|ui|{egui::Frame::popup(ui.style()).show(ui,crate::csd::trapped(|ui|{
  ui.set_width(crate::csd::dialog_w(440.0));if crate::csd::dialog_header(ui,tr("Command palette"),true){close=true;}
  let r=ui.add(egui::TextEdit::singleline(&mut app.ui.commands.query).hint_text(tr("Search commands…")).desired_width(f32::INFINITY));
  if app.ui.commands.focus || !ctx.wants_keyboard_input(){r.request_focus();app.ui.commands.focus=false;}
  if r.changed(){app.ui.commands.index=0;}
  let rows:Vec<_>=COMMANDS.iter().filter(|(_,label,aliases)|matches(&app.ui.commands.query,label,aliases)).collect();
  if rows.is_empty(){ui.weak(tr("No matching commands"));}else{
   app.ui.commands.index=app.ui.commands.index.min(rows.len()-1);
   if down{app.ui.commands.index=(app.ui.commands.index+1)%rows.len();}
   if up{app.ui.commands.index=(app.ui.commands.index+rows.len()-1)%rows.len();}
   egui::ScrollArea::vertical().max_height(320.0).show(ui,|ui|{for (i,(command,label,_))in rows.iter().enumerate(){
    let selected=i==app.ui.commands.index;let r=ui.add_enabled(enabled(app,*command),egui::SelectableLabel::new(selected,tr(label))).on_disabled_hover_text(why(app,*command).unwrap_or(""));
    if r.clicked(){chosen=Some(*command);}
    if selected{r.scroll_to_me(Some(egui::Align::Center));}
   }});
   if run {let c=rows[app.ui.commands.index].0;if enabled(app,c){chosen=Some(c);}}
  }
  ui.weak(tr("↑ ↓ choose · Enter run · Esc close"));
 }));});
 if escape{close=true;}
 if close||chosen.is_some(){app.ui.commands.open=false;ctx.memory_mut(|m|{if let Some(id)=m.focused(){m.surrender_focus(id);}});}
 if let Some(c)=chosen{execute(ctx,app,c);}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn enter_runs_the_filtered_command_before_text_edit_consumes_it(){
  let ctx=egui::Context::default();let mut app=App::new(None);app.ui.commands.open=true;app.ui.commands.query="add pocket".into();
  app.doc.replace(putiacnc_core::load_project(include_str!("../../tests/data/two_ops_toolchange.project.json")).unwrap(), String::new());
  // the selection names shape ids: pick the loaded rectangle so "Add pocket operation" can run
  let first=app.doc.data().loops[0].id;app.doc.set_selection([first].into_iter().collect());let count=app.doc.data().ops.len();
  for _ in 0..3{let _=ctx.run(Default::default(),|ctx|window(ctx,&mut app));}
  let _=ctx.run(egui::RawInput{events:vec![egui::Event::Key{key:Key::Enter,physical_key:None,pressed:true,repeat:false,modifiers:egui::Modifiers::NONE}],..Default::default()},|ctx|window(ctx,&mut app));
  assert!(!app.ui.commands.open);assert_eq!(app.doc.data().ops.len(),count+1);assert_eq!(app.doc.data().loops.len(),2);app.do_undo();assert_eq!(app.doc.data().ops.len(),count);
 }
 #[test]fn drawing_command_leaves_node_edit_and_selection_tools(){
  let ctx=egui::Context::default();let mut app=App::new(None);app.canvas.node_edit=Some(0);app.doc.sel_mut().insert(0);app.tools.offset.open=true;
  execute(&ctx,&mut app,Command::Rect);assert_eq!(app.canvas.mode,Mode::Rect);assert!(app.canvas.node_edit.is_none()&&app.doc.selection().is_empty());assert!(!app.tools.offset.open);
 }
 #[test]fn search_aliases_and_selection_guards(){assert!(matches("flip x","Mirror horizontally","flip horizontal x"));assert!(matches("pocket","Add pocket operation","cut"));assert!(!matches("pocket drill","Add pocket operation","cut"));let app=App::new(None);assert!(!enabled(&app,Command::MirrorX));assert!(!enabled(&app,Command::Pocket));assert!(enabled(&app,Command::Stock));}
}

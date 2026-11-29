use crate::app::App;
use eframe::egui;
use putiacnc_core::{i18n::tr,op_presets::Preset};
pub fn panel(ui:&mut egui::Ui,app:&mut App){
 let mut apply=None;let mut remove=None;
 ui.menu_button(tr("Operation presets"),|ui|{
  if app.prefs.operation_presets.is_empty(){ui.weak(tr("Right-click an operation header to save a preset."));}
  for (i,p) in app.prefs.operation_presets.iter().enumerate(){ui.push_id(i,|ui|{ui.horizontal(|ui|{
   if ui.add_enabled(!app.sel.is_empty(),egui::Button::new(&p.name)).on_disabled_hover_text(tr("Select the shapes first")).clicked(){apply=Some(p.clone());ui.close_menu();}
   if ui.small_button("×").on_hover_text(tr("Delete preset")).clicked(){remove=Some(i);}
  });});}
 });
 if let Some(i)=remove{app.prefs.operation_presets.remove(i);}
 if let Some(p)=apply{let before=app.project.data.clone();if let Some(id)=p.apply(&mut app.project.data,&app.sel){app.hist.push(before);app.touch();app.collapsed.remove(&id);ui.data_mut(|d|d.insert_temp(egui::Id::new("op_scroll_target"),id));}}
}
pub fn save_menu(ui:&mut egui::Ui,op:&putiacnc_core::model::Operation,d:&putiacnc_core::ProjectData)->Option<Preset>{
 let mut saved=None;
 crate::widgets::why_ui(ui.add_enabled_ui(putiacnc_core::op_presets::supported(&op.p.kind),|ui|{
  ui.menu_button(tr("Save as preset…"),|ui|{
   let key=ui.id().with(("preset_name",op.id));let mut name=ui.data(|d|d.get_temp::<String>(key)).unwrap_or_else(||crate::panels::operation_name(op));
   ui.add(egui::TextEdit::singleline(&mut name).hint_text(tr("Preset name")));
   if ui.add_enabled(!name.trim().is_empty(),egui::Button::new(tr("Save preset"))).on_disabled_hover_text(tr("Type a name for the preset first")).clicked(){saved=Preset::capture(name.clone(),op,d);ui.close_menu();}
   ui.data_mut(|d|d.insert_temp(key,name));
  });
 }), (!putiacnc_core::op_presets::supported(&op.p.kind)).then(|| tr("Presets are available for outline operations.")));saved
}

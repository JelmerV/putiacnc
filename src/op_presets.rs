//! Reusable operation settings, independent of geometry and project IDs.
use crate::model::{Operation,OpParams,ProjectData,Tool};
use serde::{Deserialize,Serialize};
use std::collections::BTreeSet;
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct Preset {pub name:String,pub params:OpParams,pub tools:Vec<Tool>}
pub fn supported(kind:&str)->bool{matches!(kind,"outside"|"inside"|"online"|"pocket"|"drill"|"vcarve"|"draw")}
impl Preset {
 pub fn capture(name:String,op:&Operation,d:&ProjectData)->Option<Self>{
  if !supported(&op.p.kind)||name.trim().is_empty(){return None;}
  let mut p=op.p.clone();p.tab_pts=None;p.piece=None;p.surf=false;p.pause=None;
  let tools=d.tools.iter().filter(|t|t.id==p.tool||p.tool2.as_ref()==Some(&t.id)||p.rest.as_ref()==Some(&t.id)).cloned().collect();
  Some(Self{name:name.trim().into(),params:p,tools})
 }
 pub fn apply(&self,d:&mut ProjectData,sel:&BTreeSet<usize>)->Option<i64>{
  if !supported(&self.params.kind)||!sel.iter().any(|i|*i<d.loops.len()){return None;}
  let mut p=self.params.clone();p.tab_pts=None;p.piece=None;p.surf=false;p.pause=None;
  if std::iter::once(&p.tool).chain(p.tool2.iter()).chain(p.rest.iter()).any(|id|!self.tools.iter().any(|t|t.id==*id)){return None;}
  // Preserve the preset's cutters without changing an existing project's cutter with the same ID.
  for tool_id in std::iter::once(&mut p.tool).chain(p.tool2.iter_mut()).chain(p.rest.iter_mut()) {
   let saved=self.tools.iter().find(|t|t.id==*tool_id)?;
   if d.tools.iter().any(|t|t.id==*tool_id&&t!=saved) {
    if let Some(existing)=d.tools.iter().find(|t|{let mut candidate=(*t).clone();candidate.id=saved.id.clone();candidate==*saved}){*tool_id=existing.id.clone();continue;}

    let mut tool=saved.clone();let mut n=1;while d.tools.iter().any(|t|t.id==format!("{}-preset-{n}",saved.id)){n+=1;}
    tool.id=format!("{}-preset-{n}",saved.id);*tool_id=tool.id.clone();d.tools.push(tool);
   }else if !d.tools.iter().any(|t|t.id==*tool_id){d.tools.push(saved.clone());}
  }
  d.oid=d.oid.max(d.ops.iter().map(|o|o.id).max().unwrap_or(0))+1;let id=d.oid;
  d.ops.push(Operation{id,name:self.name.clone(),p});for i in sel{if let Some(l)=d.loops.get_mut(*i){l.add_operation(id);}}d.act=id;Some(id)
 }
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn preset_reuses_geometry_and_imports_tools_without_overwriting(){
  let mut d=crate::load_project(include_str!("../tests/data/two_ops_toolchange.project.json")).unwrap().data;
  let mut op=d.ops[0].clone();op.p.surf=true;
  let preset=Preset::capture("Rough cut".into(),&op,&d).unwrap();assert!(!preset.params.surf);assert!(preset.params.tab_pts.is_none());
  d.oid=150;let old=d.loops.clone();let count=d.ops.len();let tool=d.tools.iter_mut().find(|t|t.id==preset.params.tool).unwrap();tool.dia+=1.0;let dia=tool.dia;
  let id=preset.apply(&mut d,&BTreeSet::from([0])).unwrap();assert_eq!(id,151);assert_eq!(d.oid,id);assert_eq!(d.ops.len(),count+1);assert_eq!(d.loops.len(),old.len());assert!(d.loops[0].uses_operation(id));for id in &old[0].ops{assert!(d.loops[0].uses_operation(*id));}
  assert_ne!(d.ops.last().unwrap().p.tool,preset.params.tool);assert_eq!(d.tools.iter().find(|t|t.id==preset.params.tool).unwrap().dia,dia);
  let cutters=d.tools.len();assert!(preset.apply(&mut d,&BTreeSet::from([0])).is_some());assert_eq!(d.tools.len(),cutters);
  assert!(preset.apply(&mut d,&BTreeSet::new()).is_none());
 }
}

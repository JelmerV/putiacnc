//! Transient hover emphasis. Kept in the egui context, never in project or selection state.
use eframe::egui;
fn set(ctx: &egui::Context, key: &str, ids: Vec<i64>) {
    let frame = ctx.frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(key), (frame, ids)));
}
fn get(ctx: &egui::Context, key: &str) -> Vec<i64> {
    ctx.data(|d| d.get_temp::<(u64, Vec<i64>)>(egui::Id::new(key)))
        .filter(|(frame, _)| ctx.frame_nr().saturating_sub(*frame) <= 1)
        .map_or_else(Vec::new, |(_, ids)| ids)
}
pub fn operation(ctx: &egui::Context, id: Option<i64>) {
    set(ctx, "hover_operation", id.into_iter().collect());
}
/// The operation whose card the pointer is over, if any.
pub fn hovered_operation(ctx: &egui::Context) -> Option<i64> {
    get(ctx, "hover_operation").first().copied()
}
pub fn shape(ctx: &egui::Context, ids: Vec<i64>) {
    set(ctx, "hover_shape", ids);
}
pub fn ids(ctx: &egui::Context) -> Vec<i64> {
    let mut ids = get(ctx, "hover_operation");
    ids.extend(get(ctx, "hover_shape"));
    ids.sort_unstable();
    ids.dedup();
    ids
}
pub fn active(ctx: &egui::Context, id: i64) -> bool {
    get(ctx, "hover_operation").contains(&id) || get(ctx, "hover_shape").contains(&id)
}
/// Shapes (by index) the pointer is over in the object list: drawn emphasised on the canvas for this frame and the next.
pub fn loops(ctx: &egui::Context, shapes: Vec<usize>) {
    let frame = ctx.frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("hover_loops"), (frame, shapes)));
}
pub fn hovered_loops(ctx: &egui::Context) -> Vec<usize> {
    ctx.data(|d| d.get_temp::<(u64, Vec<usize>)>(egui::Id::new("hover_loops")))
        .filter(|(frame, _)| ctx.frame_nr().saturating_sub(*frame) <= 1)
        .map_or_else(Vec::new, |(_, s)| s)
}
/// Outlines to draw dashed on the canvas for this frame and the next: where shapes would go back to (the History window's preview).
pub fn ghosts(ctx: &egui::Context, shapes: Vec<putiacnc_core::model::LoopData>) {
    let frame = ctx.frame_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("hover_ghosts"), (frame, shapes)));
}
pub fn hovered_ghosts(ctx: &egui::Context) -> Vec<putiacnc_core::model::LoopData> {
    ctx.data(|d| {
        d.get_temp::<(u64, Vec<putiacnc_core::model::LoopData>)>(egui::Id::new("hover_ghosts"))
    })
    .filter(|(frame, _)| ctx.frame_nr().saturating_sub(*frame) <= 1)
    .map_or_else(Vec::new, |(_, s)| s)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emphasis_handles_shared_shapes_and_expires() {
        let ctx = egui::Context::default();
        shape(&ctx, vec![1, 2]);
        assert!(active(&ctx, 1) && active(&ctx, 2));
        assert!(!active(&ctx, 3));
        operation(&ctx, Some(3));
        assert!(active(&ctx, 3));
        for _ in 0..3 {
            let _ = ctx.run(Default::default(), |_| {});
        }
        assert!(!active(&ctx, 1) && !active(&ctx, 3));
    }
}

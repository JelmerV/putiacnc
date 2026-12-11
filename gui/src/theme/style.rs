//! Turns a [`Theme`] into egui's `Visuals` and `Style`: the one place the interface's colours, type roles, spacing, radii and
//! strokes are set. Widgets read them back from `ui.visuals()` / `ui.style()`, so nothing else edits `Visuals`.
use super::fonts::{MEDIUM, SEMIBOLD};
use super::{Theme, Tokens};
use eframe::egui::{self, FontFamily, FontId, Rounding, Stroke, TextStyle, Vec2, Visuals};

/// The spacing scale, in logical pixels. Layout code uses these steps rather than its own numbers.
pub mod space {
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 6.0;
    pub const M: f32 = 8.0;
    pub const L: f32 = 12.0;
}

/// The corner radii: soft, like the routed fillets of the mark.
pub mod radius {
    /// Small parts: chips, check boxes, badges.
    pub const S: f32 = 3.0;
    /// Buttons, text fields, operation cards, menu items.
    pub const M: f32 = 5.0;
    /// Dialogs, menus, popovers.
    pub const L: f32 = 8.0;
}

/// Line widths.
pub mod stroke {
    /// Outlines and separators.
    pub const HAIRLINE: f32 = 1.0;
    /// The keyboard focus ring and the outline of a pressed widget.
    pub const FOCUS: f32 = 1.5;
}

/// Icon sizes by context (the boxes `icons::paint_icon` draws into).
pub mod icon {
    /// Toolbars and operation cards.
    pub const TOOL: f32 = 16.0;
    /// The header bar.
    pub const HEADER: f32 = 20.0;
}

/// The control height of buttons and fields at the default font size: compact, for a desktop.
pub const CONTROL_HEIGHT: f32 = 28.0;

pub fn apply_style(ctx: &egui::Context, t: &Theme) {
    let k = t.tokens();
    let mut v = if t.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let control = Rounding::same(radius::M);
    let text = Stroke::new(stroke::HAIRLINE, k.text_primary);
    v.override_text_color = None;
    v.panel_fill = k.surface_window;
    v.window_fill = k.surface_raised;
    v.extreme_bg_color = k.surface_sunken;
    v.faint_bg_color = k.surface_faint;
    v.code_bg_color = k.surface_faint;
    v.window_stroke = Stroke::new(stroke::HAIRLINE, k.line_subtle);
    v.window_rounding = Rounding::same(radius::L);
    v.menu_rounding = Rounding::same(radius::L);
    v.selection.bg_fill = k.selection_bg;
    v.selection.stroke = Stroke::new(stroke::HAIRLINE, k.text_on_accent);
    v.hyperlink_color = k.accent;
    v.warn_fg_color = k.warning;
    v.error_fg_color = k.error;
    v.text_cursor = Stroke::new(stroke::FOCUS, k.text_primary);

    // Non-interactive: labels, frames, separators. `weak_bg_fill` is what egui greys out towards (weak text, disabled widgets).
    v.widgets.noninteractive.bg_fill = k.surface_window;
    v.widgets.noninteractive.weak_bg_fill = k.fade;
    v.widgets.noninteractive.bg_stroke = Stroke::new(stroke::HAIRLINE, k.line_subtle);
    v.widgets.noninteractive.fg_stroke = text;
    v.widgets.noninteractive.rounding = control;
    v.widgets.noninteractive.expansion = 0.0;
    // Interactive states: rest, hover, pressed or keyboard-focused (egui draws a focused widget with `active`), and open.
    let edge = Stroke::new(stroke::HAIRLINE, k.line_strong);
    let ring = Stroke::new(stroke::FOCUS, k.focus);
    for (w, fill, outline) in [
        (&mut v.widgets.inactive, k.control_rest, edge),
        (&mut v.widgets.hovered, k.control_hover, edge),
        (&mut v.widgets.active, k.control_active, ring),
        (&mut v.widgets.open, k.control_active, edge),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = outline;
        w.fg_stroke = text;
        w.rounding = control;
        w.expansion = 0.0;
    }
    ctx.set_visuals(v);

    let mut s = (*ctx.style()).clone();
    let size = t.size.clamp(10.0, 24.0);
    let semibold = FontFamily::Name(SEMIBOLD.into());
    s.text_styles = [
        (
            TextStyle::Small,
            FontId::new(size * 0.85, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(size, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(size, FontFamily::Name(MEDIUM.into())),
        ),
        (TextStyle::Heading, FontId::new(size * 1.15, semibold)),
        (
            TextStyle::Monospace,
            FontId::new(size * 0.95, FontFamily::Monospace),
        ),
    ]
    .into();
    s.spacing.item_spacing = Vec2::new(space::M, space::S);
    s.spacing.button_padding = Vec2::new(space::M + space::XXS, space::XS);
    s.spacing.interact_size = Vec2::new(36.0, CONTROL_HEIGHT);
    // 14 px: kept from before the styling system so dialogs keep their size and layout
    s.spacing.window_margin = egui::Margin::same(space::L + space::XXS);
    s.spacing.menu_margin = egui::Margin::same(space::S);
    s.spacing.indent = icon::TOOL;
    s.spacing.icon_width = icon::TOOL;
    s.spacing.icon_width_inner = 10.0;
    // scrollbars get their own lane beside the content instead of floating over it
    s.spacing.scroll = egui::style::ScrollStyle {
        bar_width: space::S,
        handle_min_length: CONTROL_HEIGHT,
        bar_inner_margin: 3.0,
        bar_outer_margin: 0.0,
        ..egui::style::ScrollStyle::solid()
    };
    super::fonts::ensure_fonts(ctx);
    ctx.set_style(s);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(TOKENS_KEY), k));
}

const TOKENS_KEY: &str = "patiocnc.theme.tokens";

/// The tokens [`apply_style`] last handed to egui, for code that draws without the app's [`Theme`] at hand; before the first
/// [`apply_style`] (in tests), the PatioCNC tokens for egui's current light or dark mode.
pub fn tokens(ctx: &egui::Context) -> Tokens {
    ctx.data(|d| d.get_temp::<Tokens>(egui::Id::new(TOKENS_KEY)))
        .unwrap_or_else(|| {
            let dark = ctx.style().visuals.dark_mode;
            Tokens::new(dark, super::Colours::Brand, super::palette::JADE)
        })
}

#[cfg(test)]
mod tests {
    use super::super::{Colours, Desktop};
    use super::*;

    /// `apply_style` puts the tokens where egui reads them: the surfaces, the selection, the focus ring of a pressed or focused
    /// widget, and the fade target that makes egui's weak text the secondary-text token.
    #[test]
    fn the_style_uses_the_tokens() {
        for colours in [Colours::Brand, Colours::Desktop] {
            for dark in [false, true] {
                let t = Theme {
                    dark,
                    colours,
                    ..super::super::for_mode("system", colours, &Desktop::default())
                };
                let k = t.tokens();
                let ctx = egui::Context::default();
                apply_style(&ctx, &t);
                let v = ctx.style().visuals.clone();
                assert_eq!(v.panel_fill, k.surface_window);
                assert_eq!(v.window_fill, k.surface_raised);
                assert_eq!(v.extreme_bg_color, k.surface_sunken);
                assert_eq!(v.selection.bg_fill, k.selection_bg);
                assert_eq!(v.selection.stroke.color, k.text_on_accent);
                assert_eq!(v.widgets.active.bg_stroke.color, k.focus);
                assert_eq!(v.widgets.inactive.bg_stroke.color, k.line_strong);
                assert_eq!(v.weak_text_color(), k.text_secondary());
                assert_eq!(v.error_fg_color, k.error);
                assert_eq!(v.warn_fg_color, k.warning);
            }
        }
    }
}

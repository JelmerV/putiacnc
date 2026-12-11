//! The colour tokens of the interface: the brand palette, and the semantic and component roles derived from it for each mode.
//!
//! Three layers, as in `assets/brand/patiocnc.css` (keep the two in step):
//! - [`palette`]: the five brand colours (decision D4), nothing else;
//! - [`Tokens`]: what a colour is *for* (surfaces, text, lines, accent, status, controls), per light/dark and per colour choice;
//! - the component states (`control_*`, `focus`, `selection_*`) that [`super::apply_style`] maps onto egui's `Visuals`.
//!
//! Widgets ask for a role (`theme.tokens().text_secondary`, or egui's `Visuals`, which `apply_style` fills from these), never for
//! a literal colour. The viewport's functional colours (operations, materials, rapids) are in `viewport.rs` and do not follow the
//! brand accent.
use eframe::egui::Color32;

/// The brand palette (decision D4, `assets/brand/README.md`). Petrol and Jade identify; Carbon, Canvas and the neutrals derived
/// from them carry the surfaces. Jade is never small text on a light surface (2.3:1).
pub mod palette {
    use eframe::egui::Color32;

    pub const CARBON: Color32 = Color32::from_rgb(0x18, 0x23, 0x21);
    pub const PETROL: Color32 = Color32::from_rgb(0x20, 0x5c, 0x4e);
    pub const JADE: Color32 = Color32::from_rgb(0x45, 0xb8, 0x92);
    pub const MIST: Color32 = Color32::from_rgb(0xdc, 0xe7, 0xe3);
    pub const CANVAS: Color32 = Color32::from_rgb(0xf6, 0xf8, 0xf7);
}

/// Where the accent and the neutral surfaces come from (Preferences → Appearance → Colours, decision D6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colours {
    /// The PatioCNC palette: Petrol (light) or Jade (dark) accent on neutrals derived from Carbon and Canvas.
    #[default]
    Brand,
    /// The look before the rebrand: the desktop's accent colour on neutral grey surfaces, like a GNOME app.
    Desktop,
}

impl Colours {
    /// The value kept in settings.json (`"colours"`).
    pub fn key(self) -> &'static str {
        match self {
            Colours::Brand => "patiocnc",
            Colours::Desktop => "desktop",
        }
    }

    /// Reads a settings value; anything unknown (or nothing) is the default, the PatioCNC palette.
    pub fn parse(s: Option<&str>) -> Self {
        match s {
            Some("desktop") => Colours::Desktop,
            _ => Colours::Brand,
        }
    }
}

/// Every colour role of the interface for one mode. Built by [`Tokens::new`]; read through [`super::Theme::tokens`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    // surfaces
    /// The window behind everything (egui's `panel_fill`).
    pub surface_window: Color32,
    /// The header bar, the status bar and the side panels.
    pub surface_panel: Color32,
    /// Dialogs, menus, popovers and cards (egui's `window_fill`).
    pub surface_raised: Color32,
    /// Text fields and the drawing view (egui's `extreme_bg_color`).
    pub surface_sunken: Color32,
    /// Alternate rows and quiet fills (egui's `faint_bg_color`).
    pub surface_faint: Color32,
    /// Dims what is behind a modal window or a tour step.
    pub scrim: Color32,

    // text
    pub text_primary: Color32,
    /// What egui fades disabled widgets and `weak` text towards; `text_secondary` is half way from the text to it.
    pub fade: Color32,
    /// Text on an accent fill (selected items, primary buttons).
    pub text_on_accent: Color32,

    // lines
    /// Separators, window and card outlines (decorative).
    pub line_subtle: Color32,
    /// The outline of buttons and text fields at rest: at least 3:1 against the surfaces with the brand palette.
    pub line_strong: Color32,

    // accent and states
    pub accent: Color32,
    /// The selection fill (selected items, selected text, a pressed toggle).
    pub selection_bg: Color32,
    /// The keyboard focus ring and the outline of a widget being pressed.
    pub focus: Color32,
    /// Neutral control fills at rest, under the pointer and pressed.
    pub control_rest: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,

    // status (functional: the same hues with either colour choice, see [`status`])
    pub error: Color32,
    pub warning: Color32,
    pub success: Color32,
    pub info: Color32,
    /// The amber of a count of warnings on a badge.
    pub attention: Color32,

    // identity
    /// The fill of a brand panel (the Setup welcome): Petrol in both modes, or the desktop's accent.
    pub brand_fill: Color32,
    /// Text and the mark on [`Tokens::brand_fill`].
    pub text_on_brand: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The text colour for a desktop accent of any colour: white, as desktops draw it, while it reaches 3:1 (WCAG's floor for
/// large and bold text, which is what sits on an accent), else black (a light accent such as yellow).
pub fn ink_on(bg: Color32) -> Color32 {
    if contrast(Color32::WHITE, bg) >= 3.0 {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

/// Black or white, whichever has the higher contrast on `bg`: text on a colour that carries data (an operation's colour).
pub fn best_ink(bg: Color32) -> Color32 {
    if contrast(Color32::WHITE, bg) >= contrast(Color32::BLACK, bg) {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

/// WCAG 2.x relative luminance of an opaque colour.
pub fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG 2.x contrast ratio between two opaque colours (1 to 21).
pub fn contrast(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Half way from `c` to `target`, exactly as egui greys out text and disabled widgets (`ecolor::tint_color_towards` on opaque
/// colours), so the contrast test measures what is drawn.
#[cfg(test)]
fn tint_towards(c: Color32, target: Color32) -> Color32 {
    rgb(
        c.r() / 2 + target.r() / 2,
        c.g() / 2 + target.g() / 2,
        c.b() / 2 + target.b() / 2,
    )
}

impl Tokens {
    /// The tokens for a mode. `desktop_accent` is used only with [`Colours::Desktop`].
    pub fn new(dark: bool, colours: Colours, desktop_accent: Color32) -> Self {
        let status = Status::for_mode(dark);
        match (colours, dark) {
            (Colours::Brand, false) => Tokens {
                surface_window: palette::CANVAS,
                surface_panel: rgb(0xeb, 0xf0, 0xee),
                surface_raised: Color32::WHITE,
                surface_sunken: Color32::WHITE,
                surface_faint: rgb(0xf0, 0xf4, 0xf2),
                scrim: Color32::from_black_alpha(110),
                text_primary: palette::CARBON,
                fade: rgb(0xb0, 0xbd, 0xb8),
                text_on_accent: palette::CANVAS,
                line_subtle: rgb(0xd3, 0xdd, 0xd9),
                line_strong: rgb(0x76, 0x89, 0x83),
                accent: palette::PETROL,
                selection_bg: palette::PETROL,
                focus: palette::PETROL,
                control_rest: rgb(0xe4, 0xeb, 0xe8),
                control_hover: palette::MIST,
                control_active: rgb(0xcd, 0xd8, 0xd4),
                error: status.error,
                warning: status.warning,
                success: status.success,
                info: status.info,
                attention: status.attention,
                brand_fill: palette::PETROL,
                text_on_brand: palette::CANVAS,
            },
            (Colours::Brand, true) => Tokens {
                surface_window: palette::CARBON,
                surface_panel: rgb(0x1d, 0x2a, 0x27),
                surface_raised: rgb(0x22, 0x31, 0x2e),
                surface_sunken: rgb(0x12, 0x1b, 0x19),
                surface_faint: rgb(0x1e, 0x2b, 0x28),
                scrim: Color32::from_black_alpha(140),
                text_primary: palette::CANVAS,
                fade: rgb(0x2a, 0x3a, 0x36),
                text_on_accent: palette::CARBON,
                line_subtle: rgb(0x2e, 0x3e, 0x3a),
                line_strong: rgb(0x6b, 0x85, 0x7f),
                accent: palette::JADE,
                selection_bg: palette::JADE,
                focus: palette::JADE,
                // a step lighter than the raised surface, so a slider's rail and a field's fill show on a dialog
                control_rest: rgb(0x2e, 0x40, 0x3b),
                control_hover: rgb(0x36, 0x4a, 0x45),
                control_active: rgb(0x3f, 0x54, 0x4e),
                error: status.error,
                warning: status.warning,
                success: status.success,
                info: status.info,
                attention: status.attention,
                brand_fill: palette::PETROL,
                text_on_brand: palette::CANVAS,
            },
            // The look before the rebrand, value for value (Adwaita-like greys and the desktop's accent).
            (Colours::Desktop, false) => Tokens {
                surface_window: rgb(0xfa, 0xfa, 0xfa),
                surface_panel: rgb(0xeb, 0xeb, 0xeb),
                surface_raised: Color32::WHITE,
                surface_sunken: Color32::WHITE,
                surface_faint: rgb(0xf2, 0xf2, 0xf2),
                scrim: Color32::from_black_alpha(110),
                text_primary: rgb(0x2e, 0x2e, 0x32),
                fade: rgb(0xfa, 0xfa, 0xfa),
                text_on_accent: ink_on(desktop_accent),
                line_subtle: rgb(0xd5, 0xd5, 0xd5),
                line_strong: rgb(0xc4, 0xc4, 0xc4),
                accent: desktop_accent,
                selection_bg: desktop_accent,
                focus: desktop_accent,
                control_rest: rgb(0xe6, 0xe6, 0xe6),
                control_hover: rgb(0xdc, 0xdc, 0xdc),
                control_active: rgb(0xd0, 0xd0, 0xd0),
                error: status.error,
                warning: status.warning,
                success: status.success,
                info: status.info,
                attention: status.attention,
                brand_fill: desktop_accent,
                text_on_brand: ink_on(desktop_accent),
            },
            (Colours::Desktop, true) => Tokens {
                surface_window: rgb(0x24, 0x24, 0x24),
                surface_panel: rgb(0x30, 0x30, 0x30),
                surface_raised: rgb(0x38, 0x38, 0x38),
                surface_sunken: rgb(0x1e, 0x1e, 0x1e),
                surface_faint: rgb(0x2a, 0x2a, 0x2a),
                scrim: Color32::from_black_alpha(140),
                text_primary: Color32::WHITE,
                fade: rgb(0x24, 0x24, 0x24),
                text_on_accent: ink_on(desktop_accent),
                line_subtle: rgb(0x44, 0x44, 0x44),
                line_strong: rgb(0x4e, 0x4e, 0x4e),
                accent: desktop_accent,
                selection_bg: desktop_accent,
                focus: desktop_accent,
                control_rest: rgb(0x3b, 0x3b, 0x3b),
                control_hover: rgb(0x45, 0x45, 0x45),
                control_active: rgb(0x50, 0x50, 0x50),
                error: status.error,
                warning: status.warning,
                success: status.success,
                info: status.info,
                attention: status.attention,
                brand_fill: desktop_accent,
                text_on_brand: ink_on(desktop_accent),
            },
        }
    }

    #[cfg(test)]
    /// Secondary text (`ui.weak`, hints): what egui draws, half way from the text to [`Tokens::fade`].
    pub fn text_secondary(&self) -> Color32 {
        tint_towards(self.text_primary, self.fade)
    }
}

/// The status hues of a mode. Functional: they mean the same with either colour choice, so they do not follow the accent,
/// and code that knows only light or dark (`msg::colour`) can use them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Status {
    pub error: Color32,
    pub warning: Color32,
    pub success: Color32,
    /// News and information.
    pub info: Color32,
    /// The amber of counts and notes that want a look: text (4.5:1 on the surfaces) and the fill of small badges.
    pub attention: Color32,
}

/// The status hues for light or dark.
pub fn status(dark: bool) -> Status {
    Status::for_mode(dark)
}

impl Status {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Status {
                error: rgb(0xff, 0x86, 0x70),
                warning: rgb(0xff, 0x95, 0x2e),
                success: rgb(0x8f, 0xd1, 0x7f),
                info: rgb(0x7c, 0xb7, 0xff),
                attention: rgb(0xf8, 0xe4, 0x5c),
            }
        } else {
            Status {
                error: rgb(0xa5, 0x1d, 0x2d),
                // darker than the orange before (#d35400, 3.6:1), so warning text reads at 4.5:1 or more on the light surfaces
                warning: rgb(0xa8, 0x45, 0x00),
                success: rgb(0x27, 0x6e, 0x2c),
                info: rgb(0x1f, 0x5f, 0xb5),
                attention: rgb(0x8a, 0x62, 0x00),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [(bool, Colours); 4] = [
        (false, Colours::Brand),
        (true, Colours::Brand),
        (false, Colours::Desktop),
        (true, Colours::Desktop),
    ];
    const DESKTOP_BLUE: Color32 = Color32::from_rgb(0x35, 0x84, 0xe4);

    /// Body and secondary text reach WCAG AA (4.5:1) on every surface text sits on, in every mode; selected text on the
    /// selection fill too. With the PatioCNC palette the outlines of controls and the focus ring reach 3:1 (WCAG 1.4.11).
    #[test]
    fn text_and_controls_have_enough_contrast_in_every_mode() {
        let mut low = Vec::new();
        for (dark, colours) in ALL {
            let t = Tokens::new(dark, colours, DESKTOP_BLUE);
            let surfaces = [
                ("window", t.surface_window),
                ("panel", t.surface_panel),
                ("raised", t.surface_raised),
                ("sunken", t.surface_sunken),
                ("control", t.control_rest),
            ];
            let mut need = |what: &str, fg: Color32, bg: (&str, Color32), min: f64| {
                let r = contrast(fg, bg.1);
                if r < min {
                    low.push(format!(
                        "{} {colours:?}: {what} on {} is {r:.2}:1 (needs {min})",
                        if dark { "dark" } else { "light" },
                        bg.0
                    ));
                }
            };
            for s in surfaces {
                need("text", t.text_primary, s, 4.5);
                need("error", t.error, s, 4.5);
                need("warning", t.warning, s, 4.5);
                need("success", t.success, s, 4.5);
                need("info", t.info, s, 4.5);
            }
            // a desktop accent is whatever the desktop chose: its text reaches 3:1 (see `ink_on`)
            let floor = if colours == Colours::Brand { 4.5 } else { 3.0 };
            need(
                "brand text",
                t.text_on_brand,
                ("brand", t.brand_fill),
                floor,
            );
            need(
                "selected text",
                t.text_on_accent,
                ("selection", t.selection_bg),
                floor,
            );
            // the attention colour marks counts and notes as text, and fills small badges
            for s in &surfaces[..4] {
                need("attention", t.attention, *s, 4.5);
            }
            if colours == Colours::Brand {
                for s in &surfaces[..4] {
                    need("secondary text", t.text_secondary(), *s, 4.5);
                    need("accent text", t.accent, *s, 4.5);
                    need("control outline", t.line_strong, *s, 3.0);
                    need("focus ring", t.focus, *s, 3.0);
                }
            }
        }
        assert!(low.is_empty(), "{}", low.join("\n"));
    }

    /// Jade is never text on a light surface (2.3:1 on Canvas): no light token that is drawn as text is Jade.
    #[test]
    fn jade_is_not_text_on_light_surfaces() {
        let t = Tokens::new(false, Colours::Brand, DESKTOP_BLUE);
        for c in [
            t.text_primary,
            t.text_secondary(),
            t.text_on_accent,
            t.accent,
            t.success,
        ] {
            assert_ne!(c, palette::JADE);
        }
        assert!(contrast(palette::JADE, palette::CANVAS) < 2.5);
    }

    /// *Colours: Desktop* gives back the look before the rebrand: the desktop's accent and the grey surfaces it always had.
    #[test]
    fn the_desktop_choice_keeps_the_desktop_accent_and_the_old_greys() {
        let green = Color32::from_rgb(0x3a, 0x94, 0x4a);
        let light = Tokens::new(false, Colours::Desktop, green);
        let dark = Tokens::new(true, Colours::Desktop, green);
        assert_eq!(
            (light.accent, light.selection_bg, light.focus),
            (green, green, green)
        );
        assert_eq!(light.surface_window, rgb(0xfa, 0xfa, 0xfa));
        assert_eq!(dark.surface_window, rgb(0x24, 0x24, 0x24));
        assert_eq!(dark.text_primary, Color32::WHITE);
        // and the brand choice ignores the desktop's accent
        assert_eq!(
            Tokens::new(false, Colours::Brand, green).accent,
            palette::PETROL
        );
        assert_eq!(
            Tokens::new(true, Colours::Brand, green).accent,
            palette::JADE
        );
    }

    /// Text on a desktop accent is white, as on the desktop, unless the accent is too light for it (yellow gets black).
    #[test]
    fn text_on_any_desktop_accent_is_readable() {
        let yellow = Color32::from_rgb(0xe5, 0xa5, 0x0a);
        assert_eq!(ink_on(yellow), Color32::BLACK);
        assert_eq!(ink_on(DESKTOP_BLUE), Color32::WHITE);
        // text on a data colour takes whichever reads better, so the same blue gets black
        assert_eq!(best_ink(DESKTOP_BLUE), Color32::BLACK);
        assert_eq!(best_ink(palette::PETROL), Color32::WHITE);
        assert_eq!(ink_on(Color32::from_rgb(0x9a, 0x2d, 0xb0)), Color32::WHITE);
    }

    #[test]
    fn the_colour_setting_reads_and_writes_the_same_words() {
        for c in [Colours::Brand, Colours::Desktop] {
            assert_eq!(Colours::parse(Some(c.key())), c);
        }
        assert_eq!(Colours::parse(None), Colours::Brand);
        assert_eq!(Colours::parse(Some("purple")), Colours::Brand);
    }

    /// `assets/brand/patiocnc.css` and the Rust palette name the same five colours.
    #[test]
    fn the_palette_matches_the_brand_css() {
        let css = include_str!("../../../assets/brand/patiocnc.css");
        for (name, c) in [
            ("carbon", palette::CARBON),
            ("petrol", palette::PETROL),
            ("jade", palette::JADE),
            ("mist", palette::MIST),
            ("canvas", palette::CANVAS),
        ] {
            let want = format!("--patio-{name}: #{:02x}{:02x}{:02x};", c.r(), c.g(), c.b());
            assert!(css.contains(&want), "patiocnc.css lacks {want}");
        }
    }
}

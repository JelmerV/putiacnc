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

/// The brand palette (decision D4, `assets/brand/README.md`): the logo, the promotional pictures and the website use it as it is.
/// In the app Petrol and Jade identify (the selection, the focus ring, primary actions, the brand panel); the surfaces are neutral
/// greys and charcoals of their own, without the palette's green tint. Jade is never small text on a light surface (2.3:1).
pub mod palette {
    use eframe::egui::Color32;

    pub const CARBON: Color32 = Color32::from_rgb(0x18, 0x23, 0x21);
    pub const PETROL: Color32 = Color32::from_rgb(0x20, 0x5c, 0x4e);
    pub const JADE: Color32 = Color32::from_rgb(0x45, 0xb8, 0x92);
    #[allow(
        dead_code,
        reason = "part of the canonical palette (logo, website); the app's surfaces are neutral"
    )]
    pub const MIST: Color32 = Color32::from_rgb(0xdc, 0xe7, 0xe3);
    pub const CANVAS: Color32 = Color32::from_rgb(0xf6, 0xf8, 0xf7);
}

/// Where the accent and the neutral surfaces come from (Preferences → Appearance → Colours, decision D6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colours {
    /// The PatioCNC palette: Petrol (light) or Jade (dark) accent on neutral grey (light) or charcoal (dark) surfaces.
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
    /// The accent as text and links on the surfaces: the accent itself with the PatioCNC colours; a desktop accent is darkened
    /// (light) or lightened (dark) until it reaches 4.5:1 on the window, panel and raised surfaces.
    pub accent_text: Color32,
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

/// The surfaces text sits on with *Colours: Desktop*: window, panel and raised (light, then dark).
const DESKTOP_LIGHT_SURFACES: [Color32; 3] =
    [rgb(0xfa, 0xfa, 0xfa), rgb(0xeb, 0xeb, 0xeb), Color32::WHITE];
const DESKTOP_DARK_SURFACES: [Color32; 3] = [
    rgb(0x24, 0x24, 0x24),
    rgb(0x30, 0x30, 0x30),
    rgb(0x38, 0x38, 0x38),
];

/// WCAG AA for ordinary text: every text the interface draws on a fill reaches it, on an accent fill too.
pub const TEXT_CONTRAST: f64 = 4.5;

/// The text colour for a fill of any colour: white while it reaches 4.5:1, else black (which then always does: one of the two
/// reaches 4.58:1 on any colour).
pub fn ink_on(bg: Color32) -> Color32 {
    if contrast(Color32::WHITE, bg) >= TEXT_CONTRAST {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

/// A desktop accent as a fill that carries text: unchanged when white text reaches 4.5:1 on it; darkened just enough for white
/// when that keeps the colour (a mid blue, green or red, as desktops draw selected items with white text); else, for a light
/// accent such as yellow, unchanged with black text. Returns the fill and its text colour, which reach 4.5:1 together.
pub fn accent_fill(accent: Color32) -> (Color32, Color32) {
    if contrast(Color32::WHITE, accent) >= TEXT_CONTRAST {
        return (accent, Color32::WHITE);
    }
    // up to a quarter darker still reads as the same accent; past that the desktop chose a light colour, and black suits it
    for step in 1..=25 {
        let c = scale(accent, 1.0 - step as f32 / 100.0);
        if contrast(Color32::WHITE, c) >= TEXT_CONTRAST {
            return (c, Color32::WHITE);
        }
    }
    (accent, Color32::BLACK)
}

/// The accent as text on the given surfaces: towards black (light surfaces) or white (dark ones), in small steps, until it
/// reaches 4.5:1 on all of them.
fn readable_on(accent: Color32, surfaces: &[Color32], dark: bool) -> Color32 {
    let ok = |c: Color32| surfaces.iter().all(|s| contrast(c, *s) >= TEXT_CONTRAST);
    let mut c = accent;
    for i in 1..=100 {
        if ok(c) {
            return c;
        }
        let t = i as f32 / 100.0;
        c = if dark {
            lerp(accent, Color32::WHITE, t)
        } else {
            scale(accent, 1.0 - t)
        };
    }
    c
}

/// Each channel multiplied by `f` (0 to 1): the same hue, darker.
fn scale(c: Color32, f: f32) -> Color32 {
    let m = |v: u8| (f32::from(v) * f).round().clamp(0.0, 255.0) as u8;
    rgb(m(c.r()), m(c.g()), m(c.b()))
}

/// `t` of the way from `a` to `b`.
fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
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
        let (fill, fill_ink) = accent_fill(desktop_accent);
        match (colours, dark) {
            // Neutral greys carry the surfaces, so the drawing and the machining colours get the attention; Petrol marks only
            // what is chosen, active or focused, and the brand itself.
            (Colours::Brand, false) => Tokens {
                surface_window: rgb(0xf5, 0xf5, 0xf6),
                surface_panel: rgb(0xec, 0xec, 0xee),
                surface_raised: Color32::WHITE,
                surface_sunken: Color32::WHITE,
                surface_faint: rgb(0xf0, 0xf0, 0xf2),
                scrim: Color32::from_black_alpha(110),
                text_primary: rgb(0x1d, 0x1d, 0x1f),
                fade: rgb(0xab, 0xab, 0xaf),
                text_on_accent: palette::CANVAS,
                line_subtle: rgb(0xdd, 0xdd, 0xe0),
                line_strong: rgb(0x7a, 0x7a, 0x80),
                accent: palette::PETROL,
                accent_text: palette::PETROL,
                selection_bg: palette::PETROL,
                focus: palette::PETROL,
                // quiet fills without outlines (buttons, combo boxes): a visible step from rest to hover to pressed
                control_rest: rgb(0xe6, 0xe6, 0xe8),
                control_hover: rgb(0xdb, 0xdb, 0xde),
                control_active: rgb(0xce, 0xce, 0xd2),
                error: status.error,
                warning: status.warning,
                success: status.success,
                info: status.info,
                attention: status.attention,
                brand_fill: palette::PETROL,
                text_on_brand: palette::CANVAS,
            },
            (Colours::Brand, true) => Tokens {
                surface_window: rgb(0x1c, 0x1d, 0x1f),
                surface_panel: rgb(0x22, 0x23, 0x25),
                surface_raised: rgb(0x28, 0x29, 0x2c),
                surface_sunken: rgb(0x16, 0x17, 0x18),
                surface_faint: rgb(0x21, 0x22, 0x24),
                scrim: Color32::from_black_alpha(140),
                text_primary: rgb(0xec, 0xec, 0xee),
                fade: rgb(0x38, 0x39, 0x3c),
                text_on_accent: palette::CARBON,
                line_subtle: rgb(0x33, 0x34, 0x37),
                line_strong: rgb(0x76, 0x78, 0x7e),
                accent: palette::JADE,
                accent_text: palette::JADE,
                selection_bg: palette::JADE,
                focus: palette::JADE,
                // a step lighter than the raised surface, so a slider's rail and a button's fill show on a dialog
                control_rest: rgb(0x31, 0x32, 0x36),
                control_hover: rgb(0x3b, 0x3c, 0x41),
                control_active: rgb(0x47, 0x48, 0x4e),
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
                text_on_accent: fill_ink,
                line_subtle: rgb(0xd5, 0xd5, 0xd5),
                line_strong: rgb(0xc4, 0xc4, 0xc4),
                accent: desktop_accent,
                accent_text: readable_on(desktop_accent, &DESKTOP_LIGHT_SURFACES, false),
                selection_bg: fill,
                focus: desktop_accent,
                control_rest: rgb(0xe6, 0xe6, 0xe6),
                control_hover: rgb(0xdc, 0xdc, 0xdc),
                control_active: rgb(0xd0, 0xd0, 0xd0),
                error: status.error,
                warning: status.warning,
                success: status.success,
                info: status.info,
                attention: status.attention,
                brand_fill: fill,
                text_on_brand: fill_ink,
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
                text_on_accent: fill_ink,
                line_subtle: rgb(0x44, 0x44, 0x44),
                line_strong: rgb(0x4e, 0x4e, 0x4e),
                accent: desktop_accent,
                accent_text: readable_on(desktop_accent, &DESKTOP_DARK_SURFACES, true),
                selection_bg: fill,
                focus: desktop_accent,
                control_rest: rgb(0x3b, 0x3b, 0x3b),
                control_hover: rgb(0x45, 0x45, 0x45),
                control_active: rgb(0x50, 0x50, 0x50),
                error: status.error,
                warning: status.warning,
                success: status.success,
                info: status.info,
                attention: status.attention,
                brand_fill: fill,
                text_on_brand: fill_ink,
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
            // text on any accent fill is ordinary text: 4.5:1, on a desktop accent too (see `accent_fill`)
            let floor = TEXT_CONTRAST;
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
            for s in &surfaces[..3] {
                need("link text", t.accent_text, *s, 4.5);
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
        assert_eq!((light.accent, light.focus), (green, green));
        // the fill under selected text keeps the hue, darkened just enough for white text
        assert_eq!(light.selection_bg, accent_fill(green).0);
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

    /// Text on a desktop accent reaches 4.5:1 whatever the accent: a mid colour is darkened a little and keeps white text, as
    /// on the desktop; a light one (yellow) keeps its colour and gets black text. Swept over a grid of colours and the accents of
    /// GNOME and KDE; the link colour too.
    #[test]
    fn text_on_any_desktop_accent_is_readable() {
        let yellow = Color32::from_rgb(0xe5, 0xa5, 0x0a);
        assert_eq!(accent_fill(yellow), (yellow, Color32::BLACK));
        let (blue, ink) = accent_fill(DESKTOP_BLUE);
        assert_eq!(ink, Color32::WHITE);
        assert!(
            blue.b() > blue.r() && blue.b() > blue.g(),
            "still blue: {blue:?}"
        );
        let purple = Color32::from_rgb(0x9a, 0x2d, 0xb0);
        assert_eq!(accent_fill(purple), (purple, Color32::WHITE));
        // text on a data colour takes whichever reads better
        assert_eq!(best_ink(DESKTOP_BLUE), Color32::BLACK);
        assert_eq!(best_ink(palette::PETROL), Color32::WHITE);
        let mut accents = vec![
            DESKTOP_BLUE,
            yellow,
            rgb(0x3d, 0xae, 0xe9), // KDE Breeze highlight
            rgb(0x2e, 0xc2, 0x7e), // GNOME green
            rgb(0xe6, 0x61, 0x00), // GNOME orange
            rgb(0xd5, 0x61, 0x99), // GNOME pink
            rgb(0x6f, 0x83, 0x96), // GNOME slate
            Color32::WHITE,
            Color32::BLACK,
        ];
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    accents.push(rgb(r, g, b));
                }
            }
        }
        for a in accents {
            let (fill, ink) = accent_fill(a);
            assert!(
                contrast(ink, fill) >= TEXT_CONTRAST,
                "{a:?}: {fill:?} / {ink:?}"
            );
            assert!(contrast(ink_on(a), a) >= TEXT_CONTRAST, "ink_on {a:?}");
            for dark in [false, true] {
                let t = Tokens::new(dark, Colours::Desktop, a);
                let surfaces = if dark {
                    DESKTOP_DARK_SURFACES
                } else {
                    DESKTOP_LIGHT_SURFACES
                };
                for s in surfaces {
                    assert!(
                        contrast(t.accent_text, s) >= TEXT_CONTRAST,
                        "link {a:?} dark={dark}"
                    );
                }
            }
        }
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

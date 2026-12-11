//! The viewport's functional colours: the stock materials, the operation colours, shapes, rapids and the grid of the drawing
//! view. They carry meaning on the canvas and in the 3D preview, so they do not follow the brand accent or the colour choice
//! (only the grid follows the surface it is drawn on). Interface colours are in `tokens.rs`.
use super::{Colours, Theme};
use eframe::egui::Color32;

#[derive(Clone, Copy)]
pub struct Material {
    pub fill: Color32,
    pub stroke: Color32,
    pub top: Color32,
    pub side: Color32,
    /** speckle strength, 0 = smooth */
    pub grain: f32,
    /** wood grain strength in the 3D preview, 0 = none */
    pub rings: f32,
    /** brushed-metal streaks in the 3D preview, 0 = none */
    pub brush: f32,
}

impl Theme {
    /// The grid of the drawing view: a step off the view's own surface.
    pub fn grid(&self) -> Color32 {
        match (self.colours, self.dark) {
            (Colours::Brand, false) => rgb(0xe8, 0xe8, 0xeb),
            (Colours::Brand, true) => rgb(0x24, 0x25, 0x28),
            (Colours::Desktop, false) => rgb(0xec, 0xec, 0xec),
            (Colours::Desktop, true) => rgb(0x2a, 0x2a, 0x2a),
        }
    }
    /// Colours of the stock for a material ("wood", "darkwood", "plywood", "mdf", "acrylic", "metal", "foam" or "paper"; anything else reads as wood):
    /// 2D fill and outline, and the top and side faces in the 3D view.
    pub fn material(&self, mat: &str) -> Material {
        let c = |r, g, b| rgb(r, g, b);
        match (mat, self.dark) {
            ("metal", false) => Material {
                fill: c(0xcf, 0xd4, 0xda),
                stroke: c(0x8a, 0x92, 0x9c),
                top: c(190, 196, 204),
                side: c(150, 156, 166),
                grain: 0.0,
                rings: 0.0,
                brush: 1.0,
            },
            ("metal", true) => Material {
                fill: c(0x3a, 0x3e, 0x44),
                stroke: c(0x8c, 0x93, 0x9c),
                top: c(170, 176, 186),
                side: c(120, 126, 136),
                grain: 0.0,
                rings: 0.0,
                brush: 1.0,
            },
            ("foam", false) => Material {
                fill: c(0x3a, 0x3b, 0x3f),
                stroke: c(0x1c, 0x1c, 0x1e),
                top: c(78, 79, 84),
                side: c(54, 55, 59),
                grain: 1.0,
                rings: 0.0,
                brush: 0.0,
            },
            ("foam", true) => Material {
                fill: c(0x46, 0x47, 0x4b),
                stroke: c(0x84, 0x85, 0x8a),
                top: c(88, 89, 94),
                side: c(62, 63, 68),
                grain: 1.0,
                rings: 0.0,
                brush: 0.0,
            },
            ("plywood", false) => Material {
                fill: c(0xf2, 0xe6, 0xc8),
                stroke: c(0xb0, 0x94, 0x5a),
                top: c(236, 214, 168),
                side: c(200, 172, 120),
                grain: 0.0,
                rings: 0.35,
                brush: 0.0,
            },
            ("plywood", true) => Material {
                fill: c(0x66, 0x58, 0x3e),
                stroke: c(0xc0, 0xa8, 0x78),
                top: c(214, 188, 140),
                side: c(166, 138, 96),
                grain: 0.0,
                rings: 0.35,
                brush: 0.0,
            },
            ("mdf", false) => Material {
                fill: c(0xcf, 0xb8, 0x98),
                stroke: c(0x8a, 0x70, 0x4c),
                top: c(176, 140, 104),
                side: c(140, 108, 76),
                grain: 0.45,
                rings: 0.0,
                brush: 0.0,
            },
            ("mdf", true) => Material {
                fill: c(0x4e, 0x40, 0x30),
                stroke: c(0xa8, 0x8c, 0x66),
                top: c(166, 130, 96),
                side: c(126, 96, 68),
                grain: 0.45,
                rings: 0.0,
                brush: 0.0,
            },
            ("acrylic", false) => Material {
                fill: c(0xd6, 0xec, 0xf2),
                stroke: c(0x6a, 0xa0, 0xb0),
                top: c(190, 226, 236),
                side: c(120, 170, 186),
                grain: 0.0,
                rings: 0.0,
                brush: 0.0,
            },
            ("acrylic", true) => Material {
                fill: c(0x2c, 0x44, 0x4c),
                stroke: c(0x6a, 0xa8, 0xb8),
                top: c(170, 214, 226),
                side: c(100, 150, 166),
                grain: 0.0,
                rings: 0.0,
                brush: 0.0,
            },
            ("paper", false) => Material {
                fill: c(0xfb, 0xfa, 0xf4),
                stroke: c(0xb8, 0xb4, 0xa4),
                top: c(250, 248, 240),
                side: c(214, 210, 198),
                grain: 0.0,
                rings: 0.0,
                brush: 0.0,
            },
            ("paper", true) => Material {
                fill: c(0x4a, 0x4a, 0x46),
                stroke: c(0xa8, 0xa6, 0x9a),
                top: c(236, 234, 226),
                side: c(200, 196, 186),
                grain: 0.0,
                rings: 0.0,
                brush: 0.0,
            },
            ("darkwood", false) => Material {
                fill: c(0xb9, 0x9a, 0x7e),
                stroke: c(0x5e, 0x40, 0x2a),
                top: c(112, 76, 52),
                side: c(78, 52, 34),
                grain: 0.0,
                rings: 1.0,
                brush: 0.0,
            },
            ("darkwood", true) => Material {
                fill: c(0x2e, 0x21, 0x19),
                stroke: c(0x9a, 0x76, 0x56),
                top: c(112, 76, 52),
                side: c(78, 52, 34),
                grain: 0.0,
                rings: 1.0,
                brush: 0.0,
            },
            (_, false) => Material {
                fill: c(0xe9, 0xdb, 0xc3),
                stroke: c(0xa0, 0x7c, 0x45),
                top: c(226, 190, 142),
                side: c(190, 150, 104),
                grain: 0.0,
                rings: 1.0,
                brush: 0.0,
            },
            (_, true) => Material {
                fill: c(0x5c, 0x4b, 0x36),
                stroke: c(0xb4, 0x96, 0x6c),
                top: c(196, 158, 112),
                side: c(150, 116, 78),
                grain: 0.0,
                rings: 1.0,
                brush: 0.0,
            },
        }
    }
    pub fn shape_idle(&self) -> Color32 {
        if self.dark {
            Color32::from_gray(150)
        } else {
            Color32::from_gray(100)
        }
    }
    pub fn shape_selected(&self) -> Color32 {
        if self.dark {
            Color32::WHITE
        } else {
            rgb(0x10, 0x10, 0x10)
        }
    }
    pub fn rapid(&self) -> Color32 {
        if self.dark {
            Color32::from_gray(110)
        } else {
            Color32::from_gray(170)
        }
    }
    pub fn hud(&self) -> Color32 {
        self.text()
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Per-operation colours (Adwaita palette; lighter tints on dark backgrounds).
pub fn op_color(i: usize, dark: bool) -> Color32 {
    const L: [Color32; 6] = [
        rgb(0x1c, 0x71, 0xd8),
        rgb(0xe6, 0x61, 0x00),
        rgb(0x26, 0xa2, 0x69),
        rgb(0x91, 0x41, 0xac),
        rgb(0xc8, 0x88, 0x00),
        rgb(0x21, 0x90, 0xa4),
    ];
    const D: [Color32; 6] = [
        rgb(0x62, 0xa0, 0xea),
        rgb(0xff, 0xa3, 0x48),
        rgb(0x57, 0xe3, 0x89),
        rgb(0xdc, 0x8a, 0xdd),
        rgb(0xf8, 0xe4, 0x5c),
        rgb(0x5b, 0xc8, 0xaf),
    ];
    if dark {
        D[i % 6]
    } else {
        L[i % 6]
    }
}

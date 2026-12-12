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
            // the default stock in the drawing: a light, desaturated sand (light) or warm grey (dark), so the shapes and
            // toolpaths on it are what stands out; the 3D faces stay wood
            (_, false) => Material {
                fill: c(0xe7, 0xdf, 0xd1),
                stroke: c(0xa8, 0x97, 0x7a),
                top: c(226, 190, 142),
                side: c(190, 150, 104),
                grain: 0.0,
                rings: 1.0,
                brush: 0.0,
            },
            (_, true) => Material {
                fill: c(0x3f, 0x3a, 0x33),
                stroke: c(0x9c, 0x8c, 0x74),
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

/// Per-operation colours, also the layers' when they have none of their own: six restrained hues (blue, terracotta, green,
/// violet, ochre, teal), at least 3:1 against the default stock and the drawing's background in their mode, lighter tints on
/// dark. A colour the user gives a layer is used as it is. Stronger colours stay for the selection, warnings and collisions.
pub fn op_color(i: usize, dark: bool) -> Color32 {
    if dark {
        OP_DARK[i % 6]
    } else {
        OP_LIGHT[i % 6]
    }
}

const OP_LIGHT: [Color32; 6] = [
    rgb(0x30, 0x66, 0xb8),
    rgb(0xc2, 0x56, 0x2a),
    rgb(0x3e, 0x8a, 0x3a),
    rgb(0x7b, 0x55, 0xa8),
    rgb(0x9a, 0x7a, 0x16),
    rgb(0x1a, 0x85, 0x80),
];
const OP_DARK: [Color32; 6] = [
    rgb(0x6a, 0xa8, 0xe8),
    rgb(0xe5, 0x9a, 0x73),
    rgb(0x8c, 0xc4, 0x7a),
    rgb(0xb4, 0x9b, 0xdc),
    rgb(0xda, 0xcf, 0x52),
    rgb(0x5e, 0xcc, 0xb4),
];

#[cfg(test)]
mod tests {
    use super::super::{for_mode, Colours, Desktop};
    use super::*;

    /// Every operation colour stands out from the default stock and from the drawing's background in its mode (3:1, as a
    /// graphic), and the six stay apart from each other.
    #[test]
    fn operation_colours_show_on_the_stock_and_differ() {
        for dark in [false, true] {
            let th = super::super::Theme {
                dark,
                ..for_mode("light", Colours::Brand, &Desktop::default())
            };
            let stock = th.material("wood").fill;
            let view = th.tokens().surface_sunken;
            for i in 0..6 {
                let c = op_color(i, dark);
                for bg in [stock, view] {
                    let r = super::super::contrast(c, bg);
                    assert!(r >= 3.0, "op {i} dark={dark}: {r:.2}:1 on {bg:?}");
                }
                for j in 0..i {
                    let o = op_color(j, dark);
                    let d = (i32::from(c.r()) - i32::from(o.r())).abs()
                        + (i32::from(c.g()) - i32::from(o.g())).abs()
                        + (i32::from(c.b()) - i32::from(o.b())).abs();
                    assert!(d > 90, "ops {j} and {i} dark={dark} are too alike");
                }
            }
        }
    }
}

# PatioCNC brand

The identity the fork takes on in the [PatioCNC rebrand](../../docs/devlog/rebrand-patiocnc/README.md). Added in phase 0
(10 Dec 2026). Nothing in the app, the packaging or the website uses these files yet: phase 5 turns them into the app icon set,
favicons and banners, phase 7 into the app's theme and fonts.

**PatioCNC — From design to machining.** Modern CAM software for CNC routers: professional, approachable, precise.

## Files

| File | What it is |
|---|---|
| [`reference/brand-guidelines.webp`](reference/brand-guidelines.webp) | The brand sheet: primary logo, icon mark, banner lockup, palette, typography, visual language. **Canonical.** |
| [`reference/brand-overview.webp`](reference/brand-overview.webp) | Mood board: icon tile variants, banner, an app mock-up, feature tiles. Its palette is *not* canonical (see below). |
| [`reference/logo-transparent.webp`](reference/logo-transparent.webp) | The primary logo as delivered, raster on a transparent background. The source the vectors are measured from. |
| [`reference/fillet-sketch.png`](reference/fillet-sketch.png) | The maintainer's sketch of the routed fillets on the mark's inside corners (rough example). |
| [`patiocnc-mark.svg`](patiocnc-mark.svg) | The icon mark: the P and the jade triangle, for light backgrounds. |
| [`patiocnc-mark-reversed.svg`](patiocnc-mark-reversed.svg) | The icon mark for dark backgrounds (Warm Light P). |
| [`patiocnc-icon.svg`](patiocnc-icon.svg) | The app icon: the reversed mark on a Deep Machine Green rounded tile, 512 × 512. Master for the PNG/ICO set of phase 5. |
| [`patiocnc-logo.svg`](patiocnc-logo.svg) | Primary logo: mark, wordmark, tagline. |
| [`patiocnc-logo-reversed.svg`](patiocnc-logo-reversed.svg) | Primary logo for dark backgrounds (banner / header lockup). |
| [`patiocnc-logo-compact.svg`](patiocnc-logo-compact.svg) | Mark and wordmark without the tagline, for small sizes. |
| [`patiocnc.css`](patiocnc.css) | The palette and type as CSS custom properties, for the website and HTML output. |
| [`tools/gen_logos.py`](tools/gen_logos.py) | Writes every SVG above from one geometry (the wordmark is outlined Manrope, so the SVGs need no font). |
| [`preview.png`](preview.png) | The supplied logo beside the vectors: logos on light and dark, the icon at 256/64/32/16 px, the mark, the compact logo. |

The SVGs are a grid-aligned redraw of the delivered raster logo: straight 45° chamfers, the triangle aligned to the P's top and
right edges, outlined text.

**Routed fillets.** Every *inside* corner of the mark is rounded with one radius, the radius a router bit leaves in an inside
corner: all five corners of the counter (the pocket in the P) and the corner where the stem meets the bowl. Outside corners and
the triangle stay sharp, as a cutter leaves them. The radius is `TOOL_R = 16` on the mark's 401 × 478 grid (about 3.3 % of its
height); keep it one value, never per corner. Edit `gen_logos.py` and rerun it rather than editing an SVG by hand.

## Palette

From the brand guidelines sheet (decision D4, 10 Dec 2026). The overview sheet's cooler palette (Carbon `#0F2F28`, Petrol
`#1F6B5B`, Jade `#46C19A`, Mist `#DDE8E4`, Canvas `#F7F9F8`) is a mock-up and is not used.

| Name | Hex | Use |
|---|---|---|
| Deep Machine Green | `#163F35` | Logo, headers, dark surfaces, the icon tile |
| Petrol Green | `#1F5A4E` | Primary buttons, selected state, secondary dark surfaces |
| Jade Accent | `#58B79B` | The triangle, tagline, highlights, focus rings, accents on dark |
| Warm Light | `#F4F2EC` | Light background, the reversed P |
| Slate Gray | `#6E7875` | Secondary text, borders, disabled state |

Contrast (WCAG 2.x): Deep on Warm Light 10.4:1, Petrol on Warm Light 7.1:1, Jade on Deep 4.8:1 — all fine for text.
Slate on Warm Light is 4.1:1 (large text and borders only; small secondary text needs a darker slate). Jade on Warm Light is
2.2:1 and on white 2.4:1: **never body text on light backgrounds**; use it for the logo, fills and strokes only.

## Typography

| Role | Typeface | Weights |
|---|---|---|
| Brand / marketing (wordmark, headings) | Manrope | Semibold; the wordmark is ExtraBold |
| UI / product / docs | Inter | Regular, Medium, Semibold |
| Technical accent (G-code, numbers) | IBM Plex Mono | Regular |

All three are under the SIL Open Font License 1.1, so they can be bundled with a GPL-3.0-or-later app (with their licence
text). Bundling them in the app is rebrand phase 7.

## Visual language

Geometric. Clean negative space. Subtle routed-pocket fillets (the mark's inside corners, above). Calm software aesthetic. No vintage workshop styling.

## Use

- Keep clear space around the mark of at least the triangle's width; do not recolour, rotate, outline or add effects.
- Below 24 px use the mark or the icon alone, never the wordmark; at 16 px the counter of the P is thin, so phase 5 checks the
  small PNGs by eye and may hint them.
- The name is written **PatioCNC** (one word, `CNC` capitals). Upstream attribution keeps its own name: *a fork of PutiaCNC by
  tonyrh*.

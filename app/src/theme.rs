//! Dark theme tokens, type scale, density and the WCAG contrast check.
//!
//! The palette is the graphite + acid-green workspace palette
//! (`docs/research/redesign/gate-0/03-design-tokens.md`). The older names
//! (`SURFACE`, `TEXT_DIM`, `PASS`, …) are kept as the stable API every view
//! already uses; they now resolve to the new values. Every text token is
//! checked against every surface it is drawn on by the tests at the bottom.

// A token library: several tokens are consumed only by the shell, viewport
// and workflow packages that build on top of it.
#![allow(dead_code)]

use eframe::egui::{self, Color32, CornerRadius, FontData, FontFamily, FontId, Stroke, TextStyle};

// ---------------------------------------------------------------------------
// Surfaces, darkest to lightest.

/// Shell backdrop behind panels (rail, menu bar, status bar).
pub const BG: Color32 = Color32::from_rgb(0x0C, 0x0E, 0x10);
/// Primary panel surface (menus, dialogs, side panels).
pub const SURFACE: Color32 = Color32::from_rgb(0x15, 0x18, 0x1B);
/// Darker chrome behind panels. Same value as [`BG`].
pub const SURFACE_DEEP: Color32 = BG;
/// Raised controls, fields and cards.
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x19, 0x1D, 0x21);
/// Pointer hover on an enabled control. Never means "selected".
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x24, 0x2A, 0x2F);
/// Pressed / dragged control.
pub const SURFACE_ACTIVE: Color32 = Color32::from_rgb(0x2C, 0x33, 0x38);
/// Viewport background: a touch lighter than [`BG`] so geometry edges and
/// the grid stay readable.
pub const VIEWPORT_BG: Color32 = Color32::from_rgb(0x11, 0x14, 0x17);

// ---------------------------------------------------------------------------
// Lines.

/// Decorative separators only. Never the only boundary of a control.
pub const BORDER: Color32 = Color32::from_rgb(0x34, 0x3D, 0x40);
/// Edge of a text field, slider or other input when nothing else marks it.
/// Reaches 3:1 on [`BG`], [`SURFACE`] and [`SURFACE_RAISED`] (WCAG 1.4.11).
/// (The review suggested #5A666C; that is 2.87:1 on the raised surface.)
pub const INPUT_BORDER: Color32 = Color32::from_rgb(0x60, 0x6C, 0x72);

// ---------------------------------------------------------------------------
// Text.

/// Primary text: labels, values, body copy.
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xED, 0xF0);
/// Secondary text: supporting copy. Readable on every surface.
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xA1, 0xAB, 0xB3);
/// Alias of [`TEXT_DIM`] under its role name.
pub const TEXT_SECONDARY: Color32 = TEXT_DIM;
/// Muted metadata. 4.5:1 on [`BG`], [`SURFACE`] and [`SURFACE_RAISED`] only;
/// on hover or selected fills use [`muted_on`], which falls back to
/// [`TEXT_DIM`].
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x80, 0x8D, 0x96);
/// Labels of disabled controls. Same value as [`TEXT_MUTED`], so a disabled
/// label stays readable; the reason it is disabled goes beside it in
/// [`TEXT_DIM`].
pub const DISABLED: Color32 = TEXT_MUTED;

// ---------------------------------------------------------------------------
// Accent.

/// Acid green: primary action fill, selected marker, focus ring, links.
pub const ACCENT: Color32 = Color32::from_rgb(0xB7, 0xFF, 0x38);
/// Primary action fill under the pointer.
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xC6, 0xFF, 0x66);
/// Persistent selection fill (selected row, pressed toggle). Primary text,
/// secondary text and status text all reach 4.5:1 on it.
pub const ACCENT_MUTED: Color32 = Color32::from_rgb(0x27, 0x38, 0x20);
/// Text and icons drawn on a solid [`ACCENT`] fill. Light text on the accent
/// is about 1:1 and is never allowed.
pub const ON_ACCENT: Color32 = BG;
/// Keyboard focus ring.
pub const FOCUS: Color32 = ACCENT;

// ---------------------------------------------------------------------------
// Status. Always paired with a glyph and a word, never colour alone.

/// Verified pass.
pub const SUCCESS: Color32 = Color32::from_rgb(0x76, 0xD6, 0x9B);
/// Warning or expected failure.
pub const WARNING: Color32 = Color32::from_rgb(0xFF, 0xD0, 0x78);
/// Error.
pub const ERROR: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x78);
/// Information; not a success signal.
pub const INFO: Color32 = Color32::from_rgb(0x8C, 0xC8, 0xFF);

/// Gate pass. Same as [`SUCCESS`].
pub const PASS: Color32 = SUCCESS;
/// Gate warning. Same as [`WARNING`].
pub const WARN: Color32 = WARNING;
/// Fail red for strokes, fills and glyphs.
pub const FAIL: Color32 = ERROR;
/// Fail red for text. The new error red already reaches 4.5:1 on every
/// surface, so it is the same value as [`FAIL`]; the two names stay so the
/// "label vs indicator" distinction survives a later palette change.
pub const FAIL_TEXT: Color32 = ERROR;

// ---------------------------------------------------------------------------
// Axes (viewport semantics, unchanged).

/// Node-editor port colours by data kind (Report uses ACCENT).
pub const PORT_GEOMETRY: Color32 = Color32::from_rgb(0x8F, 0xB8, 0xDE);
pub const PORT_FILE: Color32 = Color32::from_rgb(0x9C, 0xCC, 0x7A);
pub const PORT_JSON: Color32 = Color32::from_rgb(0xD9, 0x86, 0xA8);
/// Fill of a bypassed node: warning hue sunk into the surface.
pub const BYPASS_FILL: Color32 = Color32::from_rgb(0x3A, 0x36, 0x24);
/// Construction grid. Neutral greys: the GPU ground-plane test finds grid
/// pixels by equal channels.
pub const GRID_MINOR: Color32 = Color32::from_gray(0x44);
pub const GRID_MAJOR: Color32 = Color32::from_gray(0x52);
pub const GRID_AXIS: Color32 = Color32::from_gray(0x22);

pub const AXIS_X: Color32 = Color32::from_rgb(0xE0, 0x5A, 0x50);
pub const AXIS_Y: Color32 = Color32::from_rgb(0x6C, 0xC0, 0x5A);
pub const AXIS_Z: Color32 = Color32::from_rgb(0x5A, 0x8C, 0xE6);

// ---------------------------------------------------------------------------
// Density: 4-point grid, logical points.

pub const SPACE_0_5: f32 = 2.0;
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;
pub const SPACE_8: f32 = 32.0;

/// Standard control height (buttons, fields, segmented controls).
pub const CONTROL_HEIGHT: f32 = 26.0;
/// Small radius: buttons, fields, chips.
pub const RADIUS_SM: u8 = 4;
/// Medium radius: menus, popups, segmented control track.
pub const RADIUS_MD: u8 = 6;
/// Large radius: cards and dialogs.
pub const RADIUS_LG: u8 = 10;
/// Width of the focus ring.
pub const FOCUS_WIDTH: f32 = 2.0;

/// Shell geometry shared by the layout packages.
pub const RAIL_WIDTH: f32 = 56.0;
pub const HEADER_HEIGHT: f32 = 48.0;
pub const WORKFLOW_BAR_HEIGHT: f32 = 36.0;
pub const STATUS_BAR_HEIGHT: f32 = 28.0;
pub const SIDE_PANEL_WIDTH: f32 = 340.0;
pub const SIDE_PANEL_MIN: f32 = 280.0;
pub const SIDE_PANEL_MAX: f32 = 480.0;

// ---------------------------------------------------------------------------
// Typography.

/// Font family names registered by [`apply`].
pub const FONT_HEADING: &str = "SpaceGrotesk";
pub const FONT_BODY: &str = "Inter";
pub const FONT_MONO: &str = "IBMPlexMono";

/// The heading family (Space Grotesk, falling back to the body font).
pub fn heading_family() -> FontFamily {
    FontFamily::Name(FONT_HEADING.into())
}

/// Named text styles beyond egui's five.
pub fn title_style() -> TextStyle {
    TextStyle::Name("Title".into())
}
pub fn section_style() -> TextStyle {
    TextStyle::Name("Section".into())
}
pub fn log_style() -> TextStyle {
    TextStyle::Name("Log".into())
}

static SPACE_GROTESK: &[u8] = include_bytes!("../assets/fonts/SpaceGrotesk-wght.ttf");
static INTER: &[u8] = include_bytes!("../assets/fonts/Inter-opsz-wght.ttf");
static PLEX_MONO: &[u8] = include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf");

/// Cheap structural check of a TrueType/OpenType file: a known sfnt version,
/// a table directory inside the buffer, and the tables a renderer needs.
/// epaint panics on a font it cannot parse, so a bad file is skipped (and
/// the family falls back to Hack) rather than taking the app down.
pub fn font_looks_valid(bytes: &[u8]) -> bool {
    let be16 = |o: usize| bytes.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let be32 = |o: usize| bytes.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let Some(version) = be32(0) else { return false };
    if !matches!(version, 0x0001_0000 | 0x4F54_544F /* OTTO */ | 0x7472_7565 /* true */) {
        return false;
    }
    let Some(n) = be16(4) else { return false };
    let mut have = [false; 4];
    for i in 0..n as usize {
        let rec = 12 + i * 16;
        let (Some(tag), Some(off), Some(len)) = (bytes.get(rec..rec + 4), be32(rec + 8), be32(rec + 12)) else {
            return false;
        };
        if (off as usize).checked_add(len as usize).is_none_or(|end| end > bytes.len()) {
            return false;
        }
        for (k, want) in [b"cmap", b"head", b"hhea", b"maxp"].iter().enumerate() {
            if tag == *want {
                have[k] = true;
            }
        }
    }
    have.iter().all(|h| *h)
}

/// Font definitions: Inter for proportional text, IBM Plex Mono for
/// monospace, Space Grotesk for headings. egui's defaults (Hack, Ubuntu,
/// emoji) stay behind them as fallbacks for arrows, symbols and any font
/// that fails [`font_looks_valid`].
pub fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |name: &str, bytes: &'static [u8]| -> bool {
        let ok = font_looks_valid(bytes);
        if ok {
            fonts.font_data.insert(name.to_owned(), std::sync::Arc::new(FontData::from_static(bytes)));
        }
        ok
    };
    let heading = load(FONT_HEADING, SPACE_GROTESK);
    let body = load(FONT_BODY, INTER);
    let mono = load(FONT_MONO, PLEX_MONO);

    let defaults_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut prop = Vec::new();
    if body {
        prop.push(FONT_BODY.to_owned());
    }
    prop.extend(defaults_prop);
    // Hack covers arrows and geometric shapes the proportional fonts lack.
    if !prop.iter().any(|f| f == "Hack") {
        prop.push("Hack".to_owned());
    }
    let mut head = Vec::new();
    if heading {
        head.push(FONT_HEADING.to_owned());
    }
    head.extend(prop.iter().cloned());
    let mut mono_family = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    if mono {
        mono_family.insert(0, FONT_MONO.to_owned());
    }
    fonts.families.insert(FontFamily::Proportional, prop);
    fonts.families.insert(FontFamily::Monospace, mono_family);
    fonts.families.insert(heading_family(), head);
    fonts
}

/// The type scale in logical points.
pub fn text_styles() -> std::collections::BTreeMap<TextStyle, FontId> {
    use FontFamily::{Monospace, Proportional};
    [
        (title_style(), FontId::new(24.0, heading_family())),
        (TextStyle::Heading, FontId::new(20.0, heading_family())),
        (section_style(), FontId::new(16.0, heading_family())),
        (TextStyle::Body, FontId::new(14.0, Proportional)),
        (TextStyle::Button, FontId::new(14.0, Proportional)),
        (TextStyle::Small, FontId::new(12.0, Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, Monospace)),
        (log_style(), FontId::new(12.0, Monospace)),
    ]
    .into()
}

/// Push the Vernon dark theme into egui. Call once at start-up.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|style| {
        style.text_styles = text_styles();
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.panel_fill = SURFACE;
        v.window_fill = SURFACE;
        v.faint_bg_color = SURFACE_RAISED;
        v.extreme_bg_color = BG;
        v.code_bg_color = BG;
        v.hyperlink_color = ACCENT;
        v.warn_fg_color = WARNING;
        v.error_fg_color = ERROR;
        v.selection.bg_fill = ACCENT_MUTED;
        v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.window_corner_radius = CornerRadius::same(RADIUS_LG);
        v.menu_corner_radius = CornerRadius::same(RADIUS_MD);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = SURFACE;
        w.noninteractive.weak_bg_fill = SURFACE;
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        w.inactive.bg_fill = SURFACE_RAISED;
        w.inactive.weak_bg_fill = SURFACE_RAISED;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.inactive.bg_stroke = Stroke::new(1.0_f32, INPUT_BORDER);
        w.hovered.bg_fill = SURFACE_HOVER;
        w.hovered.weak_bg_fill = SURFACE_HOVER;
        w.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.hovered.bg_stroke = Stroke::new(1.0_f32, TEXT_DIM);
        w.active.bg_fill = SURFACE_ACTIVE;
        w.active.weak_bg_fill = SURFACE_ACTIVE;
        w.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.active.bg_stroke = Stroke::new(FOCUS_WIDTH, FOCUS);
        w.open.bg_fill = SURFACE_HOVER;
        w.open.weak_bg_fill = SURFACE_HOVER;
        w.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.open.bg_stroke = Stroke::new(1.0_f32, INPUT_BORDER);
        for wv in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            wv.corner_radius = CornerRadius::same(RADIUS_SM);
        }
        style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_1);
        style.spacing.button_padding = egui::vec2(SPACE_2, SPACE_0_5);
        style.spacing.interact_size.y = CONTROL_HEIGHT;
    });
}

/// [`TEXT_MUTED`] where it reaches 4.5:1 on `bg`, otherwise [`TEXT_DIM`].
pub fn muted_on(bg: Color32) -> Color32 {
    if contrast_ratio(TEXT_MUTED, bg) >= 4.5 {
        TEXT_MUTED
    } else {
        TEXT_DIM
    }
}

/// Relative luminance of an sRGB colour (WCAG 2.1).
pub fn luminance(c: Color32) -> f64 {
    let lin = |v: u8| {
        let c = v as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG contrast ratio, always >= 1.
pub fn contrast_ratio(a: Color32, b: Color32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Lerp between two colours, `t` in 0..1.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Surfaces text can sit on: name, colour.
    const PANELS: [(&str, Color32); 4] =
        [("BG", BG), ("SURFACE", SURFACE), ("SURFACE_RAISED", SURFACE_RAISED), ("VIEWPORT_BG", VIEWPORT_BG)];
    const STATES: [(&str, Color32); 3] =
        [("SURFACE_HOVER", SURFACE_HOVER), ("SURFACE_ACTIVE", SURFACE_ACTIVE), ("ACCENT_MUTED", ACCENT_MUTED)];

    #[test]
    fn spec_palette_values() {
        assert_eq!(BG, Color32::from_rgb(0x0C, 0x0E, 0x10));
        assert_eq!(SURFACE, Color32::from_rgb(0x15, 0x18, 0x1B));
        assert_eq!(SURFACE_RAISED, Color32::from_rgb(0x19, 0x1D, 0x21));
        assert_eq!(SURFACE_HOVER, Color32::from_rgb(0x24, 0x2A, 0x2F));
        assert_eq!(ACCENT, Color32::from_rgb(0xB7, 0xFF, 0x38));
        assert_eq!(TEXT, Color32::from_rgb(0xE8, 0xED, 0xF0));
        assert_eq!(TEXT_DIM, Color32::from_rgb(0xA1, 0xAB, 0xB3));
        assert_eq!(TEXT_MUTED, Color32::from_rgb(0x80, 0x8D, 0x96));
    }

    #[test]
    fn golden_contrast_ratios_on_surface() {
        let check = |c: Color32, want: f64| {
            let r = contrast_ratio(c, SURFACE);
            assert!((r - want).abs() < 0.01, "{c:?}: {r} vs {want}");
        };
        check(TEXT, 15.11);
        check(TEXT_DIM, 7.63);
        check(TEXT_MUTED, 5.23);
        check(ACCENT, 14.74);
        check(SUCCESS, 10.07);
        check(WARNING, 12.34);
        check(ERROR, 6.47);
        check(INFO, 10.03);
        check(INPUT_BORDER, 3.30);
    }

    #[test]
    fn text_tokens_meet_aa() {
        // Text that may appear on any surface, including hover and selection.
        for (name, c) in [
            ("TEXT", TEXT),
            ("TEXT_DIM", TEXT_DIM),
            ("ACCENT", ACCENT),
            ("PASS", PASS),
            ("WARN", WARN),
            ("FAIL_TEXT", FAIL_TEXT),
            ("INFO", INFO),
        ] {
            for (sname, s) in PANELS.iter().chain(STATES.iter()) {
                let r = contrast_ratio(c, *s);
                assert!(r >= 4.5, "{name} on {sname}: {r:.2}");
            }
        }
        // Muted text is only used on the plain panel surfaces.
        for (sname, s) in PANELS {
            let r = contrast_ratio(TEXT_MUTED, s);
            assert!(r >= 4.5, "TEXT_MUTED on {sname}: {r:.2}");
        }
        // On a solid accent fill only the dark on-accent colour is allowed.
        for fill in [ACCENT, ACCENT_HOVER] {
            assert!(contrast_ratio(ON_ACCENT, fill) >= 4.5);
            assert!(contrast_ratio(TEXT, fill) < 1.5, "light text on the accent is unreadable");
        }
        // Danger buttons put on-accent text on the error fill.
        assert!(contrast_ratio(ON_ACCENT, ERROR) >= 4.5);
    }

    #[test]
    fn muted_on_falls_back_where_it_fails() {
        for (_, s) in PANELS {
            assert_eq!(muted_on(s), TEXT_MUTED);
        }
        for (name, s) in STATES {
            let c = muted_on(s);
            assert!(contrast_ratio(c, s) >= 4.5, "muted_on({name})");
        }
        assert_eq!(muted_on(SURFACE_HOVER), TEXT_DIM);
    }

    #[test]
    fn input_border_and_focus_meet_non_text_contrast() {
        for (sname, s) in [("BG", BG), ("SURFACE", SURFACE), ("SURFACE_RAISED", SURFACE_RAISED)] {
            let r = contrast_ratio(INPUT_BORDER, s);
            assert!(r >= 3.0, "INPUT_BORDER on {sname}: {r:.2}");
        }
        for (sname, s) in PANELS.iter().chain(STATES.iter()) {
            assert!(contrast_ratio(FOCUS, *s) >= 3.0, "FOCUS on {sname}");
            assert!(contrast_ratio(FAIL, *s) >= 3.0, "FAIL on {sname}");
        }
        // The decorative border is deliberately quiet.
        assert!(contrast_ratio(BORDER, SURFACE) < 3.0);
    }

    #[test]
    fn spacing_is_on_the_four_point_grid() {
        for v in [SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6, SPACE_8, CONTROL_HEIGHT - 2.0] {
            assert_eq!(v % 4.0, 0.0, "{v}");
        }
        assert_eq!(CONTROL_HEIGHT, 26.0);
        assert_eq!((RADIUS_SM, RADIUS_MD, RADIUS_LG), (4, 6, 10));
        const { assert!(SIDE_PANEL_MIN <= SIDE_PANEL_WIDTH && SIDE_PANEL_WIDTH <= SIDE_PANEL_MAX) };
    }

    #[test]
    fn bundled_fonts_are_valid_and_registered() {
        for b in [SPACE_GROTESK, INTER, PLEX_MONO] {
            assert!(font_looks_valid(b));
        }
        assert!(!font_looks_valid(b"not a font"));
        assert!(!font_looks_valid(&[0, 1, 0, 0, 0, 9]), "table directory past the end");
        let defs = font_definitions();
        assert_eq!(defs.families[&FontFamily::Proportional][0], FONT_BODY);
        assert_eq!(defs.families[&FontFamily::Monospace][0], FONT_MONO);
        assert_eq!(defs.families[&heading_family()][0], FONT_HEADING);
        assert!(defs.families[&FontFamily::Proportional].iter().any(|f| f == "Hack"));
        assert!(defs.families[&FontFamily::Monospace].iter().any(|f| f == "Hack"));
    }

    #[test]
    fn fonts_lay_out_text_in_a_headless_context() {
        // epaint parses every font here and would panic on a bad file.
        let ctx = egui::Context::default();
        apply(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for style in text_styles().keys() {
                    ui.label(egui::RichText::new("Drag 0.42 mm² µ ° → ◆").text_style(style.clone()));
                }
            });
        });
        let galley = ctx.fonts(|f| f.layout_no_wrap("12.5 mm".into(), FontId::monospace(13.0), TEXT));
        assert!(galley.size().x > 0.0);
        // Monospace digits have equal advance.
        let w = |s: &str| ctx.fonts(|f| f.layout_no_wrap(s.into(), FontId::monospace(13.0), TEXT).size().x);
        assert!((w("1111") - w("8888")).abs() < 0.01);
    }

    #[test]
    fn mix_endpoints() {
        assert_eq!(mix(TEXT, SURFACE, 0.0), TEXT);
        assert_eq!(mix(TEXT, SURFACE, 1.0), SURFACE);
    }
}

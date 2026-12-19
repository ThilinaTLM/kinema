//! Lamp color roles (see `docs/architecture/design-system.md`).
//!
//! Surfaces separate by **tone**, not by lines: `canvas` and five
//! `surface_*` steps, plus the sunken `well`. A control is always one tone
//! above its container; hover is one more step, pressed two. Ink comes in four
//! strengths. The brand orange is the one **lamp** (`accent*`): the primary
//! action, progress, focus and the selection marker. Status colors never
//! carry meaning alone.
//!
//! The values are the board's (`docs/proposals/design-language/board.html`)
//! except `ink_3`, lifted from #70737C to #81848D so captions keep 4.5:1 on
//! every surface they sit on. Light mode follows the same roles: there, the
//! control steps (`surface_3..5`) darken from white.

use gpui::{Hsla, Rgba, hsla, rgb, rgba};

use super::{Mode, opacity};

/// The Lamp palette. Every text/fill pair is contrast-checked in the tests.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    // Surfaces (tone steps; no borders)
    /// Window canvas.
    pub canvas: Hsla,
    /// Panels on the canvas: sidebars, headers, list panels.
    pub surface_1: Hsla,
    /// Raised: cards, rows, posters' placeholder.
    pub surface_2: Hsla,
    /// Controls at rest, menus, toasts, placeholders.
    pub surface_3: Hsla,
    /// Hover of a `surface_3` control; controls inside a `surface_3` panel.
    pub surface_4: Hsla,
    /// Pressed; the active segmented thumb; controls inside menus.
    pub surface_5: Hsla,
    /// Sunken inputs and tracks: a translucent shade over the parent tone.
    pub well: Hsla,
    /// Hovered well (less sunken).
    pub well_hover: Hsla,

    // Ink
    /// Primary text and icons.
    pub ink_1: Hsla,
    /// Secondary text: facts, body copy, idle icons.
    pub ink_2: Hsla,
    /// Captions, hints and placeholders.
    pub ink_3: Hsla,
    /// Disabled ink and decorative marks (no contrast guarantee).
    pub ink_4: Hsla,

    // The lamp
    /// Brand orange: the primary action fill, progress, the selection marker.
    pub accent: Hsla,
    /// Hovered `accent` fill.
    pub accent_hi: Hsla,
    /// Pressed `accent` fill.
    pub accent_lo: Hsla,
    /// Ink on `accent`, `accent_hi` and `accent_lo`.
    pub accent_ink: Hsla,
    /// Orange text and links on surfaces; the focus halo.
    pub accent_text: Hsla,
    /// Glow around lit things (primary hover, markers, focus).
    pub accent_glow: Hsla,
    /// Selected fill (brand tint over the parent tone).
    pub accent_wash: Hsla,

    // Status (always beside an icon or label)
    pub ok: Hsla,
    pub warn: Hsla,
    pub err: Hsla,
    pub info: Hsla,
    /// Badge and alert fills of each status: the ink at [`opacity::STATUS_WASH`].
    pub ok_wash: Hsla,
    pub warn_wash: Hsla,
    pub err_wash: Hsla,
    pub info_wash: Hsla,

    // Light (see `theme::lighting`)
    /// Key-light rim: a 1 px inset top highlight on raised surfaces.
    pub rim: Hsla,
    /// Stronger rim for floating surfaces (menus, toasts, thumbs).
    pub rim_strong: Hsla,
    /// Base color of the lift shadows; its alpha scales every lift layer.
    pub shadow: Hsla,
    /// The one line Lamp keeps: separators inside menus and lists.
    pub separator: Hsla,

    // Over artwork and overlays (the same in both modes)
    /// Modal backdrop dimming; not a text-contrast guarantee.
    pub backdrop: Hsla,
    /// Text-bearing scrim over artwork.
    pub scrim: Hsla,
    /// Chip and badge backing over artwork.
    pub art_chip: Hsla,
    /// Inner poster edge at rest.
    pub poster_edge: Hsla,
    /// Inner poster edge while hovered (the edge "brightens").
    pub poster_edge_hover: Hsla,
    /// Rating star and value on surfaces.
    pub rating: Hsla,
    /// Rating over artwork (always on `art_chip`).
    pub rating_on_art: Hsla,
    /// TMDB score star on surfaces (outline glyph; never the IMDb gold).
    pub rating_tmdb: Hsla,
    /// TMDB score star over artwork (always on `art_chip`).
    pub rating_tmdb_on_art: Hsla,
    /// Violet hue of the Browse ambient light (amber is `accent`).
    pub brand_wash: Hsla,
    /// The bright head of a lamp bar (progress bead, comet tip).
    pub lamp_head: Hsla,
    /// Switch knob: a white disc on either track, in both modes.
    pub knob: Hsla,
}

fn c(hex: u32) -> Hsla {
    let color: Rgba = rgb(hex);
    color.into()
}

fn ca(hex_rgba: u32) -> Hsla {
    let color: Rgba = rgba(hex_rgba);
    color.into()
}

/// Same hue with zero alpha: the transparent end of a gradient or fade, so the
/// colour does not drift through grey.
pub fn transparent(color: Hsla) -> Hsla {
    color.opacity(0.0)
}

/// Mix `base` toward `toward` by `amount` (0..=1) in sRGB; `base` alpha is kept.
fn mix(base: Hsla, toward: Hsla, amount: f32) -> Hsla {
    let (b, t): (Rgba, Rgba) = (base.into(), toward.into());
    let lerp = |a: f32, z: f32| a + (z - a) * amount;
    Rgba {
        r: lerp(b.r, t.r),
        g: lerp(b.g, t.g),
        b: lerp(b.b, t.b),
        a: b.a,
    }
    .into()
}

/// WCAG relative luminance.
fn luminance(color: Hsla) -> f32 {
    let c: Rgba = color.into();
    0.2126 * to_linear(c.r) + 0.7152 * to_linear(c.g) + 0.0722 * to_linear(c.b)
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// `color` scaled in linear light to luminance `target`. Scaling linear RGB
/// scales luminance exactly; channels that would clip pull toward white.
fn with_luminance(color: Hsla, target: f32) -> Hsla {
    let c: Rgba = color.into();
    let lin = [to_linear(c.r), to_linear(c.g), to_linear(c.b)];
    let current = luminance(color);
    if current <= f32::EPSILON {
        let v = from_linear(target);
        return Rgba {
            r: v,
            g: v,
            b: v,
            a: c.a,
        }
        .into();
    }
    let k = target / current;
    let mut scaled = lin.map(|v| (v * k).min(1.0));
    let reached = 0.2126 * scaled[0] + 0.7152 * scaled[1] + 0.0722 * scaled[2];
    if reached < target && reached < 1.0 {
        // Clipped: blend toward white (luminance 1) in linear light to make up.
        let t = ((target - reached) / (1.0 - reached)).clamp(0.0, 1.0);
        scaled = scaled.map(|v| v * (1.0 - t) + t);
    }
    Rgba {
        r: from_linear(scaled[0]),
        g: from_linear(scaled[1]),
        b: from_linear(scaled[2]),
        a: c.a,
    }
    .into()
}

fn wash(ink: Hsla) -> Hsla {
    ink.opacity(opacity::STATUS_WASH)
}

impl Palette {
    /// Violet of the Browse ambient light, shared by both modes.
    fn violet() -> Hsla {
        hsla(274. / 360., 0.40, 0.46, 1.)
    }

    pub fn dark() -> Self {
        let (ok, warn, err, info) = (c(0x3ED08A), c(0xF4A62A), c(0xFF5F5F), c(0x8EA6FF));
        Self {
            canvas: c(0x07080A),
            surface_1: c(0x0E0F12),
            surface_2: c(0x14151A),
            surface_3: c(0x1B1C22),
            surface_4: c(0x24262D),
            surface_5: c(0x2E3038),
            well: ca(0x00000061),
            well_hover: ca(0x00000047),
            ink_1: c(0xF3F3F5),
            ink_2: c(0xA9ACB4),
            ink_3: c(0x81848D),
            ink_4: c(0x4A4D55),
            accent: c(0xFF7A45),
            accent_hi: c(0xFF915F),
            accent_lo: c(0xE8642F),
            accent_ink: c(0x1C0D06),
            accent_text: c(0xFF9B72),
            accent_glow: ca(0xFF7A456B),
            accent_wash: ca(0xFF7A451F),
            ok,
            warn,
            err,
            info,
            ok_wash: wash(ok),
            warn_wash: wash(warn),
            err_wash: wash(err),
            info_wash: wash(info),
            rim: ca(0xFFFFFF0E),
            rim_strong: ca(0xFFFFFF1A),
            shadow: c(0x000000),
            separator: ca(0xFFFFFF0F),
            backdrop: ca(0x00000099),
            scrim: ca(0x07080AEB),
            art_chip: ca(0x07080AB8),
            poster_edge: ca(0xFFFFFF0D),
            poster_edge_hover: ca(0xFFFFFF38),
            rating: c(0xF5C451),
            rating_on_art: c(0xF5C451),
            rating_tmdb: c(0x01B4E4),
            rating_tmdb_on_art: c(0x3CC8E6),
            brand_wash: Self::violet(),
            lamp_head: c(0xFFB08F),
            knob: c(0xFFFFFF),
        }
    }

    pub fn light() -> Self {
        let (ok, warn, err, info) = (c(0x116640), c(0x8A4C00), c(0xAE2626), c(0x3651C4));
        Self {
            canvas: c(0xF1F1F4),
            surface_1: c(0xF8F8FA),
            surface_2: c(0xFFFFFF),
            surface_3: c(0xEAEBEF),
            surface_4: c(0xE1E2E7),
            surface_5: c(0xD6D8DE),
            well: ca(0x0B0C0E0F),
            well_hover: ca(0x0B0C0E0A),
            ink_1: c(0x121317),
            ink_2: c(0x464B55),
            ink_3: c(0x5A5F6A),
            ink_4: c(0x9A9EA7),
            accent: c(0xFF7A45),
            accent_hi: c(0xFF915F),
            accent_lo: c(0xE8642F),
            accent_ink: c(0x1C0D06),
            accent_text: c(0x9A3A0C),
            accent_glow: ca(0xFF7A4559),
            accent_wash: ca(0xFF7A4524),
            ok,
            warn,
            err,
            info,
            ok_wash: wash(ok),
            warn_wash: wash(warn),
            err_wash: wash(err),
            info_wash: wash(info),
            rim: ca(0xFFFFFFB3),
            rim_strong: ca(0xFFFFFFE6),
            shadow: ca(0x12131759),
            separator: ca(0x1213171A),
            backdrop: ca(0x07080A66),
            scrim: ca(0x07080AEB),
            art_chip: ca(0x07080AB8),
            poster_edge: ca(0x00000014),
            poster_edge_hover: ca(0x00000038),
            rating: c(0x8A5D00),
            rating_on_art: c(0xF5C451),
            rating_tmdb: c(0x00708F),
            rating_tmdb_on_art: c(0x3CC8E6),
            brand_wash: Self::violet(),
            lamp_head: c(0xFFB08F),
            knob: c(0xFFFFFF),
        }
    }

    /// The palette of the cinema surface (player window): always dark,
    /// whatever the app theme.
    pub fn cinema() -> Self {
        Self::dark()
    }

    /// Hover state of a neutral fill: about one tone step toward `ink_1`
    /// (`surface_3` lands on `surface_4`).
    pub fn hover(&self, base: Hsla) -> Hsla {
        mix(base, self.ink_1, opacity::HOVER_MIX)
    }

    /// Pressed state of a neutral fill: about two tone steps toward `ink_1`
    /// (`surface_3` lands on `surface_5`).
    pub fn pressed(&self, base: Hsla) -> Hsla {
        mix(base, self.ink_1, opacity::PRESSED_MIX)
    }

    /// The floating-header material: `(fill, hover fill, rim)`. Opaque enough
    /// for text over bright art, light enough to read as floating.
    pub fn glass(&self) -> (Hsla, Hsla, Hsla) {
        (
            self.surface_3.opacity(opacity::GLASS),
            self.surface_4.opacity(opacity::GLASS),
            self.rim_strong,
        )
    }

    /// Wash the surfaces with the artwork's color.
    ///
    /// `None` returns this palette unchanged. `mode` must match the palette's
    /// theme. Only hue and saturation move: every surface keeps its relative
    /// luminance, so the tone ladder and every contrast ratio hold exactly. Ink, the lamp and
    /// status colors stay as they are. Pure: no sampling or decoding here.
    pub fn tinted(&self, art: Option<crate::artwork::ArtworkPalette>, mode: Mode) -> Palette {
        let Some(art) = art else { return *self };
        let mut result = *self;
        let primary = c(u32::from_be_bytes([
            0,
            art.primary[0],
            art.primary[1],
            art.primary[2],
        ]));
        let strength = match mode {
            Mode::Dark => opacity::ART_WASH_DARK,
            Mode::Light => opacity::ART_WASH_LIGHT,
        };
        let wash = |base: Hsla| with_luminance(mix(base, primary, strength), luminance(base));
        result.canvas = wash(self.canvas);
        result.surface_1 = wash(self.surface_1);
        result.surface_2 = wash(self.surface_2);
        result.surface_3 = wash(self.surface_3);
        result.surface_4 = wash(self.surface_4);
        result.surface_5 = wash(self.surface_5);
        result
    }

    /// Every opaque surface, darkest (dark mode) or palest role first.
    pub fn surfaces(&self) -> [Hsla; 6] {
        [
            self.canvas,
            self.surface_1,
            self.surface_2,
            self.surface_3,
            self.surface_4,
            self.surface_5,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn luminance(color: Hsla) -> f32 {
        let color: Rgba = color.into();
        let linear = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    pub(crate) fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn hex(color: Hsla) -> u32 {
        let c: Rgba = color.into();
        let byte = |v: f32| (v * 255.0).round() as u32;
        (byte(c.r) << 16) | (byte(c.g) << 8) | byte(c.b)
    }

    fn alpha(color: Hsla) -> u32 {
        (color.a * 255.0).round() as u32
    }

    fn check(name: &str, ink: Hsla, fill: Hsla, min: f32) {
        let ratio = contrast(ink, fill);
        assert!(
            ratio >= min,
            "{name}: {:06X} on {:06X} is {ratio:.2}, needs {min}",
            hex(ink),
            hex(fill)
        );
    }

    /// The guarantees of the design system's contrast table.
    fn assert_contrast(p: &Palette) {
        let all = p.surfaces();
        // Text that may sit on any surface, including hovered and pressed fills.
        for fill in all {
            check("ink_1", p.ink_1, fill, 7.0);
            check("ink_2", p.ink_2, fill, 4.5);
            check("accent_text", p.accent_text, fill, 4.5);
        }
        // Captions and status ink sit on resting surfaces (canvas to surface_3),
        // and status ink also on its own wash there.
        for fill in &all[..4] {
            check("ink_3", p.ink_3, *fill, 4.5);
            for (name, ink, wash) in [
                ("ok", p.ok, p.ok_wash),
                ("warn", p.warn, p.warn_wash),
                ("err", p.err, p.err_wash),
                ("info", p.info, p.info_wash),
                ("accent_text", p.accent_text, p.accent_wash),
            ] {
                check(name, ink, *fill, 4.5);
                check(name, ink, fill.blend(wash), 4.5);
            }
        }
        for fill in [p.accent, p.accent_hi, p.accent_lo] {
            check("accent_ink", p.accent_ink, fill, 4.5);
        }
        // The focus halo is a non-text indicator: 3:1 against every surface.
        for fill in all {
            check("halo", p.accent_text, fill, 3.0);
        }
    }

    #[test]
    fn dark_hex_values_match_the_board() {
        let p = Palette::dark();
        for (name, got, want) in [
            ("canvas", p.canvas, 0x07080A),
            ("surface_1", p.surface_1, 0x0E0F12),
            ("surface_2", p.surface_2, 0x14151A),
            ("surface_3", p.surface_3, 0x1B1C22),
            ("surface_4", p.surface_4, 0x24262D),
            ("surface_5", p.surface_5, 0x2E3038),
            ("ink_1", p.ink_1, 0xF3F3F5),
            ("ink_2", p.ink_2, 0xA9ACB4),
            ("ink_3", p.ink_3, 0x81848D),
            ("ink_4", p.ink_4, 0x4A4D55),
            ("accent", p.accent, 0xFF7A45),
            ("accent_hi", p.accent_hi, 0xFF915F),
            ("accent_lo", p.accent_lo, 0xE8642F),
            ("accent_ink", p.accent_ink, 0x1C0D06),
            ("accent_text", p.accent_text, 0xFF9B72),
            ("ok", p.ok, 0x3ED08A),
            ("warn", p.warn, 0xF4A62A),
            ("err", p.err, 0xFF5F5F),
            ("info", p.info, 0x8EA6FF),
            ("rating", p.rating, 0xF5C451),
            ("rating_tmdb", p.rating_tmdb, 0x01B4E4),
            ("rating_tmdb_on_art", p.rating_tmdb_on_art, 0x3CC8E6),
            ("lamp_head", p.lamp_head, 0xFFB08F),
            ("knob", p.knob, 0xFFFFFF),
        ] {
            assert_eq!(hex(got), want, "{name}");
        }
        for (name, got, rgb, a) in [
            ("well", p.well, 0x000000, 0x61),
            ("well_hover", p.well_hover, 0x000000, 0x47),
            ("accent_glow", p.accent_glow, 0xFF7A45, 0x6B),
            ("accent_wash", p.accent_wash, 0xFF7A45, 0x1F),
            ("rim", p.rim, 0xFFFFFF, 0x0E),
            ("rim_strong", p.rim_strong, 0xFFFFFF, 0x1A),
            ("separator", p.separator, 0xFFFFFF, 0x0F),
            ("scrim", p.scrim, 0x07080A, 0xEB),
            ("art_chip", p.art_chip, 0x07080A, 0xB8),
            ("poster_edge", p.poster_edge, 0xFFFFFF, 0x0D),
            ("poster_edge_hover", p.poster_edge_hover, 0xFFFFFF, 0x38),
        ] {
            assert_eq!((hex(got), alpha(got)), (rgb, a), "{name}");
        }
        assert_eq!(alpha(p.ok_wash), alpha(p.ok.opacity(opacity::STATUS_WASH)));
    }

    #[test]
    fn light_hex_values_are_pinned() {
        let p = Palette::light();
        for (name, got, want) in [
            ("canvas", p.canvas, 0xF1F1F4),
            ("surface_1", p.surface_1, 0xF8F8FA),
            ("surface_2", p.surface_2, 0xFFFFFF),
            ("surface_3", p.surface_3, 0xEAEBEF),
            ("surface_4", p.surface_4, 0xE1E2E7),
            ("surface_5", p.surface_5, 0xD6D8DE),
            ("ink_1", p.ink_1, 0x121317),
            ("ink_2", p.ink_2, 0x464B55),
            ("ink_3", p.ink_3, 0x5A5F6A),
            ("ink_4", p.ink_4, 0x9A9EA7),
            ("accent", p.accent, 0xFF7A45),
            ("accent_ink", p.accent_ink, 0x1C0D06),
            ("accent_text", p.accent_text, 0x9A3A0C),
            ("ok", p.ok, 0x116640),
            ("warn", p.warn, 0x8A4C00),
            ("err", p.err, 0xAE2626),
            ("info", p.info, 0x3651C4),
            ("rating", p.rating, 0x8A5D00),
            ("rating_tmdb", p.rating_tmdb, 0x00708F),
            ("lamp_head", p.lamp_head, 0xFFB08F),
            ("knob", p.knob, 0xFFFFFF),
        ] {
            assert_eq!(hex(got), want, "{name}");
        }
    }

    #[test]
    fn both_palettes_meet_the_contrast_guarantees() {
        assert_contrast(&Palette::dark());
        assert_contrast(&Palette::light());
    }

    #[test]
    fn the_brand_lamp_is_the_same_orange_in_both_modes() {
        assert_eq!(hex(Palette::dark().accent), 0xFF7A45);
        assert_eq!(Palette::dark().accent, Palette::light().accent);
    }

    #[test]
    fn cinema_is_the_dark_palette() {
        assert_eq!(
            format!("{:?}", Palette::cinema()),
            format!("{:?}", Palette::dark())
        );
    }

    #[test]
    fn surfaces_step_in_one_direction_per_role() {
        let d = Palette::dark();
        let lum = d.surfaces().map(luminance);
        assert!(lum.windows(2).all(|w| w[0] < w[1]), "dark surfaces rise");
        let l = Palette::light();
        // Light: panels rise to white, then controls darken from there.
        assert!(luminance(l.canvas) < luminance(l.surface_1));
        assert!(luminance(l.surface_1) < luminance(l.surface_2));
        assert!(luminance(l.surface_3) > luminance(l.surface_4));
        assert!(luminance(l.surface_4) > luminance(l.surface_5));
    }

    #[test]
    fn hover_and_pressed_land_on_the_next_tone_steps() {
        for p in [Palette::dark(), Palette::light()] {
            let near = |a: Hsla, b: Hsla| (a.l - b.l).abs() <= 0.01;
            assert!(near(p.hover(p.surface_3), p.surface_4), "hover");
            assert!(near(p.pressed(p.surface_3), p.surface_5), "pressed");
            let translucent = p.accent_wash;
            assert_eq!(p.hover(translucent).a, translucent.a);
            assert_eq!(p.pressed(translucent).a, translucent.a);
        }
    }

    #[test]
    fn accent_states_move_the_right_way() {
        for p in [Palette::dark(), Palette::light()] {
            assert!(p.accent_hi.l > p.accent.l);
            assert!(p.accent_lo.l < p.accent.l);
        }
    }

    #[test]
    fn glass_uses_control_tones_and_the_strong_rim() {
        for p in [Palette::dark(), Palette::light()] {
            let (fill, hover, rim) = p.glass();
            assert_eq!(fill, p.surface_3.opacity(opacity::GLASS));
            assert_eq!(hover, p.surface_4.opacity(opacity::GLASS));
            assert_eq!(rim, p.rim_strong);
        }
    }

    #[test]
    fn artwork_tint_keeps_tones_brand_and_contrast() {
        for (mode, base) in [
            (Mode::Dark, Palette::dark()),
            (Mode::Light, Palette::light()),
        ] {
            assert_eq!(base.tinted(None, mode).canvas, base.canvas);
            for r in [0, 64, 128, 192, 255] {
                for g in [0, 64, 128, 192, 255] {
                    for b in [0, 64, 128, 192, 255] {
                        let art = crate::artwork::ArtworkPalette {
                            primary: [r, g, b],
                            secondary: [b, r, g],
                        };
                        let tinted = base.tinted(Some(art), mode);
                        assert_contrast(&tinted);
                        for (washed, original) in tinted.surfaces().into_iter().zip(base.surfaces())
                        {
                            assert!((luminance(washed) - luminance(original)).abs() < 2e-3);
                            assert_eq!(washed.a, 1.0);
                        }
                        assert_eq!(tinted.accent, base.accent);
                        assert_eq!(tinted.accent_text, base.accent_text);
                        assert_eq!(tinted.accent_wash, base.accent_wash);
                        assert_eq!(tinted.ink_2, base.ink_2);
                    }
                }
            }
        }
    }

    #[test]
    fn dark_is_default_and_art_tokens_are_shared() {
        assert_eq!(Mode::default(), Mode::Dark);
        assert_ne!(Palette::dark().canvas, Palette::light().canvas);
        let (d, l) = (Palette::dark(), Palette::light());
        assert_eq!(d.scrim, l.scrim);
        assert_eq!(d.art_chip, l.art_chip);
        assert_eq!(d.rating_on_art, l.rating_on_art);
        assert_eq!(d.rating_tmdb_on_art, l.rating_tmdb_on_art);
        assert_eq!(d.brand_wash, l.brand_wash);
    }
}

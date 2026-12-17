//! `tokens` scene: the Lamp foundation for the active mode, laid out like the
//! direction board: surfaces and ink, the lamp, status, light (rim, lifts,
//! halo, glow), the type ramp with a weight check per bundled face, the icon
//! set in every weight and style, shape and spacing.
use gpui::{prelude::*, *};

use crate::ui::{
    primitives::{Icon, IconName, IconSize, IconStyle, IconWeight},
    theme::{
        Metrics, Mode, Palette, lighting, opacity, radius, space as s,
        typography::{
            DISPLAY_FAMILY, MONO_FAMILY, TextRole, TypeExt, UI_FAMILY, WIDE_FAMILY, caps,
        },
    },
};

fn row() -> Div {
    div().flex().items_center().gap(s::S8)
}
fn col() -> Div {
    div().flex().flex_col().gap(s::S8)
}

fn hex(color: Hsla) -> String {
    let c: Rgba = color.into();
    let byte = |v: f32| (v * 255.0).round() as u8;
    let rgb = format!("#{:02X}{:02X}{:02X}", byte(c.r), byte(c.g), byte(c.b));
    if c.a < 0.999 {
        format!("{rgb} · {} %", (c.a * 100.0).round())
    } else {
        rgb
    }
}

fn overline(text: &str, p: &Palette) -> Div {
    div()
        .text(TextRole::Overline)
        .text_color(p.ink_3)
        .child(caps(text))
}

fn mono(text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .text(TextRole::Mono)
        .text_size(TextRole::Caption.size())
        .text_color(p.ink_3)
        .child(text.into())
}

/// A board section: display title, lede, then content.
fn section(title: &'static str, lede: &'static str, p: &Palette) -> Div {
    col().gap(s::S16).pt(s::S32).child(
        col()
            .gap(s::S4)
            .child(
                div()
                    .text(TextRole::Display)
                    .text_size(px(26.))
                    .line_height(px(30.))
                    .text_color(p.ink_1)
                    .child(title),
            )
            .child(
                div()
                    .text(TextRole::Body)
                    .text_color(p.ink_2)
                    .max_w(px(760.))
                    .child(lede),
            ),
    )
}

/// A panel: `surface_1` on the canvas, panel radius, key-light rim.
fn panel(title: &str, p: &Palette) -> Div {
    col()
        .gap(s::S12)
        .p(s::S20)
        .rounded(radius::PANEL)
        .bg(p.surface_1)
        .shadow(lighting::rim(p))
        .child(overline(title, p))
}

fn swatch(name: &'static str, note: &'static str, color: Hsla, ink: Hsla, p: &Palette) -> Div {
    div()
        .flex_1()
        .min_w(px(150.))
        .h(px(72.))
        .p(s::S8)
        .rounded(radius::POSTER)
        // Translucent roles are shown over the panel they belong on.
        .bg(p.surface_1.blend(color))
        .shadow(lighting::rim(p))
        .flex()
        .flex_col()
        .justify_end()
        .child(
            div()
                .text(TextRole::Label)
                .weight(crate::ui::theme::typography::Weight::Semibold)
                .text_color(ink)
                .child(name),
        )
        .child(
            div()
                .text(TextRole::Mono)
                .text_size(TextRole::Caption.size())
                .text_color(ink.opacity(0.75))
                .child(format!("{} {note}", hex(color))),
        )
}

fn ink_swatch(name: &'static str, ink: Hsla, p: &Palette) -> Div {
    div()
        .flex_1()
        .min_w(px(150.))
        .h(px(72.))
        .p(s::S8)
        .rounded(radius::POSTER)
        .bg(p.surface_2)
        .shadow(lighting::rim(p))
        .flex()
        .flex_col()
        .justify_end()
        .text_color(ink)
        .child(
            div()
                .text(TextRole::Label)
                .weight(crate::ui::theme::typography::Weight::Semibold)
                .child(name),
        )
        .child(
            div()
                .text(TextRole::Mono)
                .text_size(TextRole::Caption.size())
                .child(hex(ink)),
        )
}

fn grid(children: impl IntoIterator<Item = Div>) -> Div {
    div().flex().flex_wrap().gap(s::S8).children(children)
}

fn color_section(p: &Palette, mode: Mode) -> Div {
    let surfaces = grid([
        swatch("canvas", "", p.canvas, p.ink_1, p),
        swatch("surface_1", "panels", p.surface_1, p.ink_1, p),
        swatch("surface_2", "raised", p.surface_2, p.ink_1, p),
        swatch("surface_3", "controls", p.surface_3, p.ink_1, p),
        swatch("surface_4", "hover", p.surface_4, p.ink_1, p),
        swatch("surface_5", "pressed", p.surface_5, p.ink_1, p),
    ]);
    let ink = grid([
        ink_swatch("ink_1", p.ink_1, p),
        ink_swatch("ink_2", p.ink_2, p),
        ink_swatch("ink_3", p.ink_3, p),
        ink_swatch("ink_4 · disabled", p.ink_4, p),
        swatch("well", "sunken", p.well, p.ink_2, p),
        swatch("well_hover", "", p.well_hover, p.ink_2, p),
    ]);
    let lamp = grid([
        swatch("accent", "brand", p.accent, p.accent_ink, p),
        swatch("accent_hi", "hover", p.accent_hi, p.accent_ink, p),
        swatch("accent_lo", "pressed", p.accent_lo, p.accent_ink, p),
        swatch("accent_wash", "selected", p.accent_wash, p.accent_text, p),
        swatch("accent_glow", "", p.accent_glow, p.ink_1, p),
        ink_swatch("accent_text", p.accent_text, p),
    ]);
    let status = grid([
        swatch("ok", "", p.ok_wash, p.ok, p),
        swatch("warn", "", p.warn_wash, p.warn, p),
        swatch("err", "", p.err_wash, p.err, p),
        swatch("info", "", p.info_wash, p.info, p),
        swatch("rating", "", p.surface_2, p.rating, p),
        swatch("brand_wash", "ambient", p.brand_wash, p.ink_1, p),
    ]);
    let art = div()
        .h(px(120.))
        .rounded(radius::POSTER)
        .overflow_hidden()
        .relative()
        .bg(linear_gradient(
            135.,
            linear_color_stop(rgb(0x5A3A7A), 0.),
            linear_color_stop(rgb(0xD9864A), 1.),
        ))
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(p.scrim.opacity(0.), 0.2),
            linear_color_stop(p.scrim, 1.),
        )))
        .child(
            row()
                .absolute()
                .bottom(s::S12)
                .left(s::S12)
                .child(
                    div()
                        .px(s::S6)
                        .h(px(20.))
                        .flex()
                        .items_center()
                        .gap(s::S4)
                        .rounded(radius::CHIP)
                        .bg(p.art_chip)
                        .text(TextRole::Label)
                        .text_color(p.rating_on_art)
                        .child(
                            Icon::new(IconName::Star)
                                .style(IconStyle::Fill)
                                .size(IconSize::Xs)
                                .color(p.rating_on_art),
                        )
                        .child("8.4"),
                )
                .child(
                    div()
                        .text(TextRole::Overline)
                        .text_color(Hsla::white())
                        .child("SCRIM · ART_CHIP · RATING_ON_ART"),
                ),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius::POSTER)
                .border_1()
                .border_color(p.poster_edge),
        );
    section(
        "Color & light",
        "A near-black canvas with five cool tone steps, four inks and one brand lamp. \
         Status colors always sit beside an icon or label.",
        p,
    )
    .child(
        panel(
            match mode {
                Mode::Dark => "Surfaces · dark",
                Mode::Light => "Surfaces · light",
            },
            p,
        )
        .child(surfaces)
        .child(ink),
    )
    .child(panel("The lamp and status", p).child(lamp).child(status))
    .child(panel("Over artwork (both modes)", p).child(art))
}

fn light_tile(label: &'static str, p: &Palette) -> Div {
    div()
        .flex_1()
        .h(px(96.))
        .rounded(radius::PANEL)
        .flex()
        .items_center()
        .justify_center()
        .text(TextRole::Body)
        .weight(crate::ui::theme::typography::Weight::Medium)
        .text_color(p.ink_2)
        .child(label)
}

fn light_section(p: &Palette) -> Div {
    let tiles = row()
        .gap(s::S20)
        .p(s::S20)
        .rounded(radius::PANEL)
        .bg(p.canvas)
        .child(light_tile("sunken · well", p).bg(p.canvas.blend(p.well)))
        .child(
            light_tile("raised · rim + lift_1", p)
                .bg(p.surface_2)
                .shadow(lighting::stack([lighting::rim(p), lighting::lift_1(p)])),
        )
        .child(
            light_tile("hover · lift_2", p)
                .bg(p.surface_2)
                .shadow(lighting::stack([lighting::rim(p), lighting::lift_2(p)])),
        )
        .child(
            light_tile("floating · rim_strong + lift_3", p)
                .bg(p.surface_3)
                .shadow(lighting::stack([
                    lighting::rim_strong(p),
                    lighting::lift_3(p),
                ])),
        )
        .child(
            light_tile("focused · halo", p)
                .bg(p.surface_2)
                .shadow(lighting::stack([lighting::rim(p), lighting::halo(p)])),
        );
    // The rim at 8×: a 1 px inset highlight must hug the top edge only.
    let rim_zoom = row()
        .gap(s::S20)
        .child(
            div()
                .w(px(240.))
                .h(px(48.))
                .rounded(radius::CONTROL)
                .bg(p.surface_3)
                .shadow(lighting::rim(p)),
        )
        .child(
            div()
                .w(px(240.))
                .h(px(48.))
                .rounded(radius::CONTROL)
                .bg(p.surface_3)
                .shadow(lighting::rim_strong(p)),
        )
        .child(
            div()
                .h(px(32.))
                .px(s::S16)
                .flex()
                .items_center()
                .rounded(radius::CONTROL)
                .bg(p.accent_hi)
                .text(TextRole::Label)
                .weight(crate::ui::theme::typography::Weight::Semibold)
                .text_color(p.accent_ink)
                .shadow(lighting::stack([
                    lighting::rim_accent(),
                    lighting::glow(p.accent_glow),
                ]))
                .child("Play · glow"),
        )
        .child(mono(
            "rim · rim_strong (inset 0 1 0) · rim_accent + glow(accent_glow)",
            p,
        ));
    section(
        "Light, not lines",
        "Depth comes from tone and light: a key-light rim on raised surfaces, paired soft \
         lifts, and a halo for focus. Nothing is outlined.",
        p,
    )
    .child(panel("Elevation is light", p).child(tiles).child(rim_zoom))
}

fn type_section(p: &Palette) -> Div {
    let samples: [(TextRole, &str); 11] = [
        (TextRole::Hero, "North Harbor"),
        (TextRole::Display, "The Quiet Orbit"),
        (TextRole::Headline, "Season 2 · 10 episodes"),
        (TextRole::Title, "Episode 3 · Low Tide"),
        (
            TextRole::BodyLg,
            "A visitor uncovers a secret by the distant shore.",
        ),
        (
            TextRole::Body,
            "A visitor uncovers a secret by the distant shore, and the harbor town that \
             kept it for generations isn't ready to let it go.",
        ),
        (TextRole::BodySm, "Resolved with Real-Debrid · 3 sources"),
        (TextRole::Label, "Choose stream"),
        (TextRole::Caption, "2024 · 1 h 58 min · 2160p · 14.2 GB"),
        (TextRole::Overline, "Continue watching"),
        (TextRole::Mono, "North.Harbor.2024.2160p.mkv"),
    ];
    let mut ramp = col().gap(s::S12);
    for (role, text) in samples {
        let spec = role.spec();
        let text: SharedString = if role.is_caps() {
            caps(text)
        } else {
            text.into()
        };
        ramp = ramp.child(
            div()
                .flex()
                .items_baseline()
                .gap(s::S16)
                .child(
                    mono(
                        format!(
                            "{} · {} {}/{}",
                            role.name(),
                            spec.weight.0,
                            f32::from(spec.size),
                            f32::from(spec.line_height)
                        ),
                        p,
                    )
                    .w(px(190.))
                    .flex_none(),
                )
                .child(div().text(role).text_color(p.ink_1).child(text)),
        );
    }
    // One line per bundled face: a wrong family or weight shows as a mismatch.
    let faces: [(&str, &'static str, f32); 9] = [
        ("Mona Sans 400", UI_FAMILY, 400.),
        ("Mona Sans 500", UI_FAMILY, 500.),
        ("Mona Sans 600", UI_FAMILY, 600.),
        ("Mona Sans 700", UI_FAMILY, 700.),
        ("Archivo Condensed 800", DISPLAY_FAMILY, 800.),
        ("Archivo Condensed 850", DISPLAY_FAMILY, 850.),
        ("Archivo Expanded 650", WIDE_FAMILY, 650.),
        ("JetBrains Mono 400", MONO_FAMILY, 400.),
        ("JetBrains Mono 500", MONO_FAMILY, 500.),
    ];
    let mut weights = col().gap(s::S6);
    for (name, family, weight) in faces {
        weights = weights.child(
            row()
                .gap(s::S16)
                .child(mono(name, p).w(px(190.)).flex_none())
                .child(
                    div()
                        .font_family(family)
                        .font_weight(FontWeight(weight))
                        .text_size(px(20.))
                        .line_height(px(26.))
                        .text_color(p.ink_1)
                        .child("Harbor 0123 Ægir — ±1.5×"),
                ),
        );
    }
    let numbers = row()
        .gap(s::S24)
        .text(TextRole::Title)
        .text_color(p.ink_1)
        .tabular()
        .child("01:18:42")
        .child("14.2 GB")
        .child("1,284 seeds")
        .child("98 %")
        .child(mono("tabular (tnum)", p));
    let tv = Metrics::tv();
    let stepped = row()
        .gap(s::S24)
        .child(
            div()
                .text_at(TextRole::Body, &tv)
                .text_color(p.ink_1)
                .child("Body at TV type_step"),
        )
        .child(
            div()
                .text_at(TextRole::Caption, &tv)
                .text_color(p.ink_3)
                .child("Caption at TV type_step"),
        );
    section(
        "Type",
        "Mona Sans for reading, Archivo Condensed capitals for titles over artwork, Archivo \
         Expanded for overlines (GPUI has no letter-spacing), JetBrains Mono for files.",
        p,
    )
    .child(panel("Ramp", p).child(ramp))
    .child(
        panel("Faces · weight check", p)
            .child(weights)
            .child(numbers)
            .child(stepped),
    )
}

fn icon_section(p: &Palette) -> Div {
    let mut all = div().flex().flex_wrap().gap(s::S4);
    for name in IconName::ALL {
        all = all.child(
            div()
                .size(px(44.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius::CONTROL)
                .bg(p.surface_2)
                .child(Icon::new(*name).color(p.ink_1)),
        );
    }
    let sample = [
        IconName::Play,
        IconName::Search,
        IconName::Bookmark,
        IconName::Star,
        IconName::Settings,
        IconName::Bell,
        IconName::Download,
        IconName::Subtitles,
    ];
    let line = |label: String, make: &dyn Fn(IconName) -> Icon| {
        row()
            .gap(s::S16)
            .child(mono(label, p).w(px(190.)).flex_none())
            .children(sample.map(|name| make(name).color(p.ink_1)))
    };
    let mut styles = col().gap(s::S12);
    for size in [IconSize::Sm, IconSize::Md, IconSize::Lg] {
        for weight in IconWeight::ALL {
            styles = styles.child(line(
                format!("{weight:?} · {}", f32::from(size.px())),
                &|name| {
                    Icon::new(name)
                        .size(size)
                        .weight(weight)
                        .style(IconStyle::Outline)
                },
            ));
        }
    }
    styles = styles
        .child(line("Fill · 20 (on states)".into(), &|name| {
            Icon::new(name).size(IconSize::Md).style(IconStyle::Fill)
        }))
        .child(line("auto · pointer 16".into(), &|name| {
            Icon::new(name).size(IconSize::Sm)
        }))
        .child(line("auto · 12 (bold below 14)".into(), &|name| {
            Icon::new(name).size(IconSize::Xs)
        }));
    let empty = row().gap(s::S48).children(
        [
            (IconName::Library, "Library is empty"),
            (IconName::Search, "No matches"),
            (IconName::CloudDownload, "No transfers"),
        ]
        .map(|(name, label)| {
            col()
                .items_center()
                .gap(s::S8)
                .child(
                    Icon::new(name)
                        .size(px(48.))
                        .style(IconStyle::Duotone)
                        .color(p.ink_2),
                )
                .child(
                    div()
                        .text(TextRole::Caption)
                        .text_color(p.ink_3)
                        .child(label),
                )
        }),
    );
    section(
        "Icons",
        "Phosphor-based (MIT) on one grid. The weight follows size and density \
         (pointer 16 Regular, touch 20 Regular, TV 24 Bold); Fill marks “on”; duotone \
         is two stacked masks, for empty states only.",
        p,
    )
    .child(panel("Every glyph · Regular 16", p).child(all))
    .child(panel("Weights and styles", p).child(styles))
    .child(
        panel(
            &format!(
                "Duotone · empty states (back layer at {} %)",
                (opacity::DUOTONE * 100.).round()
            ),
            p,
        )
        .child(empty),
    )
}

fn shape_section(p: &Palette) -> Div {
    let mut samples = row().gap(s::S24).items_end();
    for (name, value, size) in [
        ("CHIP", radius::CHIP, px(40.)),
        ("CONTROL", radius::CONTROL, px(56.)),
        ("POSTER", radius::POSTER, px(72.)),
        ("POPOVER", radius::POPOVER, px(80.)),
        ("PANEL", radius::PANEL, px(88.)),
        ("SHEET", radius::SHEET, px(104.)),
        ("PILL", radius::PILL, px(56.)),
    ] {
        samples = samples.child(
            col()
                .gap(s::S8)
                .child(
                    div()
                        .size(size)
                        .rounded(value)
                        .bg(p.surface_3)
                        .shadow(lighting::rim(p)),
                )
                .child(mono(
                    if name == "PILL" {
                        "PILL".to_string()
                    } else {
                        format!("{name} {}", f32::from(value))
                    },
                    p,
                )),
        );
    }
    let mut bars = col().gap(s::S6);
    for (name, value) in [
        ("S4", s::S4),
        ("S8", s::S8),
        ("S12", s::S12),
        ("S16", s::S16),
        ("S20", s::S20),
        ("S24", s::S24),
        ("S32", s::S32),
        ("S48", s::S48),
    ] {
        bars = bars.child(
            row()
                .gap(s::S12)
                .child(mono(format!("{name} · {}", f32::from(value)), p).w(px(96.)))
                .child(div().w(value).h(s::S8).rounded(radius::PILL).bg(p.accent)),
        );
    }
    section(
        "Shape and space",
        "Controls 8, posters 10, panels 14, sheets 20; a nested corner is its container's \
         radius minus the padding. Spacing keeps a 4 px rhythm.",
        p,
    )
    .child(panel("Radius", p).child(samples))
    .child(panel("Spacing", p).child(bars))
}

pub(super) fn render(p: Palette, mode: Mode) -> Div {
    let p = &p;
    col()
        .px(s::S32)
        .pt(s::S24)
        .pb(s::S48)
        .gap(s::S8)
        .bg(p.canvas)
        .text_color(p.ink_1)
        .child(overline(
            match mode {
                Mode::Dark => "Kinema · design tokens · dark",
                Mode::Light => "Kinema · design tokens · light",
            },
            p,
        ))
        .child(div().text(TextRole::Hero).child(caps("Lamp")))
        .child(
            div()
                .text(TextRole::BodyLg)
                .text_color(p.ink_2)
                .max_w(px(720.))
                .child(
                    "Cinematic surfaces lit like a screening room, with the compact precision \
                     of a native desktop tool. Depth comes from light and tone; brand orange \
                     is the only lamp in the room.",
                ),
        )
        .child(color_section(p, mode))
        .child(light_section(p))
        .child(type_section(p))
        .child(icon_section(p))
        .child(shape_section(p))
}

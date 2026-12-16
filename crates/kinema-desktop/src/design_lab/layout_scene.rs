//! `layout` scene: the layout primitives (`Stack`, `Cluster`, `Split`,
//! `ResponsiveGrid`) with labelled sample boxes, and the grid rule at
//! several container widths.
use gpui::{prelude::*, *};

use crate::ui::primitives::{
    Align, Badge, Cluster, GridSpec, Justify, ResponsiveGrid, SidePlacement, Split, Stack,
};
use crate::ui::theme::{
    Palette, radius, size, space as s,
    typography::{TextSize, TypeExt, Weight},
};

fn section(title: &'static str, p: Palette) -> Stack {
    Stack::vertical(s::S12).child(
        div()
            .pb(s::S4)
            .border_b(size::HAIRLINE)
            .border_color(p.border)
            .text(TextSize::Lg)
            .weight(Weight::Semibold)
            .child(title),
    )
}
fn caption(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .text(TextSize::Sm)
        .mono()
        .text_color(p.muted_foreground)
        .child(text.into())
}
/// A sample item: a labelled box on the secondary fill.
fn item(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .px(s::S12)
        .py(s::S8)
        .rounded(radius::MD)
        .bg(p.secondary)
        .border(size::HAIRLINE)
        .border_color(p.input)
        .child(text.into())
}
/// The area a sample lays out in, outlined so its edges show.
fn frame(p: Palette) -> Div {
    div()
        .p(s::S8)
        .rounded(radius::LG)
        .border(size::HAIRLINE)
        .border_color(p.border)
        .bg(p.surface)
}

fn stacks(p: Palette) -> Stack {
    let tall = |label: &'static str| item(label, p).py(s::S20);
    section("Stack", p)
        .child(caption("Stack::vertical(S8)", p))
        .child(
            frame(p).w(px(320.)).child(
                Stack::vertical(s::S8)
                    .child(item("One", p))
                    .child(item("Two", p))
                    .child(item("Three", p)),
            ),
        )
        .child(caption(
            "Stack::horizontal(S8) · Align::Start / Center / End / Stretch",
            p,
        ))
        .child(Cluster::new(s::S16).children(
            [Align::Start, Align::Center, Align::End, Align::Stretch].map(|align| {
                frame(p).child(
                    Stack::horizontal(s::S8)
                        .align(align)
                        .child(tall("Tall"))
                        .child(item(format!("{align:?}"), p)),
                )
            }),
        ))
        .child(caption("Stack::horizontal(S8) · Justify::Between", p))
        .child(
            frame(p).w(px(480.)).child(
                Stack::horizontal(s::S8)
                    .justify(Justify::Between)
                    .child(item("Start", p))
                    .child(item("End", p)),
            ),
        )
}

fn clusters(p: Palette) -> Stack {
    let tags = [
        "Action",
        "Adventure",
        "Animation",
        "Comedy",
        "Crime",
        "Documentary",
        "Drama",
        "Family",
        "Fantasy",
        "History",
        "Horror",
        "Music",
        "Mystery",
    ];
    section("Cluster", p)
        .child(caption("Cluster::new(S6) in 360 px: wraps, same gap", p))
        .child(
            frame(p)
                .w(px(360.))
                .child(Cluster::new(s::S6).children(tags.map(Badge::new))),
        )
        .child(caption("Cluster::new(S16).row_gap(S4).align(Baseline)", p))
        .child(
            frame(p).w(px(360.)).child(
                Cluster::new(s::S16)
                    .row_gap(s::S4)
                    .align(Align::Baseline)
                    .child(div().text(TextSize::Lg).child("Heading"))
                    .children(
                        ["12 of 40", "Closest matches first", "Remembered"].map(|t| {
                            div()
                                .text(TextSize::Sm)
                                .text_color(p.subtle_foreground)
                                .child(t)
                        }),
                    ),
            ),
        )
}

fn splits(p: Palette) -> Stack {
    let pane = |label: &'static str| item(label, p).h(px(96.));
    section("Split", p)
        .child(caption("Split::new(240).gap(S16): side beside main", p))
        .child(
            frame(p).w(px(720.)).child(
                Split::new(px(240.))
                    .gap(s::S16)
                    .side(pane("Side · 240"))
                    .child(pane("Main · flex")),
            ),
        )
        .child(caption("placement(Start)", p))
        .child(
            frame(p).w(px(720.)).child(
                Split::new(px(240.))
                    .gap(s::S16)
                    .placement(SidePlacement::Start)
                    .side(pane("Side · 240"))
                    .child(pane("Main · flex")),
            ),
        )
        .child(caption("collapsed(true): side stacks below", p))
        .child(
            frame(p).w(px(360.)).child(
                Split::new(px(240.))
                    .gap(s::S16)
                    .collapsed(true)
                    .side(pane("Side · full width"))
                    .child(pane("Main")),
            ),
        )
}

fn grids(p: Palette) -> Stack {
    let spec = GridSpec::new(px(140.), px(200.), s::S12);
    let mut out = section("ResponsiveGrid", p).child(caption(
        "GridSpec::new(140, 200, S12): fewest columns ≤ 200, never < 140",
        p,
    ));
    for width in [300., 480., 720., 1000.] {
        let grid = ResponsiveGrid::new(px(width), spec);
        let (cols, w) = (grid.columns(), grid.item_width());
        out = out
            .child(caption(
                format!("{width} px → {cols} × {}", f32::from(w)),
                p,
            ))
            .child(frame(p).self_start().child(div().w(px(width)).child(
                grid.children((0..cols + 1).map(|i| item(format!("{}", i + 1), p).w(w).h(px(56.)))),
            )));
    }
    out
}

pub(super) fn render(p: Palette) -> Div {
    div()
        .p(s::S32)
        .flex()
        .flex_col()
        .gap(s::S48)
        .child(stacks(p))
        .child(clusters(p))
        .child(splits(p))
        .child(grids(p))
}

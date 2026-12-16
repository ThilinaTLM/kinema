//! Inline status panels for content that belongs on the page (confirmations,
//! workflow phases). Outcomes and page conditions use `toast` instead.
//!
//! Accessibility: the panel exposes `Role::Alert` for warnings and errors and
//! `Role::Status` otherwise, with the title (plus body) as its accessible name;
//! the tone is always paired with a distinct icon, never colour alone. An
//! optional action is a regular [`Button`] with its own focus and name.
use crate::{
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::primitives::button::Button,
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{opacity, palette, radius, size, space},
};
use gpui::{prelude::*, *};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Alert tone. `Success` is kept beside the shadcn-style
/// `Info | Warning | Error | Empty` because the personal-library confirmation
/// needs a positive state.
pub enum AlertTone {
    Info,
    Success,
    Warning,
    Error,
    Empty,
}
#[derive(IntoElement)]
pub struct Alert {
    id: Option<ElementId>,
    kind: AlertTone,
    title: SharedString,
    body: Option<SharedString>,
    action: Option<Button>,
}
impl Alert {
    pub fn new(kind: AlertTone, title: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            kind,
            title: title.into(),
            body: None,
            action: None,
        }
    }
    /// Element id. Defaults to one derived from the title, so sibling alerts
    /// with different titles never share an accessibility node.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }
    pub fn action(mut self, action: Button) -> Self {
        self.action = Some(action);
        self
    }
}
/// Status-tinted fill and edge for an alert; neutral kinds stay untinted.
fn tint(kind: AlertTone, ink: Hsla, surface: Hsla, subtle: Hsla) -> (Hsla, Hsla) {
    match kind {
        AlertTone::Info | AlertTone::Empty => (surface, subtle),
        _ => (
            surface.blend(ink.opacity(opacity::STATUS_WASH)),
            ink.opacity(opacity::ALERT_EDGE),
        ),
    }
}

impl RenderOnce for Alert {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let (icon, ink) = match self.kind {
            AlertTone::Info => (IconName::Info, p.ink_2),
            AlertTone::Success => (IconName::Check, p.ok),
            AlertTone::Warning => (IconName::Warning, p.warn),
            AlertTone::Error => (IconName::Error, p.err),
            AlertTone::Empty => (IconName::Search, p.ink_3),
        };
        let (fill, edge) = tint(self.kind, ink, p.surface_1, p.separator);
        let name: SharedString = match &self.body {
            Some(body) => format!("{}. {body}", self.title).into(),
            None => self.title.clone(),
        };
        let id = self
            .id
            .unwrap_or_else(|| ElementId::Name(format!("alert-{}", self.title).into()));
        div()
            .id(id)
            .role(match self.kind {
                AlertTone::Warning | AlertTone::Error => Role::Alert,
                _ => Role::Status,
            })
            .aria_label(name)
            .flex()
            .items_center()
            .rounded(radius::CONTROL)
            .gap(space::S12)
            .px(space::S12)
            .py(space::S12)
            .bg(fill)
            .border(size::HAIRLINE)
            .border_color(edge)
            .child(Icon::new(icon).color(ink))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap(space::S4)
                    .flex_col()
                    .child(
                        div()
                            .text(TextRole::Body)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .child(self.title),
                    )
                    .when_some(self.body, |el, body| {
                        el.child(div().text(TextRole::BodySm).text_color(p.ink_2).child(body))
                    }),
            )
            .when_some(self.action, |el, action| el.child(action))
    }
}

#[cfg(test)]
mod tests {
    use super::{AlertTone, tint};
    use crate::ui::theme::Palette;

    #[test]
    fn neutral_kinds_are_untinted_and_status_kinds_tint() {
        let p = Palette::dark();
        for kind in [AlertTone::Info, AlertTone::Empty] {
            assert_eq!(
                tint(kind, p.ok, p.surface_1, p.separator),
                (p.surface_1, p.separator)
            );
        }
        for kind in [AlertTone::Success, AlertTone::Warning, AlertTone::Error] {
            let (fill, edge) = tint(kind, p.err, p.surface_1, p.separator);
            assert_ne!(fill, p.surface_1);
            assert!(edge.a < 0.5);
        }
    }
}

//! Subtitles section: the wanted languages, an ordered list (grip, rank, name,
//! move up, remove) with an "Add language" menu, and OpenSubtitles.
//!
//! Reordering: the row's Move up button; drag a row onto another row; with a row focused,
//! Alt+Up / Alt+Down; or its context menu (right click, Menu key,
//! Shift+F10) › Move up / Move down / Remove. The row's description names
//! the keys, so screen readers announce them.
use super::rows;
use super::*;
use crate::ui::primitives::menu::{ContextMenuExt, MenuItem};
use crate::ui::primitives::overlay::Anchored;
use kinema_core::subtitle_languages::{self, SubtitleLanguages};

/// Languages the add menu offers: the common ones not yet listed.
pub(super) fn add_choices(chosen: &SubtitleLanguages) -> Vec<(&'static str, String)> {
    subtitle_languages::common_codes()
        .filter(|code| !chosen.contains(code))
        .map(|code| (code, subtitle_languages::display_name(code)))
        .collect()
}

/// What a language row carries while it is dragged; it also draws the drag ghost.
#[derive(Clone)]
pub(super) struct DraggedLanguage {
    pub(super) code: &'static str,
    name: SharedString,
}
impl Render for DraggedLanguage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = theme::metrics(cx);
        let p = theme::palette(cx);
        div()
            .flex()
            .items_center()
            .gap(s::S8)
            .px(s::S12)
            .h(theme::metrics(cx).row)
            .rounded(theme::radius::CONTROL)
            .bg(p.surface_4)
            .shadow(theme::lighting::lift_2(p))
            .text_at(TextRole::Body, &m)
            .weight(Weight::Semibold)
            .text_color(p.ink_1)
            .font_family(typography::UI_FAMILY)
            .child(Icon::new(IconName::Grip).color(p.ink_3))
            .child(self.name.clone())
    }
}

const LANGUAGES_HELP: &str = "The first one available is picked automatically.";
const ROW_KEYS: &str = "Alt+Up or Alt+Down moves it.";

impl SettingsView {
    pub(super) fn subtitles(&self, body: Div, compact: bool, cx: &Context<Self>) -> Div {
        let p = *theme::palette(cx);
        body.children(self.section_banner(Section::Subtitles, cx))
            .child(rows::group_label(
                "Languages",
                Some(LANGUAGES_HELP),
                false,
                &p,
            ))
            .child(self.subtitle_languages_block(p, cx))
            .child(rows::group_label("Online search", None, false, &p))
            .child(rows::list(
                "services-subtitles",
                "Online search",
                [self.service_row(Service::OpenSubtitles, compact, cx)],
                &p,
            ))
    }

    /// The welcome's subtitle language: one button that opens a menu.
    pub(super) fn first_language_row(&self, cx: &Context<Self>) -> AnyElement {
        let first = self.settings.subtitle_languages.codes().first();
        let name = first.map_or_else(String::new, |code| subtitle_languages::display_name(code));
        let weak = cx.entity().downgrade();
        let menu = self.language_menu.clone();
        rows::SettingRow::new("welcome-language", "Subtitle language")
            .icon(IconName::Subtitles)
            .help("Picked automatically when available.")
            .control(
                div()
                    .relative()
                    .child(
                        Button::new("welcome-language-choose", name.clone())
                            .size(crate::ui::primitives::button::ButtonSize::Md)
                            .name(format!("Subtitle language: {name}"))
                            .on_click(move |event, window, cx| {
                                let pointer = !event.is_keyboard();
                                let _ = weak.update(cx, |this, cx| {
                                    let choices = subtitle_languages::common_codes()
                                        .map(|code| (code, subtitle_languages::display_name(code)))
                                        .collect();
                                    this.open_language_menu(
                                        "Subtitle language",
                                        choices,
                                        SettingChange::SubtitleFirst,
                                        pointer,
                                        window,
                                        cx,
                                    )
                                });
                            }),
                    )
                    .when_some(menu, |el, menu| {
                        el.child(
                            Anchored::parent("welcome-language-menu")
                                .presentation(menu.read(cx).presentation())
                                .child(menu),
                        )
                    }),
            )
            .into_any_element()
    }

    /// Opens a menu of languages below its button; the chosen code goes
    /// through `change`.
    fn open_language_menu(
        &mut self,
        label: &'static str,
        choices: Vec<(&'static str, String)>,
        change: fn(&'static str) -> SettingChange,
        pointer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.language_menu.is_some() {
            return;
        }
        let weak = cx.entity().downgrade();
        let items = choices
            .into_iter()
            .map(|(code, name)| {
                let weak = weak.clone();
                MenuItem::action(name, move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.change("Subtitles", change(code), cx));
                })
            })
            .collect();
        let menu = cx.new(|cx| {
            Menu::new(items, window, cx)
                .label(label)
                .opened_by_pointer(pointer)
        });
        self.language_menu_subscription =
            Some(cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
                this.language_menu = None;
                this.language_menu_subscription = None;
                cx.notify();
            }));
        self.language_menu = Some(menu);
        cx.notify();
    }

    pub(super) fn subtitle_languages_block(&self, p: theme::Palette, cx: &Context<Self>) -> Div {
        let languages = &self.settings.subtitle_languages;
        let count = languages.codes().len();
        let mut items: Vec<AnyElement> = languages
            .codes()
            .iter()
            .enumerate()
            .map(|(index, &code)| self.language_row(index, code, count, &p, cx))
            .collect();
        let weak = cx.entity().downgrade();
        let menu = self.language_menu.clone();
        let add = div()
            .relative()
            .child(
                Button::new("subtitle-add", "Add language")
                    .variant(ButtonVariant::Ghost)
                    .size(crate::ui::primitives::button::ButtonSize::Md)
                    .icon(IconName::Plus)
                    .disabled(add_choices(languages).is_empty())
                    .on_click(move |event, window, cx| {
                        let pointer = !event.is_keyboard();
                        let _ = weak.update(cx, |this, cx| {
                            this.open_language_menu(
                                "Add subtitle language",
                                add_choices(&this.settings.subtitle_languages),
                                SettingChange::SubtitleAdd,
                                pointer,
                                window,
                                cx,
                            )
                        });
                    }),
            )
            .when_some(menu, |el, menu| {
                el.child(
                    Anchored::parent("subtitle-add-menu")
                        .presentation(menu.read(cx).presentation())
                        .child(menu),
                )
            });
        items.push(
            div()
                .flex()
                .items_center()
                .gap(s::S12)
                .pl(s::S8)
                .pr(s::S16)
                .min_h(theme::layout::settings::ROW_MIN_HEIGHT)
                .child(add)
                .into_any_element(),
        );
        div().child(rows::list(
            "subtitle-languages",
            "Subtitle languages, most wanted first",
            items,
            &p,
        ))
    }

    fn language_row(
        &self,
        index: usize,
        code: &'static str,
        count: usize,
        p: &theme::Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let m = theme::metrics(cx);
        let name: SharedString = subtitle_languages::display_name(code).into();
        let rank = index + 1;
        let only_one = count == 1;
        let id = ElementId::Name(format!("subtitle-language-{code}").into());
        let weak = cx.entity().downgrade();
        let (keys, drop, remove) = (weak.clone(), weak.clone(), weak.clone());
        let (raise, menu) = (weak.clone(), weak);
        let dragged = DraggedLanguage {
            code,
            name: name.clone(),
        };
        let hover = p.surface_3;
        let row = Pressable::new(id.clone(), Role::ListItem)
            .name(format!("{rank}. {name}"))
            .aria_description(ROW_KEYS)
            .fill(StateFill::hover(transparent_black(), p.surface_2))
            .flex()
            .items_center()
            .gap(theme::layout::settings::COLUMN_GAP)
            .pl(s::S12)
            .pr(s::S12)
            .min_h(theme::layout::settings::ROW_MIN_HEIGHT)
            .rounded(theme::radius::POPOVER)
            .cursor_grab()
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<DraggedLanguage>(move |style, _, _, _| style.bg(hover))
            .on_drop(move |dragged: &DraggedLanguage, _, cx| {
                let code = dragged.code;
                let _ = drop.update(cx, |this, cx| {
                    this.change("Subtitles", SettingChange::SubtitleMove(code, index), cx)
                });
            })
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                let stroke = &event.keystroke;
                if !stroke.modifiers.alt {
                    return;
                }
                let change = match stroke.key.as_str() {
                    "up" => SettingChange::SubtitleUp(code),
                    "down" => SettingChange::SubtitleDown(code),
                    _ => return,
                };
                cx.stop_propagation();
                let _ = keys.update(cx, |this, cx| this.change("Subtitles", change, cx));
            })
            .child(Icon::new(IconName::Grip).color(p.ink_4))
            .child(
                div()
                    .w(theme::layout::settings::RANK_COLUMN)
                    .flex_none()
                    .text_at(TextRole::Body, &m)
                    .weight(Weight::Semibold)
                    .tabular()
                    .text_color(p.ink_3)
                    .child(rank.to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_at(TextRole::Body, &m)
                    .weight(Weight::Semibold)
                    .child(name.clone()),
            )
            .when(index > 0, |row| {
                row.child(
                    Button::icon_button(
                        ("subtitle-up", index),
                        IconName::ArrowUp,
                        format!("Move {name} up"),
                    )
                    .on_click(move |_, _, cx| {
                        let _ = raise.update(cx, |this, cx| {
                            this.change("Subtitles", SettingChange::SubtitleUp(code), cx)
                        });
                    }),
                )
            })
            .child(
                Button::icon_button(
                    ("subtitle-remove", index),
                    IconName::Close,
                    format!("Remove {name}"),
                )
                .disabled(only_one)
                .on_click(move |_, _, cx| {
                    let _ = remove.update(cx, |this, cx| {
                        this.change("Subtitles", SettingChange::SubtitleRemove(code), cx)
                    });
                }),
            );
        row.context_menu((id, "menu"), move |_, _| {
            let action = |label: &'static str, change: SettingChange, enabled: bool| {
                let weak = menu.clone();
                MenuItem::action(label, move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.change("Subtitles", change, cx));
                })
                .disabled_because((!enabled).then(|| "Not available here".into()))
            };
            vec![
                action("Move up", SettingChange::SubtitleUp(code), index > 0),
                action(
                    "Move down",
                    SettingChange::SubtitleDown(code),
                    index + 1 < count,
                ),
                MenuItem::Separator,
                action("Remove", SettingChange::SubtitleRemove(code), !only_one).danger(true),
            ]
        })
        .into_any_element()
    }
}

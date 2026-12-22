//! The Discover page: headed rows of posters. Each row is one line until it is
//! expanded, so the page never needs a sideways scroller.
use super::*;
use crate::controllers::coordinator::{DiscoverRow, SettingsDestination};
use kinema_core::{
    browse_filters::genres_for,
    discover::{Activity, RowKey, RowState},
};

const OFFLINE: &str = "Couldn’t load titles from TMDB. Check your connection and try again.";

/// Poster cards shown for a row: its first line, or everything once expanded.
pub(super) fn shown_titles(titles: usize, columns: usize, expanded: bool) -> usize {
    if expanded {
        titles
    } else {
        titles.min(columns)
    }
}

/// `mixed`: the page shows movies and series, so genre rows name their kind.
pub(super) fn heading(row: &DiscoverRow, mixed: bool) -> String {
    match row.key {
        RowKey::TopPicks => "Top picks for you".into(),
        RowKey::Trending => "Trending this week".into(),
        RowKey::Because(_) => match &row.seed {
            Some((name, Activity::Watched)) => format!("Because you watched {name}"),
            Some((name, Activity::InProgress)) => format!("Because you started {name}"),
            Some((name, Activity::Saved)) => format!("Because you saved {name}"),
            None => "Because of your activity".into(),
        },
        RowKey::NewInGenre(kind, id) => {
            let genre = genres_for(kind)
                .iter()
                .find(|genre| genre.id == id)
                .map_or("your favourite genre", |genre| genre.name);
            if mixed {
                format!("New in {genre} · {}", group_label(kind).0)
            } else {
                format!("New in {genre}")
            }
        }
    }
}

impl Browse {
    /// The titles Discover has cards for, in page order.
    pub(super) fn discover_titles(&self, cx: &App) -> Vec<Vec<BrowseTitle>> {
        let rows = &self.coordinator.read(cx).discover.rows;
        rows.iter()
            .map(|row| {
                let expanded = self.expanded.contains(&row.key);
                let count = shown_titles(row.titles.len(), self.discover_cols, expanded);
                row.titles[..count].to_vec()
            })
            .collect()
    }

    /// A page that shows no rows: TMDB is missing, unreachable or has nothing.
    fn discover_state(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.coordinator.read(cx);
        let page = &state.discover;
        let coordinator = self.coordinator.clone();
        if !state.discover_available() {
            let weak = cx.entity().downgrade();
            return Some(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        StateView::new("discover-connect", ViewState::Empty).empty(
                            IconName::Compass,
                            "Discover needs TMDB",
                            Some(
                                "Connect a free TMDB account to see trending titles and picks \
                             based on what you watch and save."
                                    .into(),
                            ),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(theme::space::S8)
                            .child(
                                Button::new("discover-connect-tmdb", "Connect TMDB")
                                    .variant(ButtonVariant::Primary)
                                    .on_click(move |_, _, cx| {
                                        coordinator.update(cx, |c, cx| {
                                            c.open_settings_at(SettingsDestination::Tmdb, cx)
                                        })
                                    }),
                            )
                            .child(Button::new("discover-open-browse", "Open Browse").on_click(
                                move |_, _, cx| {
                                    let _ =
                                        weak.update(cx, |_, cx| cx.emit(BrowseRequest::ShowBrowse));
                                },
                            )),
                    )
                    .into_any_element(),
            );
        }
        let failed = page.rows.iter().all(|row| row.state == RowState::Failed);
        if !failed || page.rows.is_empty() && page.busy() {
            return None;
        }
        let message = if page.rows.is_empty() {
            page.problem.clone()
        } else {
            Some(page.problem.clone().unwrap_or_else(|| OFFLINE.into()))
        };
        Some(match message {
            Some(message) => StateView::new("discover-error", ViewState::Error)
                .message(message)
                .on_retry(move |_, cx| coordinator.update(cx, |c, cx| c.retry_discover(cx)))
                .into_any_element(),
            None => StateView::new("discover-empty", ViewState::Empty)
                .empty(
                    IconName::Compass,
                    "Nothing to show here",
                    Some("TMDB has no new titles for you right now.".into()),
                )
                .into_any_element(),
        })
    }

    /// The page and whether it is the scrolling list (which insets itself).
    pub(super) fn discover_content(
        &mut self,
        cols: usize,
        width: f32,
        row_height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        if let Some(state) = self.discover_state(cx) {
            self.group_rows.clear();
            return (state, false);
        }
        let page = &self.coordinator.read(cx).discover;
        let mixed = page.kind.is_none();
        let hint = !page.has_seeds && !page.busy();
        let mut shown = page.rows.clone();
        if shown.is_empty() {
            shown.push(DiscoverRow {
                key: RowKey::Trending,
                seed: None,
                state: RowState::Loading,
                titles: Vec::new(),
            });
        }
        let personal = self
            .coordinator
            .read(cx)
            .settings
            .as_ref()
            .is_some_and(|settings| settings.personal_picks);
        let states: Vec<RowState> = shown.iter().map(|row| row.state).collect();
        let rows = discover_rows(&states, &self.discover_sizes, cols);
        let visible_cards = self.prepare_rows(&rows, row_height, window, cx);
        let mut children = Vec::with_capacity(rows.len() + 1);
        for row in &rows {
            children.push(match row {
                GroupRow::Header(index) => {
                    let row = &shown[*index];
                    let mut section = Section::new(heading(row, mixed)).overline();
                    if row.titles.len() > cols {
                        section = section.trailing(self.expand_button(*index, row, mixed, cx));
                    }
                    div()
                        .id(("discover-row", *index))
                        .when(*index > 0, |el| {
                            el.pt(theme::layout::browse::SEARCH_GROUP_GAP)
                        })
                        .child(section)
                        .into_any_element()
                }
                GroupRow::Cards(range) => self.cards_row(range.clone(), &visible_cards, width, cx),
                GroupRow::Skeleton(_) => skeleton_row(cols, width),
                GroupRow::Notice(index) | GroupRow::Footer(index) => {
                    let coordinator = self.coordinator.clone();
                    div()
                        .max_w(theme::layout::browse::SEARCH_NOTICE_MAX_WIDTH)
                        .child(
                            Alert::new(AlertTone::Error, "Couldn’t load this row")
                                .body("TMDB did not answer.")
                                .action(Button::new(("discover-retry", *index), "Retry").on_click(
                                    move |_, _, cx| {
                                        coordinator.update(cx, |c, cx| c.retry_discover(cx))
                                    },
                                )),
                        )
                        .into_any_element()
                }
            });
        }
        if hint && personal {
            children.push(
                div()
                    .id("discover-hint")
                    .pt(theme::layout::browse::SEARCH_GROUP_GAP)
                    .text(TextRole::BodySm)
                    .text_color(theme::palette(cx).ink_2)
                    .child("Watch or save a few titles to get picks based on them here.")
                    .into_any_element(),
            );
        }
        self.group_rows = rows;
        let list = self.group_list("v3-discover-rows", children, window, cx);
        (list, true)
    }

    fn expand_button(
        &self,
        index: usize,
        row: &DiscoverRow,
        mixed: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let key = row.key;
        let expanded = self.expanded.contains(&key);
        let label = if expanded { "Show less" } else { "Show more" };
        Button::new(("discover-expand", index), label)
            .variant(ButtonVariant::Ghost)
            .name(format!("{label}: {}", heading(row, mixed)))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.expanded.remove(&key) {
                    this.expanded.insert(key);
                }
                cx.notify();
            }))
    }

    /// Failed background refreshes keep the saved titles and say so once.
    pub(super) fn discover_toast(&self, cx: &App) -> Option<ToastSpec> {
        let state = self.coordinator.read(cx);
        let page = &state.discover;
        if self.cells.is_empty() || page.busy() || !(page.stale || page.problem.is_some()) {
            return None;
        }
        let message = page.problem.clone();
        let coordinator = self.coordinator.clone();
        Some(
            ToastSpec::new(
                "discover-stale",
                AlertTone::Warning,
                "Showing previous results",
            )
            .body(message.unwrap_or_else(|| "TMDB could not refresh every row.".into()))
            .action("Retry", move |_, cx| {
                coordinator.update(cx, |c, cx| c.retry_discover(cx))
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn headings_state_the_real_reason() {
        let row = |key, seed: Option<Activity>| DiscoverRow {
            key,
            seed: seed.map(|activity| ("Heat".to_owned(), activity)),
            state: RowState::Ready,
            titles: Vec::new(),
        };
        let because = |activity| heading(&row(RowKey::Because(1), Some(activity)), true);
        assert_eq!(because(Activity::Watched), "Because you watched Heat");
        assert_eq!(because(Activity::InProgress), "Because you started Heat");
        assert_eq!(because(Activity::Saved), "Because you saved Heat");
        let genre = row(RowKey::NewInGenre(MediaKind::Movie, 18), None);
        assert_eq!(heading(&genre, true), "New in Drama · Movies");
        assert_eq!(heading(&genre, false), "New in Drama");
    }

    #[test]
    fn a_row_is_one_line_until_expanded() {
        assert_eq!(shown_titles(20, 6, false), 6);
        assert_eq!(shown_titles(4, 6, false), 4);
        assert_eq!(shown_titles(20, 6, true), 20);
    }
}

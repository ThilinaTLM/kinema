//! Header Filters popover bodies for both Browse scopes. Choices apply
//! immediately; the host owns state and receives the next value.
//!
//! - Browse: provider-backed facets (sort, genres, release, rating) when TMDB
//!   Discover can serve them; otherwise only a sort of the loaded results, with
//!   a note saying why the other facets are unavailable.
//! - My Kinema: watch status and sort of the local query.
use super::{LibraryFilters, Sort};
use crate::{
    ui::blocks::filter_panel::{FilterPanel, FilterSection},
    ui::primitives::choice_card::ChoiceChip,
};
use gpui::{prelude::*, *};
use kinema_core::{
    browse_filters::{BrowseFilters, BrowseSort, YearRange, genres_offered},
    library::{LibraryKind, LibrarySort, LibrarySource, WatchFilter},
};
use std::rc::Rc;

type Apply<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// Server-side Browse sorts, in display order.
pub(crate) fn browse_sorts() -> [(BrowseSort, &'static str); 4] {
    [
        (BrowseSort::Popular, "Popular"),
        (BrowseSort::TopRated, "Top rated"),
        (BrowseSort::Newest, "Newest"),
        (BrowseSort::Title, "Title A–Z"),
    ]
}

/// Release-period presets; `None` is "Any".
pub(crate) fn release_presets() -> [(Option<YearRange>, &'static str); 6] {
    let range = |from, to| Some(YearRange { from, to });
    [
        (None, "Any time"),
        (range(2020, 2029), "2020s"),
        (range(2010, 2019), "2010s"),
        (range(2000, 2009), "2000s"),
        (range(1990, 1999), "1990s"),
        (range(1900, 1989), "Classics"),
    ]
}

/// Minimum TMDB score presets; `None` is "Any".
pub(crate) fn rating_presets() -> [(Option<u8>, &'static str); 4] {
    [
        (None, "Any"),
        (Some(6), "6+"),
        (Some(7), "7+"),
        (Some(8), "8+"),
    ]
}

/// Why provider facets are unavailable, if they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FilterMode {
    /// TMDB Discover serves every facet.
    Provider,
    /// A search is active; provider facets pause, loaded results can be sorted.
    Searching,
    /// The active provider has no filtered endpoint.
    Unsupported,
}

/// Active count shown on the Browse chip for the current mode.
pub(crate) fn browse_active(mode: FilterMode, filters: &BrowseFilters, local: Sort) -> usize {
    match mode {
        FilterMode::Provider => filters.active_count(),
        _ => usize::from(local != Sort::Provider),
    }
}

pub(crate) struct BrowsePanel {
    pub mode: FilterMode,
    pub kind: LibraryKind,
    pub filters: BrowseFilters,
    /// Client-side order of loaded results, used when facets are unavailable.
    pub local: Sort,
    pub apply: Apply<BrowseFilters>,
    pub apply_local: Apply<Sort>,
}

impl BrowsePanel {
    pub(crate) fn render(self) -> FilterPanel {
        let Self {
            mode,
            kind,
            filters,
            local,
            apply,
            apply_local,
        } = self;
        if mode != FilterMode::Provider {
            let mut sort = FilterSection::new("Sort").hint("loaded results");
            for (value, label) in Sort::options() {
                let apply_local = apply_local.clone();
                sort = sort.child(
                    ChoiceChip::new(SharedString::from(format!("local-sort-{label}")), label)
                        .selected(local == value)
                        .on_click(move |_, window, cx| apply_local(value, window, cx)),
                );
            }
            let panel = FilterPanel::new("Filters")
                .section(sort)
                .footer(match mode {
                    FilterMode::Searching => {
                        "Genre, release and rating filters pause while searching."
                    }
                    _ => "Genre, release and rating filters need TMDB as the Browse provider.",
                });
            return if local == Sort::Provider {
                panel
            } else {
                panel.on_reset(move |window, cx| apply_local(Sort::Provider, window, cx))
            };
        }

        let choose = |id: String,
                      label: SharedString,
                      selected: bool,
                      next: BrowseFilters,
                      apply: &Apply<BrowseFilters>| {
            let apply = apply.clone();
            ChoiceChip::new(SharedString::from(id), label)
                .selected(selected)
                .on_click(move |_, window, cx| apply(next.clone(), window, cx))
        };

        let mut sort = FilterSection::new("Sort");
        for (value, label) in browse_sorts() {
            let mut next = filters.clone();
            next.sort = value;
            sort = sort.child(choose(
                format!("browse-sort-{label}"),
                label.into(),
                filters.sort == value,
                next,
                &apply,
            ));
        }

        let mut genres = FilterSection::new("Genres").hint("match all selected");
        for genre in genres_offered(kind) {
            let selected = filters.genres.contains(&genre.id);
            let mut next = filters.clone();
            if selected {
                next.genres.remove(&genre.id);
            } else {
                next.genres.insert(genre.id);
            }
            genres = genres.child(
                choose(
                    format!("browse-genre-{}", genre.id),
                    genre.name.into(),
                    selected,
                    next,
                    &apply,
                )
                .multi(),
            );
        }

        let mut release = FilterSection::new("Released");
        for (value, label) in release_presets() {
            let mut next = filters.clone();
            next.years = value;
            release = release.child(choose(
                format!("browse-release-{label}"),
                label.into(),
                filters.years == value,
                next,
                &apply,
            ));
        }

        let mut rating = FilterSection::new("Rating").hint("TMDB score");
        for (value, label) in rating_presets() {
            let mut next = filters.clone();
            next.min_rating = value;
            rating = rating.child(choose(
                format!("browse-rating-{label}"),
                label.into(),
                filters.min_rating == value,
                next,
                &apply,
            ));
        }

        let panel = FilterPanel::new("Filters")
            .section(sort)
            .section(genres)
            .section(release)
            .section(rating);
        if filters.is_default() {
            panel
        } else {
            panel.on_reset(move |window, cx| apply(BrowseFilters::default(), window, cx))
        }
    }
}

/// Number of non-default My Kinema choices (kind lives in the toolbar).
pub(crate) fn library_active(filters: &LibraryFilters) -> usize {
    usize::from(filters.status != WatchFilter::Any)
        + usize::from(filters.sort != LibrarySort::default())
}

pub(crate) fn library_panel(
    source: LibrarySource,
    filters: LibraryFilters,
    apply: impl Fn(LibraryFilters, &mut Window, &mut App) + 'static,
) -> FilterPanel {
    let apply: Apply<LibraryFilters> = Rc::new(apply);
    let mut status = FilterSection::new("Show");
    for (value, label) in LibraryFilters::status_options(filters.kind) {
        let apply = apply.clone();
        let mut next = filters;
        next.status = value;
        status = status.child(
            ChoiceChip::new(SharedString::from(format!("library-status-{label}")), label)
                .selected(filters.status == value)
                .on_click(move |_, window, cx| apply(next, window, cx)),
        );
    }
    let mut sort = FilterSection::new("Sort");
    for (value, label) in LibraryFilters::sort_options(source) {
        let apply = apply.clone();
        let mut next = filters;
        next.sort = value;
        sort = sort.child(
            ChoiceChip::new(SharedString::from(format!("library-sort-{label}")), label)
                .selected(filters.sort == value)
                .on_click(move |_, window, cx| apply(next, window, cx)),
        );
    }
    let panel = FilterPanel::new("Filters").section(status).section(sort);
    if library_active(&filters) == 0 {
        panel
    } else {
        panel.on_reset(move |window, cx| {
            apply(
                LibraryFilters {
                    kind: filters.kind,
                    ..LibraryFilters::default()
                },
                window,
                cx,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn presets_start_with_any_and_are_valid() {
        assert_eq!(release_presets()[0].0, None);
        assert!(
            release_presets()
                .iter()
                .filter_map(|(r, _)| *r)
                .all(YearRange::is_valid)
        );
        assert_eq!(rating_presets()[0].0, None);
        assert_eq!(browse_sorts()[0].0, BrowseSort::default());
    }

    #[::core::prelude::v1::test]
    fn active_count_follows_mode() {
        let mut filters = BrowseFilters::default();
        filters.genres.insert(28);
        assert_eq!(
            browse_active(FilterMode::Provider, &filters, Sort::Title),
            1
        );
        // Provider facets are paused while searching; only the local sort counts.
        assert_eq!(
            browse_active(FilterMode::Searching, &filters, Sort::Title),
            1
        );
        assert_eq!(
            browse_active(FilterMode::Unsupported, &filters, Sort::Provider),
            0
        );
    }

    #[::core::prelude::v1::test]
    fn library_active_ignores_kind() {
        let mut filters = LibraryFilters::default();
        filters.set_kind(kinema_core::library::LibraryKind::Movies);
        assert_eq!(library_active(&filters), 0);
        filters.status = WatchFilter::Watched;
        filters.sort = LibrarySort::Title;
        assert_eq!(library_active(&filters), 2);
    }
}

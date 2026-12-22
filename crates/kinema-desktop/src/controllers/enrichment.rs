//! Pure merge policy for optional metadata enrichment. The worker returns the
//! canonical (already per-field ranked) record; the UI only overlays it onto
//! what is shown, so a successful primary view never loses a value and nothing
//! flickers or shows a loading state.
use super::coordinator::BrowseTitle;
use crate::catalog_worker::{EnrichMode, ImdbMapping, MetadataAction};
use crate::tmdb::TmdbDetails;
use kinema_core::catalog::{CatalogDisplay, CatalogTitle, ImdbId, TitleDetails, TitleFacts};
use kinema_core::{
    MediaKind,
    provider::{ProviderId, ProviderPriority},
};
use std::time::Duration;

/// Maximum IMDb IDs in one card batch (the worker's documented cap).
pub(crate) const CARD_BATCH: usize = 20;
/// Visible-set changes must rest this long before a batch is submitted.
pub(crate) const CARD_DEBOUNCE: Duration = Duration::from_millis(250);
/// Most remembered "TMDB has no IMDb ID" titles before the memory restarts.
/// Forgetting costs only a local read: the answer is retained in the catalog.
pub(crate) const UNMAPPABLE_CAP: usize = 4096;

/// Deduplicated (first occurrence wins), capped at [`CARD_BATCH`].
pub(crate) fn visible_batch<T: PartialEq>(ids: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut batch: Vec<T> = Vec::new();
    for id in ids {
        if batch.len() == CARD_BATCH {
            break;
        }
        if !batch.contains(&id) {
            batch.push(id);
        }
    }
    batch
}

/// The cards on screen that enrichment can act on: IMDb-identified cards, and
/// TMDB cards whose IMDb mapping is not known yet (by kind and TMDB ID).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct VisibleCards {
    pub imdb: Vec<(MediaKind, ImdbId)>,
    pub unmapped: Vec<(MediaKind, u64)>,
}
impl VisibleCards {
    /// Collects from cards in screen order; each list is capped separately.
    pub(crate) fn of<'a>(titles: impl IntoIterator<Item = &'a BrowseTitle>) -> Self {
        let mut imdb = Vec::new();
        let mut unmapped = Vec::new();
        for title in titles {
            match (title.imdb(), title) {
                (Some(id), _) => imdb.push((title.kind(), id.clone())),
                (None, BrowseTitle::Tmdb(t)) => unmapped.push((t.kind, t.id)),
                (None, _) => (),
            }
        }
        Self {
            imdb: visible_batch(imdb),
            unmapped: visible_batch(unmapped),
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.imdb.is_empty() && self.unmapped.is_empty()
    }
}

/// One `MapImdb` batch per kind for the unmapped cards; empty without any.
pub(crate) fn map_actions(unmapped: &[(MediaKind, u64)]) -> Vec<MetadataAction> {
    [MediaKind::Movie, MediaKind::Series]
        .into_iter()
        .filter_map(|kind| {
            let tmdb: Vec<u64> = unmapped
                .iter()
                .filter(|(k, _)| *k == kind)
                .map(|(_, id)| *id)
                .collect();
            (!tmdb.is_empty()).then_some(MetadataAction::MapImdb { kind, tmdb })
        })
        .collect()
}

/// A TMDB card with a newly retained mapping: the IMDb ID, and only the card
/// facts it lacked. `None` when the card is not this title or nothing changes.
pub(crate) fn map_card(
    card: &BrowseTitle,
    mapping: &ImdbMapping,
    kind: MediaKind,
) -> Option<BrowseTitle> {
    let BrowseTitle::Tmdb(t) = card else {
        return None;
    };
    if t.id != mapping.tmdb || t.kind != kind {
        return None;
    }
    let display = merge_display(&t.display, &mapping.display);
    let imdb = t.imdb.clone().or_else(|| mapping.imdb.clone());
    if display == *t.display && imdb == t.imdb {
        return None;
    }
    let mut next = t.clone();
    next.display = std::sync::Arc::new(display);
    next.imdb = imdb;
    Some(BrowseTitle::Tmdb(next))
}

/// Details enrichment of one title; `None` without an IMDb ID or enricher.
pub(crate) fn detail_action(
    kind: MediaKind,
    imdb: Option<ImdbId>,
    providers: Vec<ProviderId>,
    priority: &ProviderPriority,
) -> Option<MetadataAction> {
    if providers.is_empty() {
        return None;
    }
    Some(MetadataAction::Enrich {
        kind,
        imdb: vec![imdb?],
        providers,
        priority: priority.order().to_vec(),
        mode: EnrichMode::Details,
    })
}

/// One CardFields batch per kind; empty without ids or enrichers.
pub(crate) fn card_actions(
    cards: &[(MediaKind, ImdbId)],
    providers: &[ProviderId],
    priority: &ProviderPriority,
) -> Vec<MetadataAction> {
    if providers.is_empty() {
        return Vec::new();
    }
    [MediaKind::Movie, MediaKind::Series]
        .into_iter()
        .filter_map(|kind| {
            let ids = cards.iter().filter(|(k, _)| *k == kind);
            let imdb = visible_batch(ids.map(|(_, id)| id.clone()));
            (!imdb.is_empty()).then(|| MetadataAction::Enrich {
                kind,
                imdb,
                providers: providers.to_vec(),
                priority: priority.order().to_vec(),
                mode: EnrichMode::CardFields,
            })
        })
        .collect()
}

/// A result applies only to the exact request and generation still wanted.
pub(crate) fn is_current(
    wanted: Option<(&MetadataAction, u64)>,
    action: &MetadataAction,
    generation: u64,
) -> bool {
    wanted.is_some_and(|(a, g)| a == action && g == generation)
}

fn take<T: Clone>(target: &mut Option<T>, src: &Option<T>) {
    if src.is_some() {
        target.clone_from(src);
    }
}
fn take_list<T: Clone>(target: &mut Vec<T>, src: &[T]) {
    if !src.is_empty() {
        *target = src.to_vec();
    }
}

/// Values present in `src` replace those in `target`; absent ones never erase.
pub(crate) fn overlay_facts(target: &mut TitleFacts, src: &TitleFacts) {
    take(&mut target.tmdb_rating, &src.tmdb_rating);
    take(&mut target.tmdb_vote_count, &src.tmdb_vote_count);
    take(&mut target.imdb_rating, &src.imdb_rating);
    take(&mut target.runtime_minutes, &src.runtime_minutes);
    take(&mut target.status, &src.status);
    take(&mut target.release_date, &src.release_date);
    take(&mut target.first_air_date, &src.first_air_date);
    take(&mut target.last_air_date, &src.last_air_date);
    take(&mut target.certification, &src.certification);
    take(&mut target.original_language, &src.original_language);
    take_list(&mut target.directors, &src.directors);
    take_list(&mut target.creators, &src.creators);
    take_list(&mut target.cast, &src.cast);
    take_list(&mut target.studios, &src.studios);
    take_list(&mut target.networks, &src.networks);
    take(&mut target.tagline, &src.tagline);
    take_list(&mut target.writers, &src.writers);
    take_list(&mut target.countries, &src.countries);
    take(&mut target.release_info, &src.release_info);
}

/// Cinemeta-primary details: overlay the canonical merged record in place.
pub(crate) fn merge_cinemeta_details(target: &mut TitleDetails, src: &TitleDetails) {
    overlay_facts(&mut target.facts, &src.facts);
    target.title = src.title.clone();
    take(&mut target.poster_url, &src.poster_url);
    take(&mut target.background_url, &src.background_url);
    take(&mut target.release_info, &src.release_info);
    take_list(&mut target.genres, &src.genres);
    take_list(&mut target.episodes, &src.episodes);
}

/// TMDB-primary details: facts and gaps only; TMDB-native identity stays.
pub(crate) fn merge_tmdb_details(target: &mut TmdbDetails, src: &TitleDetails) {
    overlay_facts(&mut target.facts, &src.facts);
    if target.backdrop_url.is_none() {
        target.backdrop_url.clone_from(&src.background_url);
    }
    if target.genres.is_empty() {
        target.genres.clone_from(&src.genres);
    }
    if target.title.poster_url.is_none() {
        target.title.poster_url = src
            .poster_url
            .clone()
            .or_else(|| src.title.poster_url().map(str::to_owned));
    }
}

/// Fills only gaps in `base` from `src` (the card's own provider keeps priority).
fn fill_display(base: &CatalogDisplay, src: &CatalogTitle) -> CatalogDisplay {
    merge_display(base, src.display())
}
fn merge_display(base: &CatalogDisplay, src: &CatalogDisplay) -> CatalogDisplay {
    CatalogDisplay {
        year: base.year.or(src.year),
        poster_url: base.poster_url.clone().or_else(|| src.poster_url.clone()),
        imdb_rating: base.imdb_rating.or(src.imdb_rating),
        tmdb_rating: base.tmdb_rating.or(src.tmdb_rating),
        runtime_minutes: base.runtime_minutes.or(src.runtime_minutes),
        genres: if base.genres.is_empty() {
            src.genres.clone()
        } else {
            base.genres.clone()
        },
        season_count: base.season_count.or(src.season_count),
    }
}

/// The card with its gaps filled, or `None` when nothing would change.
pub(crate) fn fill_card(card: &BrowseTitle, src: &CatalogTitle) -> Option<BrowseTitle> {
    let filled = match card {
        // Local Library projections already contain canonical metadata; never
        // turn offline saved browsing into a provider enrichment crawl.
        BrowseTitle::Local(_) => return None,
        BrowseTitle::Cinemeta(t) => {
            let base = t.display().clone();
            let display = fill_display(&base, src);
            if display == base {
                return None;
            }
            BrowseTitle::Cinemeta(t.clone().with_display(display))
        }
        BrowseTitle::Tmdb(t) => {
            let display = fill_display(&t.display, src);
            let poster = t
                .poster_url
                .clone()
                .or_else(|| src.poster_url().map(str::to_owned));
            let overview = t
                .overview
                .clone()
                .or_else(|| src.overview().map(str::to_owned));
            if display == *t.display && poster == t.poster_url && overview == t.overview {
                return None;
            }
            let mut next = t.clone();
            next.display = std::sync::Arc::new(display);
            next.poster_url = poster;
            next.overview = overview;
            BrowseTitle::Tmdb(next)
        }
    };
    Some(filled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_core::catalog::ImdbRating;
    fn id(n: u32) -> ImdbId {
        ImdbId::new(format!("tt{n:07}")).unwrap_or_else(|e| panic!("{e}"))
    }
    fn title(n: u32) -> CatalogTitle {
        CatalogTitle::new(id(n), MediaKind::Movie, "Name", None).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn batch_is_deduplicated_ordered_and_capped() {
        let batch = visible_batch((0..50).map(|n| id(n % 30)));
        assert_eq!(batch.len(), CARD_BATCH);
        assert_eq!(batch[0], id(0));
        assert_eq!(batch[19], id(19));
        assert_eq!(visible_batch([id(2), id(1), id(2)]), vec![id(2), id(1)]);
        assert!(visible_batch::<ImdbId>([]).is_empty());
    }

    #[test]
    fn actions_skip_without_enrichers_or_ids_and_cap_batches() {
        let priority = ProviderPriority::default();
        let one = detail_action(
            MediaKind::Movie,
            Some(id(1)),
            vec![ProviderId::Tmdb],
            &priority,
        );
        assert!(matches!(
            one,
            Some(MetadataAction::Enrich {
                mode: EnrichMode::Details,
                ref imdb,
                ..
            }) if imdb.len() == 1
        ));
        assert!(detail_action(MediaKind::Movie, None, vec![ProviderId::Tmdb], &priority).is_none());
        assert!(detail_action(MediaKind::Movie, Some(id(1)), vec![], &priority).is_none());
        let mixed: Vec<_> = (0..40)
            .map(|n| (MediaKind::Series, id(n)))
            .chain([(MediaKind::Movie, id(50))])
            .collect();
        let sizes: Vec<_> = card_actions(&mixed, &[ProviderId::Cinemeta], &priority)
            .into_iter()
            .map(|action| match action {
                MetadataAction::Enrich {
                    kind,
                    imdb,
                    mode: EnrichMode::CardFields,
                    ..
                } => (kind, imdb.len()),
                _ => panic!("card batch"),
            })
            .collect();
        assert_eq!(
            sizes,
            [(MediaKind::Movie, 1), (MediaKind::Series, CARD_BATCH)]
        );
        assert!(card_actions(&[], &[ProviderId::Tmdb], &priority).is_empty());
        assert!(card_actions(&mixed, &[], &priority).is_empty());
    }

    #[test]
    fn stale_generation_or_action_is_rejected() {
        let priority = ProviderPriority::default();
        let a = detail_action(
            MediaKind::Movie,
            Some(id(1)),
            vec![ProviderId::Tmdb],
            &priority,
        )
        .unwrap_or_else(|| panic!("action"));
        let b = detail_action(
            MediaKind::Movie,
            Some(id(2)),
            vec![ProviderId::Tmdb],
            &priority,
        )
        .unwrap_or_else(|| panic!("action"));
        assert!(is_current(Some((&a, 3)), &a, 3));
        assert!(!is_current(Some((&a, 3)), &a, 2));
        assert!(!is_current(Some((&a, 3)), &b, 3));
        assert!(!is_current(None, &a, 3));
    }

    #[test]
    fn footer_lists_only_contributors_in_priority_order() {
        use kinema_core::provider::attribution;
        let priority = ProviderPriority::default();
        assert_eq!(
            attribution(&[ProviderId::Tmdb, ProviderId::Cinemeta], &priority).as_deref(),
            Some("Data from Cinemeta and TMDB")
        );
        assert_eq!(
            attribution(&[ProviderId::Tmdb], &priority).as_deref(),
            Some("Data from TMDB")
        );
        let tmdb_first = ProviderPriority::new([ProviderId::Tmdb]);
        assert_eq!(
            attribution(&[ProviderId::Cinemeta, ProviderId::Tmdb], &tmdb_first).as_deref(),
            Some("Data from TMDB and Cinemeta")
        );
        assert_eq!(attribution(&[], &priority), None);
    }

    #[test]
    fn overlay_never_erases_and_replaces_present_values() {
        let mut target = TitleFacts {
            status: Some("Released".into()),
            directors: vec!["A".into()],
            tagline: Some("old".into()),
            ..TitleFacts::default()
        };
        let src = TitleFacts {
            tagline: Some("new".into()),
            studios: vec!["S".into()],
            ..TitleFacts::default()
        };
        overlay_facts(&mut target, &src);
        assert_eq!(target.status.as_deref(), Some("Released"));
        assert_eq!(target.directors, ["A"]);
        assert_eq!(target.tagline.as_deref(), Some("new"));
        assert_eq!(target.studios, ["S"]);
    }

    fn tmdb(id: u64, kind: MediaKind, imdb: Option<ImdbId>) -> BrowseTitle {
        BrowseTitle::Tmdb(crate::tmdb::TmdbTitle {
            id,
            kind,
            name: "Name".into(),
            overview: None,
            release_info: None,
            poster_url: None,
            display: Default::default(),
            imdb,
        })
    }

    #[test]
    fn visible_cards_split_identified_and_unmapped_and_map_per_kind() {
        let cards = [
            tmdb(7, MediaKind::Movie, None),
            BrowseTitle::Cinemeta(title(1)),
            tmdb(8, MediaKind::Series, None),
            tmdb(9, MediaKind::Movie, Some(id(2))),
            tmdb(7, MediaKind::Movie, None),
        ];
        let visible = VisibleCards::of(cards.iter());
        assert_eq!(
            visible.imdb,
            vec![(MediaKind::Movie, id(1)), (MediaKind::Movie, id(2))]
        );
        assert_eq!(
            visible.unmapped,
            vec![(MediaKind::Movie, 7), (MediaKind::Series, 8)]
        );
        assert_eq!(
            map_actions(&visible.unmapped),
            vec![
                MetadataAction::MapImdb {
                    kind: MediaKind::Movie,
                    tmdb: vec![7]
                },
                MetadataAction::MapImdb {
                    kind: MediaKind::Series,
                    tmdb: vec![8]
                },
            ]
        );
        assert!(map_actions(&[]).is_empty());
        assert!(VisibleCards::of([]).is_empty());
    }

    #[test]
    fn mapping_fills_only_the_same_title_and_never_overwrites() {
        let mapping = ImdbMapping {
            tmdb: 7,
            imdb: Some(id(3)),
            display: CatalogDisplay {
                imdb_rating: ImdbRating::new(8.4),
                tmdb_rating: ImdbRating::new(1.0),
                ..CatalogDisplay::default()
            },
        };
        let mut card = tmdb(7, MediaKind::Movie, None);
        if let BrowseTitle::Tmdb(t) = &mut card {
            t.display = std::sync::Arc::new(CatalogDisplay {
                tmdb_rating: ImdbRating::new(7.7),
                ..CatalogDisplay::default()
            });
        }
        let Some(BrowseTitle::Tmdb(mapped)) = map_card(&card, &mapping, MediaKind::Movie) else {
            panic!("mapped card");
        };
        assert_eq!(mapped.imdb, Some(id(3)));
        assert_eq!(mapped.display.imdb_rating, ImdbRating::new(8.4));
        // The card's own TMDB score stays.
        assert_eq!(mapped.display.tmdb_rating, ImdbRating::new(7.7));
        // Idempotent, and never another TMDB ID, kind or provider.
        assert!(map_card(&BrowseTitle::Tmdb(mapped), &mapping, MediaKind::Movie).is_none());
        assert!(map_card(&card, &mapping, MediaKind::Series).is_none());
        assert!(map_card(&tmdb(8, MediaKind::Movie, None), &mapping, MediaKind::Movie).is_none());
        assert!(map_card(&BrowseTitle::Cinemeta(title(3)), &mapping, MediaKind::Movie).is_none());
    }

    #[test]
    fn card_fill_only_adds_missing_fields() {
        let card = BrowseTitle::Cinemeta(title(1).with_display(CatalogDisplay {
            year: Some(1999),
            ..CatalogDisplay::default()
        }));
        let src = title(1).with_display(CatalogDisplay {
            year: Some(2001),
            runtime_minutes: Some(100),
            genres: vec!["Drama".into()],
            poster_url: Some("https://image.invalid/p.jpg".into()),
            ..CatalogDisplay::default()
        });
        let Some(BrowseTitle::Cinemeta(filled)) = fill_card(&card, &src) else {
            panic!("expected a filled card");
        };
        assert_eq!(filled.year(), Some(1999));
        assert_eq!(filled.runtime_minutes(), Some(100));
        assert_eq!(filled.genres(), ["Drama"]);
        assert_eq!(filled.poster_url(), Some("https://image.invalid/p.jpg"));
        // Idempotent: a second pass has nothing to add.
        assert!(fill_card(&BrowseTitle::Cinemeta(filled), &src).is_none());
    }
}

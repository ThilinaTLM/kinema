#![allow(
    clippy::unwrap_used,
    reason = "Tests fail immediately when fixture setup is invalid"
)]
use super::*;
use ::core::prelude::v1::test;
use kinema_core::catalog_normalized::CanonicalTitle;

fn id(number: i64) -> TitleId {
    TitleId::new(number).unwrap()
}
fn card(number: i64) -> BrowseTitle {
    BrowseTitle::Local(LocalBrowseTitle::new(CanonicalTitle {
        id: number,
        kind: MediaKind::Movie,
        identifiers: Vec::new(),
        fields: Default::default(),
        provenance: Vec::new(),
        ratings: Vec::new(),
        updated_at: 0,
    }))
}
fn row(shelf: Shelf, ids: &[i64]) -> ShelfView {
    ShelfView {
        shelf,
        total: ids.len(),
        titles: ids.iter().copied().map(card).collect(),
    }
}
fn shown(page: &MyKinema) -> Vec<(Shelf, usize, Vec<i64>)> {
    page.rows
        .iter()
        .map(|row| {
            let ids = row
                .titles
                .iter()
                .map(|title| match title {
                    BrowseTitle::Local(local) => local.title_id.get(),
                    _ => panic!("local title"),
                })
                .collect();
            (row.shelf, row.total, ids)
        })
        .collect()
}
fn collection(number: i64, name: &str) -> Collection {
    Collection {
        id: number,
        key: CollectionKey::Custom(CollectionId::new(number).unwrap()),
        name: Some(name.into()),
        created_at: 0,
        count: 0,
    }
}

#[test]
fn a_touched_page_moves_only_the_titles_the_user_acted_on() {
    let mut page = MyKinema::default();
    page.apply(
        vec![row(Shelf::Continue, &[1, 2]), row(Shelf::Watched, &[3])],
        Vec::new(),
    );
    page.touched = true;
    // Title 2 was hidden; meanwhile 4 arrived and the order changed.
    page.acted_on(id(2));
    page.apply(
        vec![row(Shelf::Continue, &[4, 1]), row(Shelf::Watched, &[3])],
        Vec::new(),
    );
    assert_eq!(
        shown(&page),
        [(Shelf::Continue, 2, vec![1]), (Shelf::Watched, 1, vec![3])]
    );
    // Undo puts it back where the page has it, also on a row that was gone.
    page.acted_on(id(2));
    page.apply(
        vec![row(Shelf::Continue, &[4, 2, 1]), row(Shelf::Watched, &[3])],
        Vec::new(),
    );
    assert_eq!(shown(&page)[0], (Shelf::Continue, 3, vec![1, 2]));
    page.acted_on(id(3));
    page.apply(
        vec![
            row(Shelf::Continue, &[4, 2, 1]),
            row(Shelf::Watchlist, &[3]),
        ],
        Vec::new(),
    );
    assert_eq!(shown(&page)[1], (Shelf::Watchlist, 1, vec![3]));
    // Playback in another window, or a new visit, shows the page as it is.
    page.fresh = true;
    page.apply(vec![row(Shelf::Continue, &[4, 2, 1])], Vec::new());
    assert_eq!(shown(&page), [(Shelf::Continue, 3, vec![4, 2, 1])]);
}

#[test]
fn an_untouched_page_follows_every_answer() {
    let mut page = MyKinema::default();
    page.apply(vec![row(Shelf::Continue, &[1])], Vec::new());
    page.apply(vec![row(Shelf::Continue, &[2, 1])], Vec::new());
    assert_eq!(shown(&page), [(Shelf::Continue, 2, vec![2, 1])]);
    page.apply(Vec::new(), Vec::new());
    assert!(page.rows.is_empty());
}

#[test]
fn collection_names_are_checked_before_they_are_sent() {
    let page = MyKinema {
        collections: vec![collection(3, "Horror"), collection(4, "Noir")],
        ..MyKinema::default()
    };
    let horror = CollectionId::new(3);
    assert!(page.name_problem(" ", None).is_some());
    assert!(page.name_problem("horror", None).is_some());
    assert!(page.name_problem("Favorites", None).is_some());
    assert!(page.name_problem("noir", horror).is_some());
    assert!(page.name_problem("HORROR", horror).is_none());
    assert!(page.name_problem("Westerns", None).is_none());
}

#[test]
fn a_new_collection_opens_once_it_is_listed() {
    let mut page = MyKinema::default();
    let id = CollectionId::new(3).unwrap();
    page.created(id);
    assert_eq!(page.take_created(), None);
    page.apply(Vec::new(), vec![collection(3, "Horror")]);
    assert_eq!(page.take_created(), Some(id));
    assert_eq!(page.take_created(), None);
}

#[cfg(feature = "ui-probe-test")]
fn continuing() -> ShelvesPage {
    let BrowseTitle::Local(title) = card(1) else {
        panic!("local title")
    };
    ShelvesPage {
        rows: vec![crate::catalog::library::ShelfRow {
            shelf: Shelf::Continue,
            total: 1,
            entries: vec![LibraryEntry {
                metadata: title.metadata,
                personal: PersonalTitle {
                    title_id: id(1),
                    kind: MediaKind::Movie,
                    collections: Vec::new(),
                    dismissed: false,
                    has_resume: true,
                    playback_progress: None,
                    movie_watch: None,
                    show_summary: None,
                },
                placement: Placement::default(),
            }],
        }],
        collections: Vec::new(),
    }
}

#[cfg(feature = "ui-probe-test")]
#[test]
fn the_landing_answer_is_used_once_and_never_moves_a_user_who_left() {
    let mut cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        let nothing = ShelvesPage {
            rows: Vec::new(),
            collections: Vec::new(),
        };
        for (answer, shown) in [
            (Ok(continuing()), true),
            (Ok(nothing), false),
            (Err("catalog unavailable".to_owned()), false),
        ] {
            let c = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
            c.update(cx, |c, cx| {
                c.my_kinema.landing = Landing::Asking;
                c.my_kinema.generation = 1;
                // An answer to an older question decides nothing.
                c.apply_shelves(0, Ok(continuing()), cx);
                assert!(c.landing());
                c.apply_shelves(1, answer, cx);
                assert!(!c.landing());
                assert_eq!(c.my_kinema_shown(), shown);
            });
        }
        let c = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
        c.update(cx, |c, cx| {
            c.my_kinema.landing = Landing::Asking;
            c.my_kinema.generation = 1;
            c.cancel_landing();
            c.apply_shelves(1, Ok(continuing()), cx);
            assert!(!c.my_kinema_shown());
            // The first page is chosen once per run.
            c.begin_landing(cx);
            assert!(!c.landing());
        });
    });
}

#[cfg(feature = "ui-probe-test")]
#[test]
fn focus_or_a_load_while_landing_never_leaves_browse_without_titles() {
    let mut cx = gpui::TestAppContext::single();
    let c = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
    c.update(&mut cx, |c, cx| {
        c.my_kinema.landing = Landing::Asking;
        c.browse_deferred = true;
        // The window gets focus before the first page is chosen.
        assert!(!c.revisit_browse(cx));
        assert!(c.browse_deferred);
        // Something else loaded Browse meanwhile; landing drops that request.
        c.browse_deferred = false;
        c.collection.begin(true);
        c.my_kinema.landing = Landing::Asking;
        c.tmdb_credential = Some(CredentialState::Present);
        c.land(true, cx);
        assert!(!c.collection.busy() && c.my_kinema_shown());
        c.close_my_kinema();
        assert!(c.revisit_browse(cx), "opening Browse loads it");
    });
}

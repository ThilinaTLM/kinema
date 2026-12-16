//! Offline v3 native design lab. No application services or legacy presentation.
use crate::{app_state::Resource, ui, ui::views::settings};
mod layout_scene;
mod motion_scene;
mod overlays_scene;
mod tokens_scene;

use std::{rc::Rc, sync::Arc};

use gpui::{prelude::*, *};

use crate::{
    ui::blocks::MediaHero,
    ui::blocks::ResourceView,
    ui::blocks::StateView,
    ui::blocks::ViewState,
    ui::blocks::poster_card::{CardOpened, MembershipRequested, PosterCard},
    ui::blocks::state_toggle::{StateToggle, ToggleKind, ToggleStatus},
    ui::blocks::toolbar::NotificationBell,
    ui::blocks::toolbar::{Toolbar, ToolbarChip, ToolbarGroup},
    ui::primitives::Badge,
    ui::primitives::BadgeTone,
    ui::primitives::Card,
    ui::primitives::Carousel,
    ui::primitives::ListRow,
    ui::primitives::Section,
    ui::primitives::Skeleton,
    ui::primitives::SkeletonText,
    ui::primitives::alert::{Alert, AlertTone},
    ui::primitives::button::{Button, ButtonSize, ButtonVariant},
    ui::primitives::choice_card::ChoiceTile,
    ui::primitives::icon::{Icon, IconName},
    ui::primitives::menu::{ContextMenuExt, Menu, MenuItem, Select},
    ui::primitives::popover::Popover,
    ui::primitives::progress::Progress,
    ui::primitives::scroll_area::ScrollArea,
    ui::primitives::search_field::SearchField,
    ui::primitives::segmented::Segmented,
    ui::primitives::sheet::Sheet,
    ui::primitives::switch::{Checkbox, Radio, Switch},
    ui::primitives::text_input::TextInput,
    ui::primitives::toast::Toast,
    ui::primitives::tooltip::tooltip,
    ui::theme::layout::controls::TOAST_WIDTH,
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{self, Mode, Palette, layout, size, space as s},
};

actions!(design_lab, [NextFocus, PreviousFocus]);

const SCENES: [&str; 64] = [
    "patterns",
    "patterns-states",
    "detail-live-tmdb-movie",
    "detail-live-tmdb-movie-streams",
    "detail-live-tmdb-series",
    "detail-live-tmdb-series-streams",
    "detail-live-no-art",
    "library-live",
    "library-live-filtered",
    "library-live-empty",
    // Library with a global notice and a personal confirmation as toasts.
    "library-live-toasts",
    "detail-live-local-movie",
    "detail-live-local-movie-unsaved",
    "detail-live-local-movie-failed",
    "detail-live-local-movie-resume",
    "detail-live-local-movie-resume-streams",
    "detail-live-local-movie-resume-clear",
    "detail-live-local-series",
    "detail-live-local-series-unsaved",
    "detail-live-local-series-resume",
    "detail-live-local-series-resume-streams",
    "detail-live-local-series-resume-clear",
    // Inline play panel under the hero: Resume preparing S1 E3.
    "detail-live-local-series-resume-playing",
    // Full MainWindow (floating header) on the detail route; `-scrolled`
    // wheel-scrolls the page to show the header scrim over long content.
    "detail-live-window-tmdb-movie",
    "detail-live-window-tmdb-movie-scrolled",
    "detail-live-window-tmdb-movie-streams",
    "detail-live-window-tmdb-series",
    "detail-live-window-tmdb-series-scrolled",
    "browse-live-pending",
    "detail-live-movie",
    "detail-live-series",
    "detail-live-series-streams",
    "play-live-preparing",
    "play-live-choose-file",
    "play-live-ready",
    "play-live-failure",
    "play-live-missing-creds",
    "transfers-live",
    "transfers-live-menu",
    "quit-live",
    "browse-live",
    "browse-live-tmdb",
    "browse-live-empty",
    "browse-live-failure",
    // Discover search grouped by kind: both groups, Series failed, Series loading.
    "browse-live-search",
    "browse-live-search-partial",
    "browse-live-search-loading",
    "components",
    "browse",
    "menus",
    "sheet",
    "sheet-ready",
    "detail",
    "series",
    "series-streams",
    "library",
    "states",
    "tokens",
    // Metrics of the active `--density` and controls sized by them.
    "density",
    "motion",
    // Size classes: the window class, and `adaptive` panes of fixed widths.
    "adaptive",
    // Layout primitives: Stack, Cluster, Split, ResponsiveGrid.
    "layout",
    // `overlay::Anchored` placements and an open popover / menu, presented for
    // the window (bottom sheets with `--density touch` at phone size).
    "overlays",
    "overlays-menu",
];

/// Entry point deliberately branches before any Kit initialization.
pub fn run_native() {
    let args: Vec<_> = std::env::args().collect();
    let scene = args
        .iter()
        .position(|a| a == "--scene")
        .map(|i| {
            args.get(i + 1)
                .filter(|s| SCENES.contains(&s.as_str()) || SETTINGS_SCENES.contains(&s.as_str()))
                .unwrap_or_else(|| panic!("--scene requires one of {}", SCENES.join(", ")))
                .clone()
        })
        .unwrap_or_else(|| "components".into());
    let light = args.iter().any(|a| a == "--light");
    let reduce = args.iter().any(|a| a == "--reduce-motion");
    // `--density pointer|touch|tv` picks the component metrics (default pointer).
    let density = args
        .iter()
        .position(|a| a == "--density")
        .map(|i| {
            args.get(i + 1)
                .and_then(|name| theme::Density::from_name(name))
                .unwrap_or_else(|| panic!("--density requires one of pointer, touch, tv"))
        })
        .unwrap_or_default();
    // `--size WxH` opens the lab window at that logical size (default 1280x800).
    let window_size = args
        .iter()
        .position(|a| a == "--size")
        .map(|i| {
            let value = args.get(i + 1).map(String::as_str).unwrap_or_default();
            value
                .split_once('x')
                .and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))
                .filter(|(w, h)| *w >= 320. && *h >= 240.)
                .unwrap_or_else(|| panic!("--size requires WxH, e.g. 1280x800"))
        })
        .unwrap_or((1280., 800.));
    gpui_platform::application()
        .with_assets(ui::primitives::assets::Assets)
        .run(move |cx| {
            ui::primitives::assets::init(cx);
            ui::primitives::text_input::bind_keys(cx);
            ui::primitives::menu::bind_keys(cx);
            crate::ui::views::main_window::bind_keys(cx);
            cx.bind_keys([
                KeyBinding::new("tab", NextFocus, Some("KinemaLab")),
                KeyBinding::new("shift-tab", PreviousFocus, Some("KinemaLab")),
            ]);
            theme::set_mode(if light { Mode::Light } else { Mode::Dark }, cx);
            theme::set_reduce_motion(reduce, cx);
            theme::set_density(density, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(0.), px(0.)),
                    size: size(px(window_size.0), px(window_size.1)),
                })),
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("Kinema Design Lab / {scene} — FIXTURE ONLY").into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            // P4: production Settings scenes (registration lives in the appended block).
            if SETTINGS_SCENES.contains(&scene.as_str()) {
                open_settings_fixture(&scene, options, light, reduce, cx);
                return;
            }
            if scene.contains("-live")
                && !scene.starts_with("browse-live")
                && !scene.starts_with("library-live")
            {
                cx.open_window(options, |window, cx| {
                    cx.new(|cx| ProductionScene::new(&scene, window, cx))
                })
                .unwrap_or_else(|error| panic!("production fixture window: {error}"));
            } else if scene.starts_with("library-live") {
                cx.open_window(options, |window, cx| {
                    cx.new(|cx| {
                        use crate::controllers::coordinator::{
                            AppCoordinator, BrowseTitle, LocalBrowseTitle,
                        };
                        use crate::ui::views::browse::LibraryFilters;
                        use kinema_core::{
                            MediaKind,
                            catalog_normalized::{CanonicalTitle, ExternalIdentifier, FieldValue},
                            library::{
                                LibraryKind, LibrarySort, ShowSummary, TitleId, WatchFilter,
                                WatchState,
                            },
                        };
                        let names = [
                            "North Harbor",
                            "The Quiet Orbit",
                            "Last Light",
                            "Signal",
                            "The Visitor",
                            "Winter Sea",
                            "A Place to Return",
                            "Far from Home",
                            "Another Shore",
                            "Northern Lights",
                            "The Quiet Archive",
                            "Zero Hour",
                        ];
                        let mut entries = Vec::new();
                        if scene != "library-live-empty" {
                            for (i, name) in names.iter().enumerate() {
                                let series = i % 3 == 0;
                                let id = 100 + i as i64;
                                let mut fields = std::collections::BTreeMap::new();
                                fields.insert("name".into(), FieldValue::Text((*name).into()));
                                fields.insert(
                                    if series {
                                        "first_air_year"
                                    } else {
                                        "release_year"
                                    }
                                    .into(),
                                    FieldValue::Integer(2018 + i as i64),
                                );
                                fields.insert(
                                    "genres_json".into(),
                                    FieldValue::Labels(vec!["Drama".into()]),
                                );
                                fields.insert(
                                    "poster_url".into(),
                                    FieldValue::Text(format!(
                                        "https://images.example.test/{id}.jpg"
                                    )),
                                );
                                if !series {
                                    fields
                                        .insert("runtime_minutes".into(), FieldValue::Integer(118));
                                }
                                let metadata = CanonicalTitle {
                                    id,
                                    kind: if series {
                                        MediaKind::Series
                                    } else {
                                        MediaKind::Movie
                                    },
                                    identifiers: vec![ExternalIdentifier {
                                        namespace: "imdb".into(),
                                        external_id: format!("tt{:07}", i + 1),
                                    }],
                                    fields,
                                    provenance: Vec::new(),
                                    ratings: Vec::new(),
                                    updated_at: 0,
                                };
                                let personal = crate::controllers::coordinator::PersonalTitle {
                                    title_id: TitleId::new(id)
                                        .unwrap_or_else(|| panic!("fixture id")),
                                    kind: metadata.kind,
                                    added_at: Some(1_700_000_000_000 + i as i64),
                                    has_resume: false,
                                    playback_progress: None,
                                    movie_watch: (!series).then_some(WatchState {
                                        watched: i % 2 == 0,
                                        updated_at: 1,
                                    }),
                                    show_summary: series.then_some(ShowSummary {
                                        watched: i % 2,
                                        total: 10,
                                        complete: i != 3,
                                    }),
                                };
                                entries.push((
                                    BrowseTitle::Local(LocalBrowseTitle::new(metadata)),
                                    personal,
                                ));
                            }
                        }
                        // Manual fixture rows only: keep exactly the entries a Library query for
                        // search "north" + Unwatched + Title A-Z would return. No SQL is run.
                        if scene == "library-live-filtered" {
                            entries.retain(|(title, personal)| {
                                title.name().to_lowercase().contains("north")
                                    && match (personal.movie_watch, personal.show_summary) {
                                        (Some(w), _) => !w.watched,
                                        (None, Some(s)) => {
                                            s.status() == Some(WatchFilter::Unwatched)
                                        }
                                        _ => false,
                                    }
                            });
                            entries.sort_by(|a, b| a.0.name().cmp(b.0.name()));
                        }
                        let filters = if scene == "library-live-filtered" {
                            LibraryFilters {
                                kind: LibraryKind::All,
                                status: WatchFilter::Unwatched,
                                sort: LibrarySort::Title,
                            }
                        } else {
                            LibraryFilters::default()
                        };
                        let coordinator = cx.new(|cx| {
                            let mut c = AppCoordinator::fixture(Vec::new(), None, cx);
                            for (i, (title, _)) in entries.iter().enumerate() {
                                if i % 7 != 6 {
                                    c.fixture_art.insert(title.key(), art(i, 240, 360));
                                }
                            }
                            if scene == "library-live-toasts" {
                                c.set_notice(
                                    crate::controllers::coordinator::NoticeTopic::Playback,
                                    "Embedded playback failed. Try another player in Settings.",
                                );
                                c.personal_notice = Some("North Harbor".into());
                                c.personal_notice_label = Some("Added to Library");
                            }
                            c
                        });
                        // Production MainWindow::new installs Settings; fixtures do it here.
                        settings::install(&coordinator, cx);
                        let main = crate::ui::views::main_window::MainWindow::with_coordinator(
                            coordinator,
                            window,
                            cx,
                        );
                        let search = if scene == "library-live-filtered" {
                            "north"
                        } else {
                            ""
                        };
                        let mut main = main;
                        main.show_library_fixture(entries, filters, search, window, cx);
                        main
                    })
                })
                .unwrap_or_else(|error| panic!("library-live window: {error}"));
            } else if scene.starts_with("browse-live") {
                cx.open_window(options, |window, cx| {
                    cx.new(|cx| {
                        let coordinator = cx.new(|cx| {
                            use crate::controllers::coordinator::{AppCoordinator, BrowseTitle};
                            use kinema_core::{
                                MediaKind,
                                catalog::{CatalogDisplay, CatalogTitle, ImdbId, ImdbRating},
                            };
                            let search = scene.starts_with("browse-live-search");
                            let titles = if scene == "browse-live"
                                || scene == "browse-live-tmdb"
                                || scene == "browse-live-pending"
                                || search
                            {
                                (0..if scene == "browse-live-pending" || search {
                                    12
                                } else {
                                    60
                                })
                                    .filter_map(|i| {
                                        let names = [
                                            "The Quiet Orbit",
                                            "North Harbor",
                                            "Last Light",
                                            "Signal",
                                            "The Visitor",
                                            "Winter Sea",
                                        ];
                                        let id = ImdbId::new(format!("tt{:07}", i + 1)).ok()?;
                                        let kind = if search && i % 3 == 2 {
                                            MediaKind::Series
                                        } else {
                                            MediaKind::Movie
                                        };
                                        let title = CatalogTitle::new(
                                            id,
                                            kind,
                                            format!("{} {}", names[i % 6], i + 1),
                                            Some(
                                                "A visitor uncovers a secret by the distant shore."
                                                    .into(),
                                            ),
                                        )
                                        .ok()?
                                        .with_display(CatalogDisplay {
                                            year: Some(2024),
                                            imdb_rating: if i % 6 == 1 {
                                                None
                                            } else {
                                                ImdbRating::new(if i % 6 == 5 { 0. } else { 8.1 })
                                            },
                                            runtime_minutes: Some(118),
                                            genres: vec!["Drama".into(), "Mystery".into()],
                                            ..Default::default()
                                        });
                                        Some(BrowseTitle::Cinemeta(title))
                                    })
                                    .collect()
                            } else {
                                Vec::new()
                            };
                            let error = (scene == "browse-live-failure").then(|| {
                                "Couldn't reach Cinemeta — timed out (offline fixture).".into()
                            });
                            let mut coordinator = AppCoordinator::fixture(titles, error, cx);
                            for (i, title) in coordinator.titles.iter().enumerate() {
                                if i % 9 != 8 {
                                    coordinator
                                        .fixture_art
                                        .insert(title.key(), art(i, 240, 360));
                                }
                            }
                            if scene == "browse-live-pending" {
                                coordinator.fixture_pending_append(cx);
                            }
                            if search {
                                coordinator.load(MediaKind::Movie, "i".into(), false, cx);
                            }
                            if scene == "browse-live-search-partial" {
                                coordinator.fixture_search_failed(
                                    MediaKind::Series,
                                    "Couldn't reach Cinemeta — timed out (offline fixture).",
                                );
                            }
                            if scene == "browse-live-search-loading" {
                                coordinator.fixture_search_pending(MediaKind::Series);
                            }
                            if scene == "browse-live-tmdb" {
                                // TMDB primary, so the header offers provider facets.
                                coordinator.settings = Some(crate::settings::Settings {
                                    metadata_priority: kinema_core::provider::ProviderPriority::new(
                                        [kinema_core::provider::ProviderId::Tmdb],
                                    ),
                                    ..Default::default()
                                });
                                coordinator.tmdb_credential =
                                    Some(crate::app::CredentialState::Present);
                            }
                            coordinator
                        });
                        settings::install(&coordinator, cx);
                        crate::ui::views::main_window::MainWindow::with_coordinator(
                            coordinator,
                            window,
                            cx,
                        )
                    })
                })
                .unwrap_or_else(|error| panic!("browse-live window: {error}"));
            } else {
                cx.open_window(options, |window, cx| {
                    cx.new(|cx| Lab::new(scene, window, cx))
                })
                .unwrap_or_else(|error| panic!("lab window: {error}"));
            }
            cx.activate(true);
        });
}

fn row() -> Div {
    div().flex().items_center().gap(s::S8)
}
fn col() -> Div {
    div().flex().flex_col().gap(s::S8)
}
/// `adaptive` scene: the window's size class, then panes of fixed widths
/// whose content is built by `adaptive` for the pane's own class (actions
/// stack when compact, sit in a row otherwise).
fn adaptive_scene(window: &Window, p: Palette, m: theme::Metrics) -> Div {
    let describe = |class: layout::SizeClass, size: Size<Pixels>| {
        let width = match class.width {
            layout::WidthClass::Compact => "Compact",
            layout::WidthClass::Medium => "Medium",
            layout::WidthClass::Expanded => "Expanded",
        };
        let height = if class.compact_height {
            " · compact height"
        } else {
            ""
        };
        format!(
            "{width}{height} · {:.0} × {:.0}",
            f32::from(size.width),
            f32::from(size.height)
        )
    };
    let viewport = window.viewport_size();
    let mut page = col()
        .px(m.page_inset.x)
        .py(m.page_inset.y)
        .gap(layout::GRID_GAP)
        .child(heading("Size classes · window and adaptive panes"))
        .child(div().text_color(p.ink_2).child(format!(
            "Window: {}",
            describe(layout::window_class(window), viewport)
        )));
    for (i, width) in [360., 720., 960.].into_iter().enumerate() {
        page = page.child(
            div()
                .w(px(width))
                .h(px(140.))
                .bg(p.surface_1)
                .border_1()
                .border_color(p.separator)
                .rounded(theme::radius::POSTER)
                .child(ui::primitives::adaptive(move |container, _, _| {
                    let actions = div()
                        .flex()
                        .gap(s::S8)
                        .when(container.class.is_compact(), |el| el.flex_col())
                        .child(Button::new(("adaptive-primary", i), "Primary action"))
                        .child(
                            Button::new(("adaptive-secondary", i), "Secondary action")
                                .variant(ButtonVariant::Secondary),
                        );
                    col()
                        .size_full()
                        .p(s::S12)
                        .child(
                            div()
                                .text(TextRole::BodySm)
                                .text_color(p.ink_2)
                                .child(describe(container.class, container.size)),
                        )
                        .child(actions)
                })),
        );
    }
    page
}

fn heading(label: &'static str) -> Div {
    div()
        .text(TextRole::Title)
        .weight(Weight::Semibold)
        .child(label)
}
fn action(label: &'static str, checked: bool) -> MenuItem {
    MenuItem::Action {
        label: label.into(),
        shortcut: None,
        icon: None,
        disabled_reason: None,
        checked,
        handler: Rc::new(|_, _| {}),
    }
}
fn card_menu() -> Vec<MenuItem> {
    vec![
        action("Open details", false),
        action("Find streams", false),
        MenuItem::Separator,
        action("Copy title", false),
        action("Copy IMDb ID", false),
        action("Open on IMDb", false),
        action("Refresh metadata", false),
    ]
}

/// Generated once, outside rendering. The pixels are the only raw colors in this lab.
fn art(index: usize, width: u32, height: u32) -> Arc<RenderImage> {
    let colors = [
        [27, 73, 102],
        [101, 43, 64],
        [32, 96, 85],
        [106, 74, 34],
        [62, 47, 113],
        [40, 77, 110],
    ];
    let c = colors[index % colors.len()];
    let pixels = image::RgbaImage::from_fn(width, height, |x, y| {
        let glow = ((1. - (x as f32 / width as f32 - 0.5).abs() * 2.) * 55.) as u8;
        let stripe = if ((x + y / 2 + index as u32 * 17) / 45).is_multiple_of(2) {
            22
        } else {
            0
        };
        image::Rgba([
            c[0] + glow,
            c[1] + stripe,
            c[2] + (y * 30 / height) as u8,
            255,
        ])
    });
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

/// The Browse poster grid at the Medium poster size.
fn grid(width: f32, inset: Pixels) -> (usize, f32) {
    crate::ui::views::browse::columns(width, 172., inset)
}

fn action_column(window: &Window) -> Pixels {
    if window.viewport_size().width < px(1100.) {
        px(340.)
    } else {
        size::ACTION_COLUMN
    }
}
fn selected_row(el: Stateful<Div>, palette: Palette) -> Stateful<Div> {
    el.bg(palette.accent_wash).child(
        div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(s::S2)
            .bg(palette.accent),
    )
}
const EPISODES: [(&str, &str, &str); 8] = [
    ("Arrival", "48 min", "2024-03-02"),
    ("The Signal", "51 min", "2024-03-09"),
    ("Low Tide", "49 min", "2024-03-16"),
    ("Breakwater", "46 min", "2024-03-23"),
    ("The Visitor", "52 min", "2024-03-30"),
    ("Open Water", "48 min", "2024-04-06"),
    ("The Archive", "54 min", "2024-04-13"),
    ("Homecoming", "57 min", "2024-04-20"),
];

struct Lab {
    scene: String,
    inputs: Vec<Entity<TextInput>>,
    search: Entity<SearchField>,
    select: Entity<Select<usize>>,
    cards: Vec<Entity<PosterCard>>,
    backdrop: Arc<RenderImage>,
    /// Second fixture backdrop for the hero crossfade specimen.
    backdrop_alt: Arc<RenderImage>,
    backdrop_swapped: bool,
    poster: Arc<RenderImage>,
    /// Pre-rendered pattern-carousel artwork (never generated during render).
    thumbs: Vec<Arc<RenderImage>>,
    sheet: bool,
    selected_file: Option<usize>,
    player: Entity<Select<usize>>,
    season: Entity<Select<usize>>,
    selected_episode: usize,
    provenance_open: bool,
    kind: usize,
    movie_saved: bool,
    movie_watched: bool,
    show_saved: bool,
    episode_watched: [bool; 8],
    checked: bool,
    scroll: ScrollHandle,
    motion: Option<Entity<motion_scene::MotionScene>>,
    overlays: Option<Entity<overlays_scene::OverlayScene>>,
    context: Option<Entity<Menu>>,
    _startup: Option<Task<()>>,
    focus: FocusHandle,
}
impl Lab {
    fn new(scene: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let inputs = (0..5)
            .map(|i| {
                cx.new(|cx| {
                    let mut input = TextInput::new(window, cx);
                    input.set_placeholder("Placeholder…", cx);
                    input.set_label(format!("Fixture input {i}"), cx);
                    if i != 0 {
                        input.set_text(
                            if i == 4 {
                                "fixture-secret"
                            } else {
                                "North Harbor"
                            },
                            cx,
                        );
                    }
                    input.set_invalid(i == 2, cx);
                    input.set_disabled(i == 3, cx);
                    input.set_secret(i == 4, cx);
                    input
                })
            })
            .collect();
        let search = cx.new(|cx| {
            let mut field = SearchField::new(window, cx).toolbar_style();
            field.set_placeholder("Search movies and series…", cx);
            field
        });
        let select = cx.new(|cx| {
            Select::new(
                0,
                vec![
                    (0, "Popular".into()),
                    (1, "Top rated".into()),
                    (2, "Recently added".into()),
                ],
                cx,
            )
        });
        let player = cx.new(|cx| {
            Select::new(
                0,
                vec![(0, "Player: mpv".into()), (1, "Player: VLC".into())],
                cx,
            )
        });
        let season = cx.new(|cx| {
            Select::new(
                1,
                vec![
                    (1, "Season 1".into()),
                    (2, "Season 2".into()),
                    (3, "Season 3".into()),
                ],
                cx,
            )
        });
        let in_library = scene.starts_with("library");
        if in_library {
            search.update(cx, |field, cx| {
                field.set_placeholder("Search library\u{2026}", cx)
            });
        }
        let titles = [
            "North Harbor",
            "The Last Observatory",
            "Across the Blue Hour",
            "Signal from Tomorrow",
            "Northern Lights",
            "Zero Is a Real Rating",
            "A Place to Return",
            "The Quiet Archive",
            "The Quiet Orbit",
            "Far from Home",
            "Winter Signal",
            "Another Shore",
        ];
        let cards: Vec<_> = titles
            .into_iter()
            .enumerate()
            .map(|(i, title)| {
                cx.new(|cx| {
                    let mut card = PosterCard::new(i, title, window, cx);
                    card.set_art((i != 8).then(|| art(i, 240, 360)));
                    card.set_rating(match i {
                        1 | 8 => None,
                        5 => Some(0.),
                        _ => Some(8.1 - (i % 4) as f32 * 0.3),
                    });
                    card.year = "2024".into();
                    card.series = i.is_multiple_of(3);
                    card.facts = if card.series {
                        "2024 · 3 seasons"
                    } else {
                        "2024 · 118 min"
                    }
                    .into();
                    card.genres = "Drama · Mystery".into();
                    card.synopsis = "A visitor uncovers a secret by the distant shore.".into();
                    card.menu = card_menu();
                    card.membership = match (in_library, i % 6) {
                        (true, 4) => ToggleStatus::Known {
                            on: true,
                            pending: true,
                        },
                        (true, _) => ToggleStatus::Known {
                            on: true,
                            pending: false,
                        },
                        (false, 0 | 3) => ToggleStatus::Known {
                            on: false,
                            pending: false,
                        },
                        (false, 1) => ToggleStatus::Known {
                            on: true,
                            pending: false,
                        },
                        (false, 2) => ToggleStatus::Loading,
                        (false, 4) => ToggleStatus::Failed,
                        (false, _) => ToggleStatus::Known {
                            on: false,
                            pending: true,
                        },
                    };
                    card
                })
            })
            .collect();
        for card in &cards {
            // Fixture-only: the lab applies the desired value locally; production
            // hosts must wait for a committed coordinator outcome.
            cx.subscribe(card, |_, card, event: &MembershipRequested, cx| {
                let on = event.0;
                card.update(cx, |card, cx| {
                    card.membership = ToggleStatus::Known { on, pending: false };
                    cx.notify();
                });
            })
            .detach();
            cx.subscribe(card, |this, _, _: &CardOpened, cx| {
                this.scene = "detail".into();
                cx.notify();
            })
            .detach();
        }
        let context = (scene == "menus").then(|| cx.new(|cx| Menu::new(card_menu(), window, cx)));
        let startup = if scene == "menus" {
            let select = select.clone();
            Some(cx.spawn_in(window, async move |_, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                let _ = cx.update(|window, cx| {
                    select.focus_handle(cx).focus(window, cx);
                    window.dispatch_keystroke(
                        Keystroke::parse("enter")
                            .unwrap_or_else(|error| panic!("fixture key: {error}")),
                        cx,
                    );
                });
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(50))
                    .await;
                let _ = cx.update(|window, cx| {
                    select.focus_handle(cx).focus(window, cx);
                    window.focus_next(cx);
                    window.dispatch_keystroke(
                        Keystroke::parse("enter")
                            .unwrap_or_else(|error| panic!("fixture key: {error}")),
                        cx,
                    );
                });
            }))
        } else {
            None
        };
        let motion =
            (scene == "motion").then(|| cx.new(|cx| motion_scene::MotionScene::new(window, cx)));
        let overlays = scene.starts_with("overlays").then(|| {
            let menu = scene == "overlays-menu";
            cx.new(|cx| overlays_scene::OverlayScene::new(menu, window, cx))
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            focus,
            _startup: startup,
            sheet: matches!(scene.as_str(), "sheet" | "sheet-ready"),
            selected_file: (scene == "sheet-ready").then_some(0),
            player,
            season,
            selected_episode: 1,
            provenance_open: false,
            scene,
            inputs,
            search,
            select,
            cards,
            backdrop: art(2, 960, 540),
            backdrop_alt: art(4, 960, 540),
            backdrop_swapped: false,
            poster: art(0, 240, 360),
            thumbs: (0..6).map(|i| art(i, 112, 168)).collect(),
            kind: 0,
            movie_saved: false,
            movie_watched: true,
            show_saved: true,
            episode_watched: [true, true, false, false, true, false, false, false],
            checked: true,
            scroll: ScrollHandle::new(),
            motion,
            overlays,
            context,
        }
    }
    /// Same primitives as the production header, in flow for lab scenes.
    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let library = self.scene.starts_with("library");
        let weak = cx.entity().downgrade();
        let scope = Popover::new("lab-scope")
            .trigger_with(move |open| {
                ToolbarChip::new(
                    if library {
                        IconName::Library
                    } else {
                        IconName::Compass
                    },
                    if library { "Library" } else { "Discover" },
                )
                .open(open)
            })
            .content_with(move |handle, _, _| {
                let tile = move |to_library: bool| {
                    let weak = weak.clone();
                    let handle = handle.clone();
                    ChoiceTile::new(
                        ("lab-scope", usize::from(to_library)),
                        if to_library {
                            IconName::Library
                        } else {
                            IconName::Compass
                        },
                        if to_library { "Library" } else { "Discover" },
                        if to_library {
                            "Titles you saved, with watch progress."
                        } else {
                            "Popular titles and catalogues from your provider."
                        },
                    )
                    .selected(library == to_library)
                    .on_click(move |_, window, cx| {
                        handle.dismiss(window, cx);
                        let _ = weak.update(cx, |this, cx| {
                            this.scene = if to_library { "library" } else { "browse" }.into();
                            let placeholder = if to_library {
                                "Search your Library\u{2026}"
                            } else {
                                "Search movies\u{2026}"
                            };
                            this.search
                                .update(cx, |field, cx| field.set_placeholder(placeholder, cx));
                            cx.notify();
                        });
                    })
                };
                div().flex().gap(s::S8).child(tile(false)).child(tile(true))
            });
        let kind = if library {
            Segmented::new(
                "library-kind",
                [
                    (0, "All".into()),
                    (1, "Movies".into()),
                    (2, "Series".into()),
                ],
                self.kind,
            )
            .icons([IconName::Layers, IconName::Film, IconName::Tv])
        } else {
            Segmented::new(
                "kind",
                [(0, "Movies".into()), (1, "Series".into())],
                self.kind.min(1),
            )
            .icons([IconName::Film, IconName::Tv])
        }
        .toolbar()
        .on_change(cx.listener(|this, value, _, cx| {
            this.kind = *value;
            cx.notify();
        }));
        div()
            .relative()
            .flex_none()
            .h(theme::metrics(cx).toolbar_height())
            .child(
                Toolbar::new()
                    .leading(scope)
                    .leading(kind)
                    .center(self.search.clone())
                    .trailing(
                        ToolbarChip::new(IconName::Filters, "Filters").count(usize::from(library)),
                    )
                    .trailing(
                        ToolbarGroup::new()
                            .child(
                                Button::icon_button("transfers", IconName::Transfers, "Transfers")
                                    .badge(2),
                            )
                            .divider()
                            .child(Button::icon_button(
                                "settings",
                                IconName::Settings,
                                "Settings",
                            ))
                            .child(Button::icon_button(
                                "overflow",
                                IconName::MoreHorizontal,
                                "More",
                            )),
                    ),
            )
    }
    fn browse(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let m = theme::metrics(cx);
        let (columns, width) = grid(f32::from(window.viewport_size().width), m.page_inset.x);
        let mut rows = col()
            .gap(layout::GRID_GAP)
            .px(m.page_inset.x)
            .py(m.page_inset.y);
        for chunk in self.cards.chunks(columns) {
            for card in chunk {
                card.update(cx, |card, _| card.width = width);
            }
            rows = rows.child(
                row()
                    .items_start()
                    .gap(layout::GRID_GAP)
                    .children(chunk.iter().cloned()),
            );
        }
        col()
            .gap_0()
            .size_full()
            .child(self.toolbar(cx))
            .child(ScrollArea::new("grid", self.scroll.clone()).child(rows))
    }
    fn play_sheet(&self, cx: &mut Context<Self>) -> Sheet {
        let p = *theme::palette(cx);
        let weak = cx.entity().downgrade();
        let mut files = col().gap_0();
        for (i, (name, size)) in [
            ("Quiet.Orbit.2024.mkv", "4.2 GiB"),
            ("Extras/Interview.mkv", "0.4 GiB"),
        ]
        .into_iter()
        .enumerate()
        {
            let select = cx.entity().downgrade();
            files = files.child(
                row()
                    .id(("file-choice", i))
                    .w_full()
                    .h(theme::metrics(cx).row_tall)
                    .justify_between()
                    .border_b_1()
                    .border_color(p.separator)
                    .child(
                        Radio::new(("file-radio", i), name, self.selected_file == Some(i))
                            .on_select(move |_, cx| {
                                let _ = select.update(cx, |this, cx| {
                                    this.selected_file = Some(i);
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .mono()
                            .text_color(p.ink_2)
                            .child(size),
                    ),
            );
        }
        Sheet::new("play-sheet", "Play · The Quiet Orbit")
            .body(
                col()
                    .gap(s::S20)
                    .child(
                        col()
                            .gap(s::S4)
                            .child(
                                div()
                                    .text(TextRole::BodySm)
                                    .mono()
                                    .child("Quiet.Orbit.2024.1080p.WEB-DL"),
                            )
                            .child(
                                row()
                                    .child(Badge::quality("1080P"))
                                    .child(Badge::quality("HDR"))
                                    .child(
                                        div()
                                            .text(TextRole::BodySm)
                                            .text_color(p.ink_2)
                                            .child("via Real-Debrid · fixture"),
                                    ),
                            ),
                    )
                    .child(
                        row()
                            .gap(s::S8)
                            .text_color(p.ok)
                            .child(
                                div()
                                    .text(TextRole::Body)
                                    .weight(Weight::Semibold)
                                    .child("① Prepared"),
                            )
                            .child(Icon::new(IconName::Check).color(p.ok)),
                    )
                    .child(
                        col()
                            .gap(s::S8)
                            .child(heading("② Choose a file"))
                            .child(files),
                    )
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_3)
                            .child("Fixture only · no player will be started"),
                    ),
            )
            .footer(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().w(px(144.)).child(self.player.clone())),
            )
            .footer(
                Button::new("cancel", "Cancel")
                    .size(ButtonSize::Md)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sheet = false;
                        cx.notify();
                    })),
            )
            .footer(
                Button::new("play", "Play")
                    .icon(IconName::Play)
                    .size(ButtonSize::Md)
                    .variant(ButtonVariant::Primary)
                    .disabled(self.selected_file.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sheet = false;
                        cx.notify();
                    })),
            )
            .on_dismiss(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.sheet = false;
                    cx.notify();
                });
            })
    }
    /// The active density's metrics, every density's values side by side, and
    /// the controls they size. Compare with `--density pointer|touch|tv`.
    fn density(&self, cx: &mut Context<Self>) -> Div {
        use crate::ui::theme::{ControlSize, Density, Metrics};
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let cell = |text: String, w: Pixels| div().w(w).tabular().child(text);
        let column = s::S48 * 2.;
        let mut table = col().gap(s::S4).text(TextRole::BodySm).child(
            row()
                .text_color(p.ink_2)
                .child(cell("metric".into(), column))
                .children(Density::ALL.map(|d| cell(d.name().into(), column))),
        );
        type Row = (&'static str, fn(&Metrics) -> String);
        let rows: [Row; 16] = [
            ("control Sm", |m| {
                format!("{}", f32::from(m.control(ControlSize::Sm)))
            }),
            ("control Md", |m| {
                format!("{}", f32::from(m.control(ControlSize::Md)))
            }),
            ("row", |m| format!("{}", f32::from(m.row))),
            ("row_tall", |m| format!("{}", f32::from(m.row_tall))),
            ("chip", |m| format!("{}", f32::from(m.chip))),
            ("icon / icon_sm", |m| {
                format!("{} / {}", f32::from(m.icon), f32::from(m.icon_sm))
            }),
            ("icon_weight", |m| format!("{:?}", m.icon_weight)),
            ("icon_target", |m| format!("{}", f32::from(m.icon_target))),
            ("min_target", |m| format!("{}", f32::from(m.min_target))),
            ("page_inset x / y", |m| {
                format!(
                    "{} / {}",
                    f32::from(m.page_inset.x),
                    f32::from(m.page_inset.y)
                )
            }),
            ("toolbar_height", |m| {
                format!("{}", f32::from(m.toolbar_height()))
            }),
            ("page_top", |m| format!("{}", f32::from(m.page_top()))),
            ("focus_ring", |m| format!("{}", f32::from(m.focus_ring))),
            ("type_step", |m| m.type_step.to_string()),
            ("Body size / line", |m| {
                let spec = m.text(TextRole::Body);
                format!("{} / {}", f32::from(spec.size), f32::from(spec.line_height))
            }),
            ("Title size / line", |m| {
                let spec = m.text(TextRole::Title);
                format!("{} / {}", f32::from(spec.size), f32::from(spec.line_height))
            }),
        ];
        for (name, read) in rows {
            table = table.child(
                row()
                    .child(cell(name.into(), column).text_color(p.ink_2))
                    .children(Density::ALL.map(|d| {
                        let text = read(&Metrics::for_density(d));
                        if d == m.density {
                            cell(text, column).weight(Weight::Semibold)
                        } else {
                            cell(text, column)
                        }
                    })),
            );
        }
        let header = div().relative().flex_none().h(m.toolbar_height()).child(
            Toolbar::new()
                .leading(ToolbarChip::new(IconName::Filters, "Filters").count(2))
                .leading(
                    Segmented::new("den-kind", [(0, "Movies".into()), (1, "Series".into())], 0)
                        .toolbar(),
                )
                .center(self.search.clone())
                .trailing(
                    ToolbarGroup::new()
                        .child(Button::icon_button(
                            "den-transfers",
                            IconName::Transfers,
                            "Transfers",
                        ))
                        .divider()
                        .child(Button::icon_button(
                            "den-settings",
                            IconName::Settings,
                            "Settings",
                        )),
                ),
        );
        let glyphs = [
            IconName::Play,
            IconName::Search,
            IconName::Bookmark,
            IconName::Settings,
            IconName::Bell,
            IconName::Download,
        ];
        let type_and_icons = col()
            .gap(s::S8)
            .child(heading("Type and icons at this density"))
            .child(
                row()
                    .gap(s::S16)
                    .children(glyphs.map(|name| Icon::new(name).color(p.ink_1)))
                    .child(
                        div()
                            .text_at(TextRole::Caption, &m)
                            .text_color(p.ink_3)
                            .child(format!("{} px · {:?}", f32::from(m.icon), m.icon_weight)),
                    ),
            )
            .child(
                div()
                    .text_at(TextRole::Title, &m)
                    .text_color(p.ink_1)
                    .child("Episode 3 · Low Tide"),
            )
            .child(
                div()
                    .text_at(TextRole::Body, &m)
                    .text_color(p.ink_2)
                    .child("A visitor uncovers a secret by the distant shore."),
            );
        let controls = col()
            .gap(s::S12)
            .child(type_and_icons)
            .child(heading("Controls"))
            .child(
                row()
                    .child(Button::new("den-sm", "Small").size(ButtonSize::Sm))
                    .child(
                        Button::new("den-md", "Medium")
                            .size(ButtonSize::Md)
                            .variant(ButtonVariant::Primary)
                            .icon(IconName::Play),
                    )
                    .child(Button::icon_button(
                        "den-icon",
                        IconName::Info,
                        "Information",
                    ))
                    .child(Segmented::new(
                        "den-view",
                        [(0, "Grid".into()), (1, "List".into())],
                        1,
                    )),
            )
            .child(
                row()
                    .child(
                        div()
                            .w(m.control(ControlSize::Md) * 6.)
                            .child(self.select.clone()),
                    )
                    .child(
                        div()
                            .w(m.control(ControlSize::Md) * 6.)
                            .child(self.inputs[1].clone()),
                    ),
            )
            .child(
                row()
                    .gap(s::S16)
                    .child(Switch::new("den-switch", "Switch", true))
                    .child(Checkbox::new("den-check", "Checkbox", true))
                    .child(Radio::new("den-radio", "Radio", true)),
            )
            .child(
                row()
                    .child(Badge::rating(Some(8.1)))
                    .child(Badge::series())
                    .child(Badge::new("Ready").tone(BadgeTone::Success)),
            )
            .child(
                Card::new()
                    .raised(true)
                    .py(s::S4)
                    .child(ListRow::new("den-row", "One-line row").on_click(|_, _, _| {}))
                    .child(
                        ListRow::new("den-row-tall", "Two-line row")
                            .subtitle("Subtitle line")
                            .on_click(|_, _, _| {}),
                    ),
            );
        col().child(header).child(
            col()
                .gap(layout::GRID_GAP)
                .px(m.page_inset.x)
                .py(m.page_inset.y)
                .child(
                    div()
                        .text(TextRole::Headline)
                        .weight(Weight::Semibold)
                        .child(format!("Density · {}", m.density.name())),
                )
                .child(
                    row()
                        .items_start()
                        .gap(s::S48)
                        .child(controls)
                        .child(col().child(heading("Metrics (px)")).child(table)),
                ),
        )
    }

    fn components(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let weak = cx.entity().downgrade();
        let mut buttons = col().child(heading("Buttons · rest / disabled / busy"));
        for (i, (name, variant)) in [
            ("Primary", ButtonVariant::Primary),
            ("Secondary", ButtonVariant::Secondary),
            ("Ghost", ButtonVariant::Ghost),
            ("Destructive", ButtonVariant::Destructive),
        ]
        .into_iter()
        .enumerate()
        {
            buttons = buttons.child(
                row()
                    .child(Button::new(("rest", i), name).variant(variant))
                    .child(
                        Button::new(("disabled", i), name)
                            .variant(variant)
                            .disabled(true),
                    )
                    .child(Button::new(("busy", i), name).variant(variant).busy(true)),
            );
        }
        let controls = col()
            .child(buttons)
            .child(
                row()
                    .child(Button::icon_button("icon", IconName::Play, "Play"))
                    .child(Button::icon_button("badge", IconName::Transfers, "Transfers").badge(2))
                    .child(
                        Button::icon_button(
                            "icon-disabled",
                            IconName::Settings,
                            "Settings unavailable",
                        )
                        .disabled(true),
                    )
                    .child(
                        Button::icon_button("icon-busy", IconName::Refresh, "Refreshing")
                            .busy(true),
                    )
                    .child(
                        Button::icon_button("icon-toggled", IconName::Info, "Information")
                            .selected(true)
                            .toggled(true),
                    ),
            )
            .child(
                Segmented::new(
                    "specimen-kind",
                    [(0, "Movies".into()), (1, "Series".into())],
                    self.kind,
                )
                .on_change(cx.listener(|this, value, _, cx| {
                    this.kind = *value;
                    cx.notify();
                })),
            )
            .child(
                row()
                    .child(
                        Switch::new("switch", "Live search", self.checked).on_change(
                            move |value, _, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.checked = value;
                                    cx.notify();
                                });
                            },
                        ),
                    )
                    .child(Checkbox::new("checkbox", "Remember", true)),
            )
            .child(
                row()
                    .child(Switch::new("switch-off", "Off", false))
                    .child(Checkbox::new("check-disabled", "Disabled", true).disabled(true)),
            )
            .child(heading("Chips · unknown rating is absent"))
            .child(
                row()
                    .child(Badge::rating(Some(8.1)))
                    .child(Badge::rating(Some(0.)))
                    .child(Badge::rating(None))
                    .child(Badge::series())
                    .child(Badge::quality("2160P"))
                    .child(Badge::quality("HDR")),
            )
            .child(
                row().children(
                    [
                        (BadgeTone::Neutral, "Info"),
                        (BadgeTone::Success, "Ready"),
                        (BadgeTone::Warning, "Stale"),
                        (BadgeTone::Destructive, "Failed"),
                    ]
                    .into_iter()
                    .map(|(tone, text)| Badge::new(text).tone(tone)),
                ),
            )
            .child(heading("Progress · 42% / indeterminate"))
            .child(Progress::new("determinate", 0.42))
            .child(Progress::indeterminate("indeterminate"))
            .child(
                row()
                    .child(
                        Button::new("open-sheet", "Open Play sheet").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.selected_file = None;
                                this.sheet = true;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        Popover::new("specimen-popover")
                            .trigger(Button::new("popover-button", "Transfers"))
                            .content(
                                col()
                                    .child(heading("Transfers"))
                                    .child("Nothing playing or downloading")
                                    .child("Cache 8.1 of 20 GiB"),
                            ),
                    ),
            )
            .child(
                row()
                    .child(
                        div()
                            .id("context-target")
                            .p(s::S8)
                            .bg(p.surface_3)
                            .child("Right-click / Shift+F10")
                            .context_menu("specimen-context", |_, _| card_menu()),
                    )
                    .child(
                        div()
                            .id("tooltip-target")
                            .child("Hover for tooltip")
                            .tooltip(tooltip("Bundled Mona Sans · native GPUI tooltip")),
                    ),
            );
        let mut editors = col().child(heading("TextInput · editable states"));
        for (i, label) in [
            "Empty / placeholder",
            "Filled",
            "Invalid",
            "Disabled",
            "Secret",
        ]
        .into_iter()
        .enumerate()
        {
            editors = editors.child(
                col()
                    .gap(s::S2)
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_2)
                            .child(label),
                    )
                    .child(self.inputs[i].clone()),
            );
        }
        editors = editors
            .child(heading("SearchField / Select"))
            .child(self.search.clone())
            .child(self.select.clone())
            .child(heading("Notices"));
        for (kind, label) in [
            (AlertTone::Info, "Fixture information"),
            (AlertTone::Success, "Ready to launch"),
            (AlertTone::Warning, "Saved results · refresh failed"),
            (AlertTone::Error, "Couldn't reach provider"),
            (AlertTone::Empty, "No matching titles"),
        ] {
            editors = editors.child(Alert::new(kind, label));
        }
        editors = editors.child(heading("Toasts"));
        for (i, (kind, title, body, action)) in [
            (
                AlertTone::Success,
                "Added to Library",
                Some("Dune: Part Two"),
                None,
            ),
            (
                AlertTone::Info,
                "Removed from Library",
                Some("Dune"),
                Some("Undo"),
            ),
            (
                AlertTone::Warning,
                "Showing previous results",
                Some("TMDB request timed out."),
                Some("Retry"),
            ),
            (
                AlertTone::Error,
                "Cleanup failed",
                Some("Application service unavailable or busy. Retry."),
                None,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let mut toast = Toast::new(("lab-toast", i), kind, title).on_close(|_, _, _| {});
            if let Some(body) = body {
                toast = toast.body(body);
            }
            if let Some(action) = action {
                toast = toast.action(Button::new(("lab-toast-action", i), action));
            }
            editors = editors.child(div().w(TOAST_WIDTH).child(toast));
        }
        editors = editors.child(heading("Notification bell")).child(
            div()
                .flex()
                .gap(s::S8)
                .child(NotificationBell::new(0, false))
                .child(NotificationBell::new(3, false))
                .child(NotificationBell::new(12, true)),
        );
        let mut typography = col().child(heading("Type scale"));
        typography = typography
            .child(
                div()
                    .text(TextRole::Display)
                    .weight(Weight::Bold)
                    .child("DISPLAY · Quiet Orbit"),
            )
            .child(
                div()
                    .text(TextRole::Headline)
                    .weight(Weight::Semibold)
                    .child("TITLE · Play"),
            )
            .child(
                div()
                    .text(TextRole::Title)
                    .weight(Weight::Semibold)
                    .child("HEADING · North Harbor"),
            )
            .child(div().text(TextRole::Body).child("BODY · A distant shore"))
            .child(
                div()
                    .text(TextRole::Body)
                    .weight(Weight::Semibold)
                    .child("BODY STRONG · Open"),
            )
            .child(div().text(TextRole::BodySm).child("SMALL · 2024 · 118 min"))
            .child(
                div()
                    .text(TextRole::Caption)
                    .weight(Weight::Semibold)
                    .child("CAPTION · 2160P"),
            )
            .child(
                div()
                    .text(TextRole::BodySm)
                    .mono()
                    .child("MONO · release.1080p.mkv"),
            );
        col()
            .p(s::S20)
            .gap(s::S16)
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text(TextRole::Headline)
                            .weight(Weight::Semibold)
                            .child("Kinema / native design lab"),
                    )
                    .child("v3 · fixture only · no services"),
            )
            .child(
                row()
                    .items_start()
                    .gap(s::S24)
                    .child(div().flex_1().min_w_0().child(controls))
                    .child(div().flex_1().min_w_0().child(editors))
                    .child(div().flex_1().min_w_0().child(typography)),
            )
            .child(self.patterns(window, cx))
    }
    fn menus(&self, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        col()
            .p(s::S32)
            .gap(s::S24)
            .child(heading("Open overlays · native Menu specimens"))
            .child(
                "Context and checked-select menus are mounted independently for pixel inspection.",
            )
            .child(
                row()
                    .items_start()
                    .gap(s::S48)
                    .child(
                        col()
                            .w(px(280.))
                            .child(heading("Poster context menu"))
                            .children(self.context.clone()),
                    )
                    .child(
                        col()
                            .w(px(240.))
                            .child(heading("Collection select menu"))
                            .child(self.select.clone()),
                    )
                    .child(
                        col()
                            .w(size::POPOVER_WIDTH)
                            .child(heading("Transfers popover"))
                            .child(
                                Popover::new("interactive-popover")
                                    .trigger(Button::new("toggle-transfers", "Transfers"))
                                    .content(
                                        col()
                                            .w(px(352.))
                                            .bg(p.surface_2)
                                            .child(heading("Transfers"))
                                            .child("North Harbor · S01E02")
                                            .child("Downloading 1.4 / 4.2 GiB · serving")
                                            .child(Progress::new("transfer-progress", 0.33))
                                            .child("Launch requested in mpv")
                                            .child("Cache 8.1 of 20 GiB"),
                                    ),
                            ),
                    ),
            )
    }
    fn provenance_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        // This local ghost button keeps artwork ink dark-palette in Light too.
        // The shared Button currently only exposes theme/chrome ink.
        let dark = Palette::dark();
        div()
            .id("provenance")
            .role(Role::Button)
            .aria_label("Details & provenance")
            .focusable()
            .tab_stop(true)
            .flex()
            .items_center()
            .h(theme::metrics(cx).control(theme::ControlSize::Sm))
            .px(s::S12)
            .gap(s::S6)
            .text(TextRole::Body)
            .weight(Weight::Semibold)
            .border(theme::metrics(cx).focus_ring)
            .border_color(dark.canvas.opacity(0.))
            .text_color(dark.ink_2)
            .cursor_pointer()
            .hover(move |el| el.bg(dark.surface_4))
            .focus_visible(move |el| el.border_color(dark.accent_text))
            .child(Icon::new(IconName::ChevronDown).color(dark.ink_2))
            .child("Details & provenance")
            .on_click(cx.listener(|this, _, _, cx| {
                this.provenance_open = !this.provenance_open;
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    this.provenance_open = !this.provenance_open;
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
    }

    fn hero_toggle(&self, kind: ToggleKind, series: bool, cx: &mut Context<Self>) -> StateToggle {
        let on = match (kind, series) {
            (ToggleKind::Membership, false) => self.movie_saved,
            (ToggleKind::Membership, true) => self.show_saved,
            (ToggleKind::Watched, _) => self.movie_watched,
        };
        let this = cx.entity();
        let id = if series { "series-hero" } else { "movie-hero" };
        StateToggle::new(
            (id, usize::from(kind == ToggleKind::Watched)),
            kind,
            ToggleStatus::Known { on, pending: false },
            if series {
                "North Harbor"
            } else {
                "The Quiet Orbit"
            },
        )
        .over_art(true)
        .on_change(move |wanted, _, cx| {
            this.update(cx, |lab, cx| {
                match (kind, series) {
                    (ToggleKind::Membership, false) => lab.movie_saved = wanted,
                    (ToggleKind::Membership, true) => lab.show_saved = wanted,
                    (ToggleKind::Watched, _) => lab.movie_watched = wanted,
                }
                cx.notify();
            })
        })
    }

    fn hero(&self, window: &Window, series: bool, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let dark = Palette::dark();
        let band_height = f32::from(window.viewport_size().height) * 0.60;
        let width = f32::from(window.viewport_size().width) - f32::from(action_column(window));
        let synopsis = if series {
            "A visitor arrives in a remote harbor town, where a mysterious signal brings a long-buried secret back to shore. An entirely synthetic series for this fixture."
        } else {
            "A drifting station's last engineer follows a mysterious signal across the silent ocean of space. A synthetic story, made only for this design fixture."
        };
        let title = if series {
            "North Harbor"
        } else {
            "The Quiet Orbit"
        };
        let band = div()
            .relative()
            .w_full()
            .h(px(band_height))
            .flex_none()
            .overflow_hidden()
            .child(
                img(self.backdrop.clone())
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(width * 9. / 16.))
                    .object_fit(ObjectFit::Cover),
            )
            // These are functional scrims across the artwork, not a text-bearing box.
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(dark.scrim, 0.),
                linear_color_stop(dark.scrim.opacity(0.), 0.65),
            )))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(relative(0.40))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(p.canvas.opacity(0.), 0.),
                        linear_color_stop(p.canvas, 1.),
                    )),
            )
            .child(
                row()
                    .absolute()
                    .left(s::S32)
                    .right(s::S32)
                    .bottom(s::S32)
                    .items_start()
                    .gap(s::S32)
                    .child(
                        img(self.poster.clone())
                            .w(px(220.))
                            .h(px(330.))
                            .flex_none()
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(640.))
                            .gap(s::S8)
                            .text_color(dark.ink_1)
                            .child(
                                div()
                                    .text(TextRole::Display)
                                    .weight(Weight::Bold)
                                    .child(title),
                            )
                            .child(div().text(TextRole::BodySm).text_color(dark.ink_2).child(
                                if series {
                                    "2024 · 3 seasons · Drama · Mystery"
                                } else {
                                    "2024 · 118 min · Drama · Sci-fi"
                                },
                            ))
                            .child(
                                row().child(Badge::rating(Some(8.1)).over_art(true)).child(
                                    div()
                                        .text(TextRole::BodySm)
                                        .text_color(dark.ink_3)
                                        .child("IMDb"),
                                ),
                            )
                            .child(
                                div()
                                    .text(TextRole::BodyLg)
                                    .w_full()
                                    .max_w(px(640.))
                                    .line_clamp(4)
                                    .overflow_hidden()
                                    .child(synopsis),
                            )
                            .child(
                                row()
                                    .child(self.provenance_button(cx))
                                    .child(self.hero_toggle(ToggleKind::Membership, series, cx))
                                    .when(!series, |el| {
                                        el.child(self.hero_toggle(ToggleKind::Watched, series, cx))
                                    }),
                            ),
                    ),
            );
        col().flex_1().h_full().min_w_0().gap_0().child(band).child(
            row()
                .px(s::S32)
                .py(s::S20)
                .gap(s::S32)
                .items_start()
                .children(
                    [
                        ("Director", "Lena Vale"),
                        (
                            "Released",
                            if series {
                                "2 March 2024"
                            } else {
                                "11 October 2024"
                            },
                        ),
                        ("Country", "Canada"),
                    ]
                    .into_iter()
                    .map(|(label, value)| {
                        col()
                            .gap(s::S4)
                            .child(
                                div()
                                    .text(TextRole::BodySm)
                                    .text_color(p.ink_3)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text(TextRole::BodySm)
                                    .text_color(p.ink_2)
                                    .child(value),
                            )
                    }),
                ),
        ).when(self.provenance_open, |el| el.child(div().px(s::S32).text(TextRole::BodySm).text_color(p.ink_3).child("Metadata: offline fixture · IMDb rating fixture 8.1 · no provider contacted")))
    }

    fn streams(&self, window: &Window, series: bool, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let mut streams = col()
            .gap_0()
            .w(action_column(window))
            .h_full()
            .flex_none()
            .bg(p.surface_1)
            .border_l_1()
            .border_color(p.separator);
        if series {
            streams = streams.child(
                row()
                    .px(s::S12)
                    .h(s::S48)
                    .child(
                        Button::icon_button(
                            "episode-back",
                            IconName::ArrowLeft,
                            "Back to episodes",
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.scene = "series".into();
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .text(TextRole::Body)
                            .weight(Weight::Semibold)
                            .child(format!(
                                "S01E{:02} · {}",
                                self.selected_episode + 1,
                                EPISODES[self.selected_episode].0
                            )),
                    ),
            );
        }
        streams = streams
            .child(
                row()
                    .p(s::S16)
                    .justify_between()
                    .child(heading("Streams"))
                    .child("Torrentio ▾"),
            )
            .child(div().px(s::S16).pb(s::S16).child(Segmented::new(
                "quality",
                [
                    (0, "All".into()),
                    (1, "4K".into()),
                    (2, "1080p".into()),
                    (3, "720p".into()),
                ],
                0,
            )));
        for (i, quality) in ["2160P", "1080P", "720P", "1080P"].into_iter().enumerate() {
            let release = if series {
                format!(
                    "North.Harbor.S01E{:02}.{quality}.WEB-DL.mkv",
                    self.selected_episode + 1
                )
            } else {
                format!("Quiet.Orbit.2024.{quality}.WEB-DL.mkv")
            };
            streams = streams.child(
                col()
                    .id(("stream", i))
                    .relative()
                    .h(theme::metrics(cx).row_tall)
                    .gap(s::S4)
                    .px(s::S12)
                    .py(s::S8)
                    .border_b_1()
                    .border_color(p.separator)
                    .when(i == 1, |el| selected_row(el, p))
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .mono()
                            .text_ellipsis()
                            .child(release.clone())
                            .id(("release", i))
                            .tooltip(tooltip(release)),
                    )
                    .child(
                        row()
                            .child(Badge::quality(quality))
                            .when(i == 0, |el| el.child(Badge::quality("HDR")))
                            .child(div().text(TextRole::BodySm).child(if i == 0 {
                                "18.2 GiB"
                            } else {
                                "4.2 GiB"
                            }))
                            .child(
                                div()
                                    .text(TextRole::BodySm)
                                    .text_color(p.ink_2)
                                    .child("412 seeds"),
                            ),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected_file = None;
                        this.sheet = true;
                        cx.notify();
                    })),
            );
        }
        streams
    }

    fn episodes(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let mut column = col()
            .gap_0()
            .w(action_column(window))
            .h_full()
            .flex_none()
            .bg(p.surface_1)
            .border_l_1()
            .border_color(p.separator)
            .child(
                row()
                    .p(s::S16)
                    .justify_between()
                    .child(self.season.clone())
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_3)
                            .child("8 episodes"),
                    ),
            );
        for (i, (title, runtime, date)) in EPISODES.into_iter().enumerate() {
            column = column.child(
                row()
                    .id(("episode", i))
                    .relative()
                    .h(theme::metrics(cx).row_tall)
                    .px(s::S16)
                    .gap(s::S12)
                    .border_b_1()
                    .border_color(p.separator)
                    .cursor_pointer()
                    .when(i == self.selected_episode, |el| selected_row(el, p))
                    .hover(move |el| el.bg(p.surface_4))
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .mono()
                            .text_color(p.ink_3)
                            .child(format!("{:02}", i + 1)),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(s::S4)
                            .child(
                                row()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text(TextRole::Body)
                                            .weight(Weight::Semibold)
                                            .child(title),
                                    )
                                    .child(
                                        row()
                                            .child(
                                                div()
                                                    .text(TextRole::BodySm)
                                                    .text_color(p.ink_2)
                                                    .child(runtime),
                                            )
                                            .child({
                                                let this = cx.entity();
                                                StateToggle::new(
                                                    ("episode-watched", i),
                                                    ToggleKind::Watched,
                                                    ToggleStatus::Known {
                                                        on: self.episode_watched[i],
                                                        pending: false,
                                                    },
                                                    format!("episode {}", i + 1),
                                                )
                                                .on_change(move |wanted, _, cx| {
                                                    this.update(cx, |lab, cx| {
                                                        lab.episode_watched[i] = wanted;
                                                        cx.notify();
                                                    })
                                                })
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text(TextRole::BodySm)
                                    .text_color(p.ink_3)
                                    .child(format!("Aired {date}")),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_episode = i;
                        this.scene = "series-streams".into();
                        cx.notify();
                    })),
            );
        }
        column
    }

    fn detail(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let series = self.scene.starts_with("series");
        let title = if series {
            "North Harbor"
        } else {
            "The Quiet Orbit"
        };
        let column = if self.scene == "series" {
            self.episodes(window, cx)
        } else {
            self.streams(window, series, cx)
        };
        col()
            .size_full()
            .gap_0()
            .child(
                row()
                    .h(theme::metrics(cx).toolbar_height())
                    .flex_none()
                    .px(s::S20)
                    .bg(p.surface_1)
                    .child(
                        Button::icon_button("back", IconName::ArrowLeft, "Back").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.scene = "browse".into();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(title)
                    .child(div().flex_1())
                    .child(
                        Button::icon_button("detail-transfers", IconName::Transfers, "Transfers")
                            .badge(2),
                    )
                    .child(Button::icon_button(
                        "detail-settings",
                        IconName::Settings,
                        "Settings",
                    )),
            )
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .gap_0()
                    .child(self.hero(window, series, cx))
                    .child(column),
            )
    }

    fn states(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let width = (f32::from(window.viewport_size().width)
            - 2. * f32::from(m.page_inset.x)
            - f32::from(layout::GRID_GAP))
            / 2.;
        let height = (f32::from(window.viewport_size().height - m.toolbar_height())
            - 2. * f32::from(m.page_inset.y)
            - 2. * f32::from(layout::GRID_GAP))
            / 3.;
        let fixtures = [
            ("Loading · first page", None, "", "", ""),
            (
                "Empty · successful query",
                Some(IconName::Search),
                "No titles match “harbor”.",
                "Try another title or clear the search.",
                "Clear search",
            ),
            (
                "Failure · no cached results",
                Some(IconName::Warning),
                "Couldn't reach Cinemeta — timed out.",
                "Service failure is not an empty collection.",
                "Retry",
            ),
            (
                "Missing credentials",
                Some(IconName::Key),
                "TMDB needs an API token.",
                "Add a token in Settings → Accounts.",
                "Open Settings",
            ),
            (
                "Secure storage failure",
                Some(IconName::Error),
                "Secure storage unavailable.",
                "The OS credential service could not be reached.",
                "Retry",
            ),
            ("Stale · loaded titles stay visible", None, "", "", ""),
        ];
        let mut specimens = col()
            .px(m.page_inset.x)
            .py(m.page_inset.y)
            .gap(layout::GRID_GAP);
        for (row_index, pair) in fixtures.chunks(2).enumerate() {
            let mut cells = row().items_start().gap(layout::GRID_GAP);
            for (j, &(label, icon, title, body, action_label)) in pair.iter().enumerate() {
                let index = row_index * 2 + j;
                let mut cell = col()
                    .w(px(width))
                    .h(px(height))
                    .gap(s::S12)
                    .p(s::S16)
                    .bg(p.surface_1)
                    .border_1()
                    .border_color(p.separator)
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_3)
                            .child(label),
                    );
                if let Some(icon) = icon {
                    let ink = match icon {
                        IconName::Warning => p.warn,
                        IconName::Error => p.err,
                        _ => p.ink_2,
                    };
                    cell = cell.child(
                        col()
                            .flex_1()
                            .w_full()
                            .items_center()
                            .justify_center()
                            .gap(s::S8)
                            .child(Icon::new(icon).color(ink))
                            .child(
                                div()
                                    .text(TextRole::Title)
                                    .weight(Weight::Semibold)
                                    .text_center()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text(TextRole::BodySm)
                                    .text_color(p.ink_2)
                                    .text_center()
                                    .child(body),
                            )
                            .child(Button::new(("state-action", index), action_label)),
                    );
                } else if index == 0 {
                    cell = cell.child(
                        row()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap(s::S12)
                            .children((0..3).map(|_| {
                                div()
                                    .w(px(84.))
                                    .h(px(126.))
                                    .bg(p.surface_3)
                                    .border_1()
                                    .border_color(p.separator)
                            })),
                    );
                } else {
                    cell = cell
                        .child(
                            Toast::new("stale-toast", AlertTone::Warning, "Showing saved results")
                                .body("The refresh failed.")
                                .action(Button::new("stale-retry", "Retry")),
                        )
                        .child(
                            row()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .gap(s::S12)
                                .children((0..3).map(|_| {
                                    img(self.poster.clone())
                                        .w(px(64.))
                                        .h(px(96.))
                                        .object_fit(ObjectFit::Cover)
                                })),
                        );
                }
                cells = cells.child(cell.id(("state", index)));
            }
            specimens = specimens.child(cells);
        }
        col().size_full().gap_0().child(self.toolbar(cx)).child(
            div()
                .id("states-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(col().child(specimens).child(self.pattern_states(cx))),
        )
    }

    /// Skeleton, badge, row, card, carousel and hero specimens (pattern layer).
    fn patterns(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let label =
            |text: &'static str| div().text(TextRole::BodySm).text_color(p.ink_3).child(text);
        let tones = [
            ("Neutral", BadgeTone::Neutral),
            ("Primary", BadgeTone::Primary),
            ("Success", BadgeTone::Success),
            ("Warning", BadgeTone::Warning),
            ("Destructive", BadgeTone::Destructive),
            ("OnArt", BadgeTone::OnArt),
        ];
        let badges = col()
            .child(label("Badge · tones"))
            .child(
                row().flex_wrap().children(
                    tones
                        .iter()
                        .map(|&(name, tone)| Badge::new(name).tone(tone)),
                ),
            )
            .child(
                row().flex_wrap().children([
                    Badge::new("4k").tone(BadgeTone::Primary).uppercase(true),
                    Badge::new("hdr10").strong(true).uppercase(true),
                    Badge::new("Dolby Vision").strong(true),
                    Badge::new("HEVC").uppercase(true),
                    Badge::new("Cached")
                        .tone(BadgeTone::Success)
                        .icon(IconName::Check),
                    Badge::new("Low seeds")
                        .tone(BadgeTone::Warning)
                        .icon(IconName::Warning),
                ]),
            );
        let skeletons = col()
            .child(label(
                "Skeleton · block / line / circle / text (static when reduced)",
            ))
            .child(
                row()
                    .items_start()
                    .gap(s::S12)
                    .child(Skeleton::block().w(px(84.)).h(px(126.)))
                    .child(Skeleton::circle())
                    .child(
                        col()
                            .flex_1()
                            .child(Skeleton::line().w(relative(0.5)))
                            .child(SkeletonText::new(3)),
                    ),
            );
        let rows = col()
            .child(label("ListRow · rest / two-line / selected / focusable"))
            .child(
                Card::new()
                    .raised(true)
                    .py(s::S4)
                    .child(ListRow::new("pat-row-1", "Arrival").on_click(|_, _, _| {}))
                    .child(
                        ListRow::new("pat-row-2", "The Signal")
                            .subtitle("51 min · 2024-03-09")
                            .leading(
                                img(self.poster.clone())
                                    .w(s::S32)
                                    .h(s::S32)
                                    .rounded(theme::radius::CONTROL)
                                    .object_fit(ObjectFit::Cover),
                            )
                            .trailing(Badge::new("1080p").uppercase(true))
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        ListRow::new("pat-row-3", "Low Tide")
                            .subtitle("49 min · selected")
                            .selected(true)
                            .on_click(|_, _, _| {}),
                    )
                    .child(ListRow::new("pat-row-4", "Breakwater (not interactive)")),
            );
        let cards = col()
            .child(label("Card · flat / raised / hover lift"))
            .child(
                row()
                    .items_start()
                    .child(Card::new().w(px(120.)).h(px(72.)).p(s::S12).child("Flat"))
                    .child(
                        Card::new()
                            .raised(true)
                            .w(px(120.))
                            .h(px(72.))
                            .p(s::S12)
                            .child("Raised"),
                    )
                    .child(
                        Card::interactive("pat-card-lift", "Lift")
                            .raised(true)
                            .hover_lift(true)
                            .on_click(|_, _, _| {})
                            .w(px(120.))
                            .h(px(72.))
                            .p(s::S12)
                            .child("Lift"),
                    ),
            );
        let hero = MediaHero::new("pat-hero", "North Harbor")
            .backdrop(Some(if self.backdrop_swapped {
                self.backdrop_alt.clone()
            } else {
                self.backdrop.clone()
            }))
            .poster(
                img(self.poster.clone())
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .metas([
                Badge::rating(Some(8.1)).over_art(true).into_any_element(),
                div().child("2024").into_any_element(),
                div().child("118 min").into_any_element(),
            ])
            .meta_badge(Badge::new("4k").tone(BadgeTone::Primary).uppercase(true))
            .meta_badge(Badge::new("hdr10").strong(true).uppercase(true))
            .overview(
                "A visitor uncovers a secret by the distant shore, and the harbor town that \
                 has kept it for generations is not ready to let it go. Across one long \
                 winter, old debts, borrowed names and a missing lighthouse keeper pull the \
                 stranger deeper into a story that was never meant to be told.",
            )
            .primary(
                Button::new("pat-play", "Play")
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Play)
                    .over_art(true),
            )
            .secondary(Button::new("pat-trailer", "Trailer").over_art(true))
            .title_action(
                Button::icon_button("pat-copy", IconName::Copy, "Copy title").over_art(true),
            )
            .secondary(
                Button::icon_button("pat-refresh", IconName::Refresh, "Refresh").over_art(true),
            )
            .secondary(
                Button::icon_button("pat-imdb", IconName::ExternalLink, "Open on IMDb")
                    .over_art(true),
            );
        let _ = window;
        col()
            .gap(s::S16)
            .child(hero)
            .child(
                row().px(s::S20).child(
                    Button::new("pat-swap-backdrop", "Swap hero backdrop (crossfade)").on_click(
                        cx.listener(|this, _, _, cx| {
                            this.backdrop_swapped = !this.backdrop_swapped;
                            cx.notify();
                        }),
                    ),
                ),
            )
            .child(
                col()
                    .px(s::S20)
                    .gap(s::S16)
                    .child(
                        row()
                            .items_start()
                            .gap(s::S24)
                            .child(div().flex_1().min_w_0().child(badges.gap(s::S8)))
                            .child(div().flex_1().min_w_0().child(skeletons)),
                    )
                    .child(
                        row()
                            .items_start()
                            .gap(s::S24)
                            .child(div().flex_1().min_w_0().child(rows))
                            .child(div().flex_1().min_w_0().child(cards)),
                    )
                    .child(
                        Section::new("Section")
                            .count(10)
                            .trailing(Button::new("pat-section-action", "Sort").variant(ButtonVariant::Ghost))
                            .child(div().text(TextRole::Body).text_color(p.ink_2).child(
                                "Body content sits below a heading row with count and trailing action.",
                            )),
                    ),
            )
            .child(self.pattern_carousel())
    }

    fn pattern_carousel(&self) -> Carousel {
        Carousel::new("pat-carousel")
            .title("More like this")
            .count(10)
            .trailing(Button::new("pat-see-all", "See all").variant(ButtonVariant::Ghost))
            .items((0..10).map(|i| {
                Card::new().w(px(112.)).h(px(168.)).child(
                    img(self.thumbs[i % self.thumbs.len()].clone())
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            }))
    }

    /// Loading, error, empty, refreshing and stale-failure specimens driven by
    /// real `Resource` values through `ResourceView`, plus an enum-driven `StateView`.
    fn pattern_states(&self, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let titles = || {
            vec![
                "North Harbor",
                "The Last Observatory",
                "Across the Blue Hour",
            ]
        };
        let mut loading = Resource::<Vec<&'static str>>::default();
        loading.begin(true);
        let mut error = Resource::<Vec<&'static str>>::default();
        let g = error.begin(true);
        error.failed(g, "Couldn't reach Cinemeta — timed out.");
        let mut empty = Resource::<Vec<&'static str>>::default();
        let g = empty.begin(true);
        empty.fetched(g, Vec::new(), 1);
        let mut refreshing = Resource::<Vec<&'static str>>::default();
        let g = refreshing.begin(true);
        refreshing.fetched(g, titles(), 1);
        refreshing.begin(false);
        let mut stale = Resource::<Vec<&'static str>>::default();
        let g = stale.begin(true);
        stale.fetched(g, titles(), 1);
        let g = stale.begin(false);
        stale.failed(g, "Cinemeta returned 503.");

        let skeleton = || {
            col().p(s::S8).gap(s::S8).child(SkeletonText::new(3)).child(
                row()
                    .child(Skeleton::block().w(px(60.)).h(px(90.)))
                    .child(Skeleton::block().w(px(60.)).h(px(90.))),
            )
        };
        let list = |items: &Vec<&'static str>| {
            let mut rows = col().gap_0().py(s::S4);
            for (i, title) in items.iter().enumerate() {
                rows = rows.child(
                    ListRow::new(("pat-state-row", i), *title)
                        .subtitle("2024 · 118 min")
                        .on_click(|_, _, _| {}),
                );
            }
            rows.into_any_element()
        };
        let retry = |_: &mut Window, _: &mut App| {};
        let cell = |name: &'static str, body: AnyElement| {
            col()
                .flex_1()
                .min_w_0()
                .p(s::S12)
                .gap(s::S8)
                .bg(p.surface_1)
                .border_1()
                .border_color(p.separator)
                .rounded(theme::radius::POSTER)
                .child(div().text(TextRole::BodySm).text_color(p.ink_3).child(name))
                .child(body)
        };
        let view = |id: &'static str, resource: &Resource<Vec<&'static str>>| {
            ResourceView::new(id, resource)
                .skeleton(skeleton())
                .empty_when(|v| v.is_empty())
                .empty(
                    IconName::Search,
                    "No titles match “harbor”.",
                    Some("Try another title or clear the search.".into()),
                )
                .on_retry(retry)
                .content(|v| list(v))
                .into_any_element()
        };
        col()
            .px(theme::metrics(cx).page_inset.x)
            .py(theme::metrics(cx).page_inset.y)
            .gap(layout::GRID_GAP)
            .child(
                div()
                    .text(TextRole::Title)
                    .weight(Weight::Semibold)
                    .child("Pattern states · ResourceView / StateView"),
            )
            .child(
                row()
                    .items_start()
                    .gap(layout::GRID_GAP)
                    .child(cell("Loading · skeleton", view("pat-rv-loading", &loading)))
                    .child(cell("Error · Retry", view("pat-rv-error", &error)))
                    .child(cell("Empty · successful", view("pat-rv-empty", &empty))),
            )
            .child(
                row()
                    .items_start()
                    .gap(layout::GRID_GAP)
                    .child(cell(
                        "Refreshing · stale stays",
                        view("pat-rv-refresh", &refreshing),
                    ))
                    .child(cell("Stale · refresh failed", view("pat-rv-stale", &stale)))
                    .child(cell(
                        "StateView · enum-driven",
                        StateView::new("pat-sv-empty", ViewState::Empty)
                            .empty(IconName::Film, "Nothing queued.", None)
                            .into_any_element(),
                    )),
            )
    }
}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let content = match self.scene.as_str() {
            "browse" | "library" | "sheet" | "sheet-ready" => {
                self.browse(window, cx).into_any_element()
            }
            "menus" => self.menus(cx).into_any_element(),
            "detail" | "series" | "series-streams" => self.detail(window, cx).into_any_element(),
            "states" => self.states(window, cx).into_any_element(),
            "adaptive" => ScrollArea::new("adaptive-scroll", self.scroll.clone())
                .child(adaptive_scene(window, p, theme::metrics(cx)))
                .into_any_element(),
            "tokens" => ScrollArea::new("tokens-scroll", self.scroll.clone())
                .child(tokens_scene::render(p, theme::theme(cx).mode))
                .into_any_element(),
            "density" => ScrollArea::new("density-scroll", self.scroll.clone())
                .child(self.density(cx))
                .into_any_element(),
            "layout" => ScrollArea::new("layout-scroll", self.scroll.clone())
                .child(layout_scene::render(p))
                .into_any_element(),
            "motion" => match &self.motion {
                Some(motion) => ScrollArea::new("motion-scroll", self.scroll.clone())
                    .child(motion.clone())
                    .into_any_element(),
                None => div().into_any_element(),
            },
            "overlays" | "overlays-menu" => match &self.overlays {
                Some(overlays) => overlays.clone().into_any_element(),
                None => div().into_any_element(),
            },
            "patterns" => ScrollArea::new("patterns-scroll", self.scroll.clone())
                .child(self.patterns(window, cx))
                .into_any_element(),
            "patterns-states" => ScrollArea::new("patterns-scroll", self.scroll.clone())
                .child(
                    col()
                        .child(self.pattern_carousel())
                        .child(self.pattern_states(cx)),
                )
                .into_any_element(),
            _ => ScrollArea::new("components-scroll", self.scroll.clone())
                .child(self.components(window, cx))
                .into_any_element(),
        };
        div()
            .id("lab-root")
            .key_context("KinemaLab")
            .track_focus(&self.focus)
            .on_action(|_: &NextFocus, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousFocus, window, cx| window.focus_prev(cx))
            .size_full()
            .relative()
            .bg(p.canvas)
            .text_color(p.ink_1)
            .text(TextRole::Body)
            .child(content)
            .when(self.sheet, |el| el.child(self.play_sheet(cx)))
    }
}

// ── P4 Settings: append-only production fixture scene registrations ──────────
const SETTINGS_SCENES: [&str; 17] = [
    // First-run welcome sheet over a plain canvas, one scene per step.
    "welcome-metadata",
    "welcome-debrid",
    "welcome-playback",
    "welcome-playback-missing",
    "welcome-storage",
    "welcome-keyring-unavailable",
    "settings-general",
    "settings-accounts-no-token",
    "settings-accounts",
    "settings-accounts-no-subtitle-key",
    "settings-accounts-login-entry",
    "settings-playback",
    "settings-playback-subtitles",
    "settings-keyboard-mouse",
    "settings-storage",
    "settings-appearance",
    "settings-about",
];
fn open_settings_fixture(
    scene: &str,
    mut options: WindowOptions,
    light: bool,
    reduce: bool,
    cx: &mut App,
) {
    use crate::{
        controllers::coordinator::AppCoordinator,
        settings::{MotionChoice, Settings, ThemeChoice},
    };
    use settings::{Section, SettingsWindow};
    let section = match scene {
        "settings-accounts"
        | "settings-accounts-no-token"
        | "settings-accounts-no-subtitle-key"
        | "settings-accounts-login-entry" => Section::Accounts,
        "settings-playback" | "settings-playback-subtitles" => Section::Playback,
        "settings-keyboard-mouse" => Section::KeyboardMouse,
        "settings-storage" => Section::Storage,
        "settings-appearance" => Section::Appearance,
        "settings-about" => Section::About,
        _ => Section::General,
    };
    options.window_bounds = Some(WindowBounds::Windowed(Bounds {
        origin: point(px(0.), px(0.)),
        // The Accounts page is taller than the default capture.
        size: size(
            px(860.),
            px(if section == Section::Accounts {
                900.
            } else {
                600.
            }),
        ),
    }));
    if scene.starts_with("welcome-") {
        options.window_bounds = Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(1100.), px(760.)),
        }));
    }
    if let Err(error) = cx.open_window(options, |window, cx| {
        let coordinator = cx.new(|cx| {
            let mut state = AppCoordinator::fixture(Vec::new(), None, cx);
            state.settings = Some(Settings {
                theme: if light {
                    ThemeChoice::Light
                } else {
                    ThemeChoice::Dark
                },
                reduce_motion: if reduce {
                    MotionChoice::Always
                } else {
                    MotionChoice::System
                },
                metadata_priority: kinema_core::provider::ProviderPriority::new(
                    if scene == "settings-accounts-no-token" {
                        [kinema_core::provider::ProviderId::Tmdb]
                    } else {
                        [kinema_core::provider::ProviderId::Cinemeta]
                    },
                ),
                subtitle_languages: if scene == "settings-playback-subtitles" {
                    kinema_core::subtitle_languages::SubtitleLanguages::new(["en", "pt", "es"])
                        .unwrap_or_default()
                } else {
                    Default::default()
                },
                ..Default::default()
            });
            state.usage = Some(crate::media::UsageSnapshot {
                reserved_bytes: 8 * 1024 * 1024 * 1024,
                downloaded_bytes: 6 * 1024 * 1024 * 1024,
                limit_bytes: 20 * 1024 * 1024 * 1024,
            });
            state
        });
        if let Some(step) = scene.strip_prefix("welcome-") {
            use settings::WelcomeStep;
            let step = match step {
                "debrid" | "keyring-unavailable" => WelcomeStep::Debrid,
                "playback" | "playback-missing" => WelcomeStep::Playback,
                "storage" => WelcomeStep::Storage,
                _ => WelcomeStep::Metadata,
            };
            let missing = scene == "welcome-playback-missing";
            let keyring = scene == "welcome-keyring-unavailable";
            let welcome = cx.new(|cx| {
                let mut view = SettingsWindow::welcome_fixture(coordinator, step, window, cx);
                if missing {
                    view.fixture_environment(Err(kinema_mpv::PlaybackFailure::LibmpvUnavailable));
                }
                if keyring {
                    view.fixture_keyring_unavailable();
                }
                view
            });
            return cx.new(|_| LabHost(welcome.into()));
        }
        let no_token = scene == "settings-accounts-no-token";
        let no_subtitle_key = scene == "settings-accounts-no-subtitle-key";
        let view = cx.new(|cx| {
            let mut view = SettingsWindow::fixture(coordinator, section, window, cx);
            if no_token {
                view.fixture_tmdb_missing();
            }
            if no_subtitle_key {
                view.fixture_opensubtitles_missing();
            }
            if scene == "settings-accounts-login-entry" {
                view.fixture_login_entry(cx);
            }
            view
        });
        cx.new(|_| LabHost(view.into()))
    }) {
        eprintln!("Could not open production settings fixture: {error}");
        cx.quit();
    }
}
/// Lab canvas for Settings fixtures; behind the welcome sheet it stands in for the main window.
struct LabHost(AnyView);
impl Render for LabHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        div()
            .size_full()
            .relative()
            .bg(p.canvas)
            .text_color(p.ink_1)
            .font_family(ui::theme::typography::UI_FAMILY)
            .text(TextRole::Body)
            .child(self.0.clone())
    }
}
// ── End P4 Settings registrations ───────────────────────────────────────────

/// Offline fixture host: mounts production entities with no workers or services.
struct ProductionScene {
    content: AnyView,
    coordinator: Entity<crate::controllers::coordinator::AppCoordinator>,
    quit: bool,
    transfers: bool,
    _startup: Option<Task<()>>,
    focus: FocusHandle,
}
impl ProductionScene {
    fn new(scene: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        use crate::controllers::{
            coordinator::{AppCoordinator, BrowseTitle},
            play_session::PlaySession,
        };
        use crate::ui::views::{detail::Detail, transfers::Transfers};
        use kinema_core::{
            MediaKind,
            catalog::{CatalogDisplay, CatalogTitle, ImdbId, ImdbRating},
        };
        let series = scene.contains("series");
        let title=BrowseTitle::Cinemeta(CatalogTitle::new(ImdbId::new("tt1234567").unwrap_or_else(|e|panic!("fixture: {e}")),if series {MediaKind::Series}else{MediaKind::Movie},if series {"North Harbor"} else {"The Quiet Orbit"},Some("A drifting station's last engineer follows a mysterious signal across the silent ocean of space. A synthetic story, made only for this offline design fixture. Nothing here is real: the people, the station and the signal exist only so that long overviews wrap, clamp and expand the way they would for a real title with a generous synopsis.".into())).unwrap_or_else(|e|panic!("fixture: {e}")).with_display(CatalogDisplay{year:Some(2024),imdb_rating:ImdbRating::new(8.1),runtime_minutes:Some(118),genres:vec!["Drama".into(),"Sci-fi".into()],..Default::default()}));
        let title = if scene.contains("-local-") {
            crate::ui::views::detail::local_fixture_title(series)
        } else if scene.contains("tmdb") {
            BrowseTitle::Tmdb(crate::tmdb::TmdbTitle {
                id: 91,
                kind: if series {
                    MediaKind::Series
                } else {
                    MediaKind::Movie
                },
                name: title.name().into(),
                overview: title.overview().map(str::to_owned),
                release_info: Some("2024".into()),
                poster_url: Some("https://image.tmdb.org/t/p/w500/show-poster.jpg".into()),
                display: std::sync::Arc::new(CatalogDisplay {
                    year: Some(2024),
                    imdb_rating: ImdbRating::new(8.1),
                    runtime_minutes: (!series).then_some(118),
                    season_count: series.then_some(3),
                    genres: vec!["Drama".into(), "Mystery".into()],
                    ..Default::default()
                }),
                imdb: ImdbId::new("tt1234567").ok(),
            })
        } else {
            title
        };
        let coordinator = cx.new(|cx| {
            let mut c = AppCoordinator::fixture(vec![title.clone()], None, cx);
            c.fixture_art.insert(title.key(), art(0, 240, 360));
            c.fixture_art
                .insert(format!("{}:backdrop", title.key()), art(0, 1024, 576));
            c
        });
        let content: AnyView = if scene.starts_with("play-live") {
            cx.new(|cx| PlaySession::fixture(coordinator.clone(), scene, cx))
                .into()
        } else if scene.starts_with("transfers-live") {
            coordinator.update(cx, |c, _| {
                c.sessions
                    .push(crate::controllers::coordinator::SessionSnapshot {
                        session: crate::media::PlaybackSession {
                            id: "offline-session".into(),
                            url: "http://127.0.0.1:1234/offline".into(),
                        },
                        file_name: "Quiet.Orbit.mkv".into(),
                        title: Some("The Quiet Orbit".into()),
                        target: None,
                        origin: crate::media::SessionOrigin::Remote,
                        progress: Some(crate::media::SessionProgress {
                            downloaded_bytes: 1_400_000_000,
                            total_bytes: 4_200_000_000,
                        }),
                        error: Some(
                            "Media connection timed out. Replay keeps this session's local URL."
                                .into(),
                        ),
                        can_reveal: true,
                    });
                c.sessions
                    .push(crate::controllers::coordinator::SessionSnapshot {
                        session: crate::media::PlaybackSession {
                            id: "offline-local".into(),
                            url: "http://127.0.0.1:1234/media/offline-local".into(),
                        },
                        file_name: "Harbor.S01E02.mkv".into(),
                        title: Some("North Harbor".into()),
                        target: Some(kinema_core::sources::PlaybackTarget::Episode {
                            series: ImdbId::new("tt1234568")
                                .unwrap_or_else(|e| panic!("fixture: {e}")),
                            season: 1,
                            episode: 2,
                        }),
                        origin: crate::media::SessionOrigin::Local,
                        progress: None,
                        error: None,
                        can_reveal: true,
                    });
                c.usage = Some(crate::media::UsageSnapshot {
                    reserved_bytes: 8_100_000_000,
                    downloaded_bytes: 1_400_000_000,
                    limit_bytes: 20_000_000_000,
                });
            });
            cx.new(|cx| Transfers::new(coordinator.clone(), cx)).into()
        } else {
            let palette =
                (scene != "detail-live-no-art").then_some(crate::artwork::ArtworkPalette {
                    primary: [27, 73, 102],
                    secondary: [62, 47, 113],
                });
            let detail = cx.new(|cx| {
                Detail::fixture(
                    coordinator.clone(),
                    title,
                    scene.ends_with("streams"),
                    palette,
                    cx,
                )
            });
            detail.update(cx, |d, cx| d.seed_personal_fixture(scene, cx));
            coordinator.update(cx, |c, _| {
                let mut urls = Vec::new();
                if let Some(d) = c.details.value() {
                    urls.extend(d.background_url.iter().cloned());
                    urls.extend(d.poster_url.iter().cloned());
                    urls.extend(d.episodes.iter().filter_map(|e| e.still_url.clone()));
                }
                if let Some(d) = c.tmdb_details.value() {
                    urls.extend(d.backdrop_url.iter().cloned());
                    urls.extend(d.title.poster_url.iter().cloned());
                }
                for season in c.fixture_seasons.values() {
                    urls.extend(season.poster_url.iter().cloned());
                    urls.extend(season.episodes.iter().filter_map(|e| e.still_url.clone()));
                }
                for page in c.fixture_similar.values() {
                    urls.extend(page.titles.iter().filter_map(|t| t.poster_url.clone()));
                }
                for (i, url) in urls.into_iter().enumerate() {
                    c.fixture_art.insert(url, art(i, 320, 180));
                }
                if scene == "detail-live-no-art" {
                    c.fixture_art.clear();
                }
            });
            if scene.starts_with("detail-live-window") {
                let detail_route = detail.clone();
                settings::install(&coordinator, cx);
                let main = cx.new(|cx| {
                    crate::ui::views::main_window::MainWindow::with_coordinator(
                        coordinator.clone(),
                        window,
                        cx,
                    )
                });
                main.update(cx, |m, _| {
                    m.route = crate::ui::views::main_window::Route::Detail(detail_route)
                });
                main.into()
            } else {
                detail.into()
            }
        };
        let focus = cx.focus_handle().tab_stop(true);
        let startup = if scene.starts_with("transfers-live") {
            let focus = focus.clone();
            let menu = scene.ends_with("-menu");
            Some(cx.spawn_in(window, async move |_, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(300))
                    .await;
                let _ = cx.update(|window, cx| {
                    focus.focus(window, cx);
                    window.focus_next(cx);
                    window.dispatch_keystroke(
                        Keystroke::parse("enter").unwrap_or_else(|e| panic!("fixture key: {e}")),
                        cx,
                    );
                });
                if menu {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(150))
                        .await;
                    let _ = cx.update(|window, cx| {
                        window.focus_next(cx);
                        window.dispatch_keystroke(
                            Keystroke::parse("shift-f10")
                                .unwrap_or_else(|e| panic!("fixture key: {e}")),
                            cx,
                        );
                    });
                }
            }))
        } else if scene.ends_with("-scrolled") {
            Some(cx.spawn_in(window, async move |_, cx| {
                // Let artwork and layout settle, then wheel over the page body.
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(500))
                    .await;
                let _ = cx.update(|window, cx| {
                    let size = window.viewport_size();
                    window.dispatch_event(
                        PlatformInput::ScrollWheel(ScrollWheelEvent {
                            position: point(size.width / 2., size.height / 2.),
                            delta: ScrollDelta::Pixels(point(px(0.), px(-420.))),
                            modifiers: Modifiers::default(),
                            touch_phase: TouchPhase::Moved,
                        }),
                        cx,
                    );
                });
            }))
        } else {
            None
        };
        if !scene.starts_with("transfers-live") {
            focus.focus(window, cx);
        }
        Self {
            content,
            coordinator,
            quit: scene == "quit-live",
            focus,
            transfers: scene.starts_with("transfers-live"),
            _startup: startup,
        }
    }
}
impl Render for ProductionScene {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        div()
            .size_full()
            .relative()
            .bg(p.canvas)
            .text_color(p.ink_1)
            .text(TextRole::Body)
            // Keyboard traversal for native focus captures of production scenes.
            .key_context("KinemaLab")
            .track_focus(&self.focus)
            .on_action(|_: &NextFocus, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousFocus, window, cx| window.focus_prev(cx))
            .when(!self.transfers, |el| el.child(self.content.clone()))
            .when(self.transfers, |el| {
                el.child(
                    div()
                        .h(theme::metrics(cx).toolbar_height())
                        .w_full()
                        .flex()
                        .justify_end()
                        .items_center()
                        .px(s::S20)
                        .bg(p.surface_1)
                        .child(
                            Popover::new("fixture-transfers")
                                .trigger(
                                    Button::icon_button(
                                        "fixture-transfers-trigger",
                                        IconName::Transfers,
                                        "Transfers",
                                    )
                                    .badge(self.coordinator.read(cx).sessions.len()),
                                )
                                .content(self.content.clone()),
                        ),
                )
            })
            .when(self.quit, |el| {
                el.child(crate::ui::views::quit::confirmation(
                    self.coordinator.clone(),
                    self.focus.clone(),
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::grid;
    #[test]
    fn grid_matches_spec_and_stretches() {
        let inset = crate::ui::theme::Metrics::pointer().page_inset.x;
        let grid = |width| grid(width, inset);
        let (columns, width) = grid(1280.);
        assert_eq!(columns, 6);
        assert!((width * 6. + 5. * 12. + 40. - 1280.).abs() < 0.001);
        assert_eq!(grid(960.).0, 5);
        assert_eq!(grid(100.).0, 2);
    }
}

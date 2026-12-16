//! Pure presentation policies.

use super::{
    age_label, air_date, choose_season, content_width, default_season, layout::hero_layout,
    page_inset, rating_label,
};
use kinema_core::catalog::CatalogEpisode;
#[test]
fn seasons_skip_specials_and_reconcile_refresh() {
    let ep = |season| CatalogEpisode {
        still_url: None,
        runtime_minutes: None,
        season,
        number: 1,
        name: None,
        overview: None,
        released: None,
    };
    assert_eq!(default_season(&[ep(0), ep(3), ep(1)]), Some(1));
    assert_eq!(default_season(&[ep(0)]), Some(0));
    assert_eq!(default_season(&[]), None);
    assert_eq!(choose_season(None, &[(0, 2), (1, 0), (2, 3)]), Some(2));
    assert_eq!(choose_season(Some(2), &[(1, 2), (2, 3)]), Some(2));
    assert_eq!(choose_season(Some(2), &[(0, 2), (3, 3)]), Some(3));
}
#[test]
fn dates_ages_and_ratings_are_humane() {
    assert_eq!(air_date("2024-03-02T00:00:00Z"), Some("2024-03-02"));
    assert_eq!(air_date("soon"), None);
    assert_eq!(age_label(100, 100), "just now");
    assert_eq!(age_label(1000, 100), "15 min ago");
    assert_eq!(age_label(50_000, 100), "13 h ago");
    assert_eq!(age_label(1_000_000, 100), "11 d ago");
    assert_eq!(age_label(10, 100), "just now");
    assert_eq!(rating_label(8.14).as_deref(), Some("8.1"));
    assert_eq!(rating_label(f32::NAN), None);
}

#[test]
fn hero_and_body_share_one_frame() {
    use gpui::px;
    let gutter = crate::ui::theme::Metrics::pointer().page_inset.x;
    for w in [640., 960., 1280., 1530., 1920., 2560., 3840.] {
        let v = px(w);
        let content = content_width(v, gutter);
        assert!(content + gutter * 2. <= v.max(px(1.)));
        assert!(content <= px(2400.) - gutter * 2.);
        assert_eq!(page_inset(v, gutter), (v - content) / 2.);
        assert!(hero_layout(v).poster >= px(160.));
    }
    // Detail pages share the browse page inset.
    assert_eq!(page_inset(px(1280.), gutter), px(20.));
}

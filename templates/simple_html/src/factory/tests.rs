use super::*;

// No Default or export. This borrowed configuration cannot be a guest.
pub(super) struct Configured;
impl Site for Configured {
    fn definition(&self) -> Definition<'_> {
        definition()
    }
}

const ORIGIN: &str = "https://fixture.invalid";
const BOOK: &str = "https://fixture.invalid/volumes/one";
const COVER: &str = "https://assets.invalid";

#[test]
fn local_windows_preserve_the_first_page_and_last_short_page() {
    let rows = [5, 4, 3, 2, 1];
    for (page, expected, more) in [
        (0, 0..2, true),
        (1, 0..2, true),
        (2, 2..4, true),
        (3, 4..5, false),
        (4, 5..5, false),
    ] {
        let (window, has_next) = page_window(rows.len(), page, 2).expect("two per page");
        assert_eq!(&rows[window.clone()], &rows[expected.clone()]);
        assert_eq!((window, has_next), (expected, more));
    }
    assert_eq!(page_window(6, 2, 3).expect("last three"), (3..6, false));
    assert_eq!(page_window(0, 1, 3).expect("empty"), (0..0, false));
}

#[test]
fn local_windows_reject_zero_width_and_never_wrap_back_to_the_start() {
    assert_eq!(page_window(5, 1, 0), Err("factory.page".into()));
    assert_eq!(
        page_window(5, u32::MAX, 3).expect("past end"),
        (5..5, false)
    );
    assert_eq!(
        page_window(5, u32::MAX, usize::MAX).expect("offset overflow"),
        (5..5, false)
    );
    let width = usize::MAX / 2 + 1;
    assert_eq!(
        page_window(usize::MAX, 2, width).expect("end overflow"),
        (width..usize::MAX, false)
    );
}

const LINK: Rows = Rows {
    row: "article > a.item",
    title: None,
    link: None,
};
const POPULAR: ListingRoute = ListingRoute {
    id: "popular",
    label: "Popular",
    route: Route {
        pattern: "/books?page={page}",
        next: Some("a.next"),
    },
};

// Only plain configuration data. No executable guest or fake host.
pub(super) fn definition() -> Definition<'static> {
    Definition {
        manifest: SourceManifest {
            id: "org.nextreader.testsource".into(),
            name: "Test Source".into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false,
            description: String::new(),
        },
        cover_origins: &[COVER],
        listings: &[POPULAR],
        search: Some(Route {
            pattern: "/find?q={query}",
            next: None,
        }),
        cards: Some(Cards {
            rows: LINK,
            author: Some(".by"),
            cover: Some("img"),
        }),
        details: Some(Details {
            title: "h1",
            author: None,
            summary: Some(".summary"),
            cover: None,
        }),
        chapters: Some(Chapters {
            rows: LINK,
            paging: Some(Paging {
                parameter: "page",
                next: "a.next",
            }),
            order: Order::Document,
        }),
        content: Some(Content {
            selector: "article p, article img",
            media: Media::Mixed,
        }),
    }
}

#[test]
fn custom_sites_do_not_need_unused_html_or_issue_accidental_requests() {
    let mut metadata = definition().manifest;
    metadata.supports_latest = true;
    let mut def = Definition::custom(metadata.clone());
    def.validate().expect("metadata only");
    assert_eq!(def.manifest, metadata);
    assert!(def.listings().is_empty());
    assert_eq!(
        def.fetch_details(&Configured, BOOK)
            .expect_err("no details"),
        "factory.unsupported"
    );
    assert_eq!(
        def.fetch_chapters(&Configured, BOOK, None)
            .expect_err("no chapters"),
        "factory.unsupported"
    );
    assert_eq!(
        def.fetch_content(&Configured, BOOK)
            .expect_err("no content"),
        "factory.unsupported"
    );
    def.content = Some(Content {
        selector: "article p",
        media: Media::Prose,
    });
    def.validate().expect("one default only");
    def.content.as_mut().expect("content").selector = "article..p";
    assert!(def.validate().is_err());
}

#[test]
fn media_rules_require_explicit_disjoint_image_and_text_selectors() {
    let mut def = definition();
    def.content.as_mut().expect("content").selector = "article p";
    assert!(def.validate().is_err());
    def.content.as_mut().expect("content").media = Media::Prose;
    def.validate().expect("prose");
    def.content.as_mut().expect("content").selector = "article > img.page";
    assert!(def.validate().is_err());
    def.content.as_mut().expect("content").media = Media::Images;
    def.validate().expect("image pages");
    def.content.as_mut().expect("content").selector = "article img, article p";
    assert!(def.validate().is_err());
    def.content.as_mut().expect("content").media = Media::Mixed;
    def.validate().expect("mixed");
}

#[test]
fn v1_listing_metadata_and_default_filters_do_not_invent_capabilities() {
    use nextreader_source_sdk::protocol::{FilterValue, Listing};
    let def = definition();
    assert_eq!(def.listings(), [Listing::popular()]);
    let filters = [FilterValue {
        id: "genre".into(),
        value: "1".into(),
    }];
    for action in [Browse::Listing("popular"), Browse::Search("a")] {
        assert_eq!(
            def.fetch_catalog(&Configured, action, 1, &filters)
                .expect_err("no filter mapping"),
            "factory.filter"
        );
    }
}

#[test]
fn default_fetches_validate_input_before_any_http_operation() {
    let def = definition();
    assert_eq!(
        def.fetch_details(&Configured, COVER).expect_err("detail"),
        "factory.origin"
    );
    assert_eq!(
        def.fetch_content(&Configured, COVER).expect_err("content"),
        "factory.origin"
    );
    assert_eq!(
        def.fetch_chapters(&Configured, BOOK, Some(0))
            .expect_err("chapter"),
        "factory.page"
    );
    assert_eq!(
        def.fetch_catalog(&Configured, Browse::Listing("missing"), 1, &[])
            .expect_err("listing"),
        "factory.listing"
    );
}

#[test]
fn validate_only_the_supported_selector_grammar_and_consistent_metadata() {
    let mut def = definition();
    def.validate().expect("valid definition");
    for invalid in [
        "",
        " ",
        "article..broken",
        "p > > img",
        "p #",
        "p,",
        "a::after",
        "p[unclosed",
        "article.0invalid",
        &"a".repeat(1025),
    ] {
        assert!(selector(invalid).is_err());
    }
    def.listings = &[POPULAR, POPULAR];
    assert!(def.validate().is_err());
    def.listings = &[POPULAR];
    def.manifest.supports_latest = true;
    assert!(def.validate().is_err());
    def.manifest.supports_latest = false;
    def.manifest.base_urls.push(COVER.into());
    assert!(def.validate().is_err());
    def.manifest.base_urls.pop();
    def.manifest.id.push('/');
    assert!(def.validate().is_err());
}

#[test]
fn reject_ambiguous_routes_duplicate_tokens_and_paths_that_erase_progress() {
    let mut def = definition();
    for invalid in [
        "find?q={query}",
        "//assets.invalid/?q={query}",
        "/find",
        "/find/{query}",
        "/find?q={query}&other={query}",
        "/find?q={query}&p={page}",
        "/find?q={query}&x={unknown}",
    ] {
        def.search = Some(Route {
            pattern: invalid,
            next: None,
        });
        assert!(def.validate().is_err());
    }
    def.search = Some(Route {
        pattern: "/p/{page}/../find?q={query}",
        next: Some("a.next"),
    });
    assert!(def.validate().is_err());
}

#[test]
fn search_encodes_utf8_and_rejects_unsupported_inputs_without_io() {
    let def = definition();
    let query = Browse::Search("水 &/?");
    assert_eq!(
        def.catalog_page(query, 1).expect("search").url,
        "https://fixture.invalid/find?q=%E6%B0%B4%20%26%2F%3F"
    );
    assert!(def.catalog_page(query, 2).is_err());
    assert!(def.catalog_page(Browse::Search("   "), 1).is_err());
    assert!(def.catalog_page(Browse::Listing("missing"), 1).is_err());
}

#[test]
fn a_next_link_must_advance_to_the_requested_route_or_be_absent() {
    let def = definition();
    let listing = Browse::Listing("popular");
    let page = def.catalog_page(listing, 1).expect("first");
    let second = def.catalog_page(listing, 2).expect("second");
    assert_eq!(page.url, "https://fixture.invalid/books?page=1");
    assert_eq!(second.url, "https://fixture.invalid/books?page=2");
    assert!(page.has_next(2, Some("?page=2")).expect("next page"));
    assert!(!second.has_next(1, None).expect("final page"));
    assert!(!page.has_next(0, None).expect("empty catalog"));
    for href in ["?page=1", "?page=3", "//assets.invalid/books?page=2", ""] {
        assert!(page.has_next(1, Some(href)).is_err());
    }
    assert!(page.has_next(0, Some("?page=2")).is_err());
    assert!(def.catalog_page(listing, 0).is_err());
    assert!(def.catalog_page(listing, 101).is_err());
    assert!(
        def.catalog_page(listing, 100)
            .expect("limit")
            .has_next(1, Some("?page=101"))
            .is_err()
    );
}

#[test]
fn chapter_pages_preserve_the_book_key_and_never_repeat_a_static_url() {
    let mut def = definition();
    let book = "https://fixture.invalid/volumes/one?edition=v2";
    assert_eq!(
        def.chapter_page(book, None).expect("first").url,
        format!("{book}&page=1")
    );
    assert_eq!(
        def.chapter_page(book, Some(2)).expect("second").url,
        format!("{book}&page=2")
    );
    assert!(
        def.chapter_page(&format!("{book}&page=2"), Some(2))
            .is_err()
    );
    assert!(def.chapter_page(COVER, None).is_err());
    def.chapters.as_mut().expect("chapters").paging = None;
    assert_eq!(def.chapter_page(BOOK, None).expect("single").url, BOOK);
    assert!(def.chapter_page(BOOK, Some(2)).is_err());
}

#[test]
fn credentials_origins_and_status_are_checked_before_parsing() {
    let def = definition();
    assert!(def.link(BOOK, "//assets.invalid/a.png", Use::Cover).is_ok());
    for purpose in [Use::Page, Use::Image] {
        assert!(
            def.link(BOOK, "https://user@fixture.invalid/x", purpose)
                .is_err()
        );
        assert!(def.link(BOOK, "//assets.invalid/a.png", purpose).is_err());
        assert!(
            def.link(BOOK, "https://fixture.invalid.evil.invalid/x", purpose)
                .is_err()
        );
    }
    let mut response = HostHttpResponse {
        status: 200,
        final_url: BOOK.into(),
        headers: Default::default(),
        body: "<p>First</p>".into(),
    };
    assert!(def.check_response(BOOK, &response).is_ok());
    response.status = 503;
    assert!(def.check_response(BOOK, &response).is_err());
    response.status = 200;
    response.final_url = format!("{BOOK}?page=1");
    assert!(def.check_response(BOOK, &response).is_err());
    response.final_url = COVER.into();
    assert!(def.check_response(BOOK, &response).is_err());
    response.final_url = BOOK.into();
    response.body = " ".into();
    assert!(def.check_response(BOOK, &response).is_err());
    response.body = "a".repeat(4 * 1024 * 1024 + 1);
    assert!(def.check_response(BOOK, &response).is_err());
}

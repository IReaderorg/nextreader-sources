use super::super::tests::Configured;
use super::super::tests::definition;
use super::*;
use nextreader_source_sdk::{media, page, protocol::ChapterItem};
use std::cell::RefCell;

const BOOK: &str = "https://fixture.invalid/book";
const OTHER: &str = "https://assets.invalid/extra";

fn supplied(key: &str) -> HostHttpResponse {
    HostHttpResponse {
        status: 200,
        final_url: key.to_owned(),
        headers: Default::default(),
        body: "<h1>Title</h1>".into(),
    }
}

// Borrowed callback counters. No Default, Source implementation, export or guest.
struct Hooks<'a>(&'a RefCell<Vec<&'static str>>);

impl Site for Hooks<'_> {
    fn definition(&self) -> Definition<'_> {
        self.0.borrow_mut().push("definition");
        definition()
    }
    fn list(&self, _id: &str, _page: u32, _filters: &[FilterValue]) -> Result<BookPage, String> {
        self.0.borrow_mut().push("override");
        Ok(BookPage {
            books: vec![],
            has_next_page: false,
        })
    }
    fn details(&self, key: &str) -> Result<BookDetails, String> {
        self.0.borrow_mut().push("delegate");
        self.definition().fetch_details(self, key)
    }
    fn request(
        &self,
        def: &Definition<'_>,
        action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        self.0.borrow_mut().push("request");
        def.request(action)
    }
    fn headers(
        &self,
        _action: Operation<'_>,
        headers: &mut BTreeMap<String, String>,
    ) -> Result<(), String> {
        self.0.borrow_mut().push("headers");
        headers.insert("Accept".into(), "text/html".into());
        Ok(())
    }
    fn authorize(
        &self,
        _action: Operation<'_>,
        request: &mut HostHttpRequest,
    ) -> Result<(), String> {
        self.0.borrow_mut().push("authorize");
        if request.url.ends_with("/changed") {
            request.url = OTHER.to_owned();
        }
        Ok(())
    }
    fn send(&self, request: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        self.0.borrow_mut().push("send");
        assert_eq!(request.headers.len(), 1);
        assert_eq!(
            request.headers.get("Accept").map(String::as_str),
            Some("text/html")
        );
        Ok(supplied(&request.url))
    }
    fn parse_details(
        &self,
        _def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        self.0.borrow_mut().push("parse");
        assert_eq!(response.final_url, key);
        Ok(BookDetails {
            key: key.to_owned(),
            title: "Title".into(),
            author: None,
            cover_url: None,
            description: None,
            status: None,
            genres: vec![],
        })
    }
    fn parse_catalog(
        &self,
        _def: &Definition<'_>,
        browse: Browse<'_>,
        page: u32,
        _filters: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        self.0.borrow_mut().push("catalog");
        assert!(matches!(browse, Browse::Search("a b")));
        assert_eq!(page, 1);
        assert!(response.final_url.ends_with("/find?q=a%20b"));
        Ok(BookPage {
            books: vec![],
            has_next_page: false,
        })
    }
    fn page_actions(&self) -> Vec<page::Action> {
        vec![page::Action::BookDetails, page::Action::Chapters]
    }

    fn parse_chapters(
        &self,
        _def: &Definition<'_>,
        key: &str,
        page: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        self.0.borrow_mut().push("chapters");
        assert_eq!(page, None);
        assert_eq!(response.final_url, key);
        Ok(ChapterPage {
            chapters: vec![ChapterItem {
                key: format!("{key}/1"),
                title: "One".into(),
                number: None,
                date_upload: None,
            }],
            has_next_page: response.body == "more",
        })
    }

    fn map_error(&self, _action: Operation<'_>, error: String) -> String {
        self.0.borrow_mut().push("map");
        assert_eq!(error, "factory.origin");
        "source.refused".into()
    }
}

#[test]
fn a_full_override_skips_the_default_and_other_actions_keep_their_defaults() {
    let calls = RefCell::new(Vec::new());
    let site = Hooks(&calls);
    site.list("popular", 1, &[]).expect("custom listing");
    assert_eq!(calls.take(), ["override"]);
    site.search("a b", 1, &[]).expect("default search");
    assert_eq!(
        calls.take(),
        [
            "definition",
            "request",
            "headers",
            "authorize",
            "send",
            "catalog"
        ]
    );
    assert_eq!(site.listings(), [Listing::popular()]);
    assert!(site.filters().is_empty());
    assert_eq!(calls.take(), ["definition"]);
}

#[test]
fn explicit_delegation_runs_each_hook_once_without_recursive_dispatch() {
    let calls = RefCell::new(Vec::new());
    let factory = Factory(Hooks(&calls));
    let result = factory
        .run(Operation::Details(BOOK), |site| site.details(BOOK))
        .expect("delegation");
    assert_eq!(result.key, BOOK);
    assert_eq!(
        calls.take(),
        [
            "delegate",
            "definition",
            "request",
            "headers",
            "authorize",
            "send",
            "parse"
        ]
    );
}

#[test]
fn a_changed_origin_is_rejected_before_send_and_maps_the_error_once() {
    let calls = RefCell::new(Vec::new());
    let factory = Factory(Hooks(&calls));
    let key = "https://fixture.invalid/changed";
    assert_eq!(
        factory
            .run(Operation::Details(key), |site| site.details(key))
            .expect_err("denied"),
        "source.refused"
    );
    assert_eq!(
        calls.take(),
        [
            "delegate",
            "definition",
            "request",
            "headers",
            "authorize",
            "map"
        ]
    );
}

#[test]
fn no_media_or_page_capability_is_invented_for_an_ordinary_definition() {
    assert!(Configured.media_advertisement().is_none());
    assert!(Configured.page_actions().is_empty());
    let request = media::Request {
        work_key: BOOK.to_owned(),
        media_kind: "image".into(),
    };
    assert_eq!(
        Configured.media(&request).err().as_deref(),
        Some("media.unsupported")
    );
}

#[test]
fn supplied_pages_reuse_the_same_parser_without_dispatching_requests() {
    let calls = RefCell::new(Vec::new());
    let rules = Hooks(&calls);
    let response = supplied(BOOK);
    let details = rules.page_details(BOOK, &response).expect("details");
    assert_eq!(details.key, BOOK);
    let chapters = rules.page_chapters(BOOK, &response).expect("whole list");
    assert_eq!(chapters.chapters.len(), 1);
    assert!(!chapters.has_next_page);
    assert_eq!(
        calls.take(),
        ["definition", "parse", "definition", "chapters"]
    );
    let mut more = response;
    more.body = "more".into();
    assert!(rules.page_chapters(BOOK, &more).is_err());
    assert_eq!(calls.take(), ["definition", "chapters"]);
}

#[test]
fn supplied_pages_reject_changed_keys_partial_responses_and_duplicates() {
    let calls = RefCell::new(Vec::new());
    let rules = Hooks(&calls);
    assert!(rules.page_details(BOOK, &supplied(OTHER)).is_err());
    let mut response = supplied(BOOK);
    response.status = 206;
    assert!(rules.page_chapters(BOOK, &response).is_err());
    assert_eq!(calls.take(), ["definition", "definition"]);
    let mut details = rules.page_details(BOOK, &supplied(BOOK)).expect("details");
    details.key = OTHER.into();
    assert!(selected_book(BOOK, details).is_err());
    let mut chapters = rules
        .page_chapters(BOOK, &supplied(BOOK))
        .expect("chapters");
    chapters.chapters.push(chapters.chapters[0].clone());
    assert!(complete_chapters(chapters).is_err());
}

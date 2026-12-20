use super::super::Site;
use super::super::tests::Configured;
use super::super::tests::definition;
use super::*;
use std::cell::RefCell;

const DOC: &str = "https://fixture.invalid/chapters/first";

#[test]
fn explicit_chapter_order_changes_each_page_once_and_ignores_unknown_settings() {
    let order = Order::from_value(Some("reverse_within_page"), Order::Document);
    let mut keys = vec![2, 1];
    let mut next = vec![4, 3];
    order.apply(&mut keys);
    order.apply(&mut next);
    keys.extend(next);
    assert_eq!(keys, [1, 2, 3, 4]);
    Order::from_value(Some("document"), order).apply(&mut keys);
    assert_eq!(keys, [1, 2, 3, 4]);
    assert_eq!(Order::from_value(None, order), order);
    assert_eq!(Order::from_value(Some("unknown"), order), order);
}

#[test]
fn reject_duplicate_item_keys_after_resolving_document_links() {
    let def = definition();
    let first = def.link(DOC, "one", Use::Page).expect("document link");
    let other = def
        .link(DOC, "/chapters/one", Use::Page)
        .expect("absolute path");
    assert!(unique([first.as_str(), other.as_str()]).is_err());
    assert!(unique(["", DOC]).is_err());
    unique([DOC, &other]).expect("two distinct keys");
}

#[test]
fn lazy_cover_prefers_nonblank_data_then_ordinary_source() {
    let reference =
        image_source(Some("../cover.png".into()), Some("empty.png".into())).expect("lazy");
    assert_eq!(
        definition()
            .link(DOC, &reference, Use::Cover)
            .expect("cover"),
        "https://fixture.invalid/cover.png"
    );
    assert_eq!(
        image_source(Some("  ".into()), Some("a.png".into())).as_deref(),
        Some("a.png")
    );
}

fn image() -> Result<Part, String> {
    Ok(Part::Image {
        reference: Some("art/1.png".into()),
        alt: Some("图".into()),
    })
}

#[test]
fn preserve_mixed_order_repeated_images_and_alternative_text() {
    let def = definition();
    let output = def
        .assemble(
            &Configured,
            DOC,
            [
                Ok(Part::Text(" First ".into())),
                image(),
                Ok(Part::Text(" ".into())),
                image(),
                Ok(Part::Text("Last".into())),
            ],
        )
        .expect("mixed page");
    assert_eq!(
        output,
        [
            ChapterPageContent::Text {
                text: "First".into()
            },
            ChapterPageContent::ImageUrl {
                url: "https://fixture.invalid/chapters/art/1.png".into(),
                alt: Some("图".into())
            },
            ChapterPageContent::ImageUrl {
                url: "https://fixture.invalid/chapters/art/1.png".into(),
                alt: Some("图".into())
            },
            ChapterPageContent::Text {
                text: "Last".into()
            },
        ]
    );
}

#[test]
fn never_accept_partial_or_out_of_budget_pages() {
    let mut def = definition();
    let text = || Ok(Part::Text("one".into()));
    for reference in [None, Some("".into()), Some("//assets.invalid/1.png".into())] {
        assert!(
            def.assemble(
                &Configured,
                DOC,
                [
                    text(),
                    Ok(Part::Image {
                        reference,
                        alt: None
                    })
                ]
            )
            .is_err()
        );
    }
    assert!(
        def.assemble(&Configured, DOC, [Ok(Part::Text(" ".into()))])
            .is_err()
    );
    assert!(
        def.assemble(&Configured, DOC, [text(), Err("host".into())])
            .is_err()
    );
    assert!(
        def.assemble(&Configured, DOC, (0..=MAX_ROWS).map(|_| text()))
            .is_err()
    );
    assert!(
        def.assemble(
            &Configured,
            DOC,
            [text(), Ok(Part::Text("a".repeat(MAX_BYTES)))]
        )
        .is_err()
    );
    def.content.as_mut().expect("content").media = Media::Images;
    assert!(def.assemble(&Configured, DOC, [image(), text()]).is_err());
    assert!(def.assemble(&Configured, DOC, [image()]).is_ok());
    def.content.as_mut().expect("content").media = Media::Prose;
    assert!(def.assemble(&Configured, DOC, [image()]).is_err());
    assert!(def.assemble(&Configured, DOC, [text()]).is_ok());
}

#[test]
fn supplied_partial_responses_fail_before_host_parsing_for_every_operation() {
    let def = definition();
    let mut response = HostHttpResponse {
        status: 206,
        final_url: DOC.into(),
        headers: Default::default(),
        body: "<p>First</p>".into(),
    };
    assert_eq!(
        def.parse_content(&Configured, DOC, &response)
            .expect_err("content"),
        "factory.response"
    );
    assert_eq!(
        def.parse_details(&Configured, DOC, &response)
            .expect_err("details"),
        "factory.response"
    );
    response.final_url = format!("{DOC}?page=1");
    assert_eq!(
        def.parse_chapters(&Configured, DOC, None, &response)
            .expect_err("chapters"),
        "factory.response"
    );
    response.final_url = "https://fixture.invalid/books?page=1".into();
    assert_eq!(
        def.parse_catalog(&Configured, Browse::Listing("popular"), 1, &response)
            .expect_err("listing"),
        "factory.response"
    );
}

#[test]
fn independent_mapping_hooks_keep_order_and_enforce_origin_and_page_bounds() {
    struct Rules<'a>(&'a RefCell<Vec<&'static str>>);
    impl Site for Rules<'_> {
        fn definition(&self) -> Definition<'_> {
            definition()
        }
        fn setting(&self, key: &str) -> Option<String> {
            self.0.borrow_mut().push("setting");
            assert_eq!(key, "order");
            Some("reverse_within_page".into())
        }
        fn order(&self, configured: Order) -> Order {
            self.0.borrow_mut().push("order");
            Order::from_setting(self, "order", configured)
        }
        fn image(
            &self,
            def: &Definition<'_>,
            doc: &str,
            reference: &str,
            purpose: Use,
        ) -> Result<String, String> {
            self.0.borrow_mut().push("image");
            if reference == "blocked" {
                return Ok("https://assets.invalid/extra".into());
            }
            def.link(doc, reference, purpose)
        }
        fn has_next(
            &self,
            page: &Page<'_>,
            count: usize,
            link: Option<&str>,
        ) -> Result<bool, String> {
            self.0.borrow_mut().push("next");
            if link == Some("continue") {
                return Ok(true);
            }
            page.has_next(count, link)
        }
    }
    let calls = RefCell::new(Vec::new());
    let site = Rules(&calls);
    let def = definition();
    let mut keys = [1, 2];
    site.order(Order::Document).apply(&mut keys);
    assert_eq!(keys, [2, 1]);
    let page = def
        .catalog_page(super::super::Browse::Listing("popular"), 1)
        .expect("page");
    assert!(page.continuation(&site, 2, Some("?page=2")).expect("next"));
    assert!(page.continuation(&site, 0, Some("continue")).is_err());
    let output = def
        .assemble(&site, DOC, [image(), image()])
        .expect("two pages");
    assert_eq!(output.len(), 2);
    assert_eq!(
        calls.take(),
        ["order", "setting", "next", "next", "image", "image"]
    );
    assert!(
        def.assemble(
            &site,
            DOC,
            [Ok(Part::Image {
                reference: Some("blocked".into()),
                alt: None
            })]
        )
        .is_err()
    );
    assert_eq!(calls.take(), ["image"]);
}

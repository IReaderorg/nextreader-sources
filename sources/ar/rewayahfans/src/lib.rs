// Adapted from IReader-extensions, sources/ar/rewayahfans.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;
use nextreader_template_novel_profiles::fans::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.rewayahfans";
    const NAME: &'static str = "روايات فانز (نت)";
    const BASE: &'static str = "https://rewayahfans.net";
    const DESCRIPTION: &'static str = "ترجمة روايات الويب";
    const PAGES: &'static [Action] = BOTH;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "الأحدث"), ("all", "جميع الروايات"), ("completed", "الروايات المكتملة"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        fans::<Self>(true, feed, n, query)
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let mut book = details::<Self>(key, html, Info {
            title: "figure.wp-block-image figcaption, h1",
            cover: ".entry-content figure.wp-block-image img, .entry-content > img",
            summary: ".entry-content > .has-large-font-size ~ p:not(.crowdsignal-vote-wrapper ~ p)",
            ..Info::default()
        })?;
        let doc = Node::parse(html)?;
        if let Some(raw) = attr(&doc, ".entry-content img", "src")? {
            book.cover_url = fans_cover::<Self>(&raw).or(book.cover_url);
        }
        Ok(book)
    }

    fn index_html(_: &str, html: &str) -> R<ChapterPage> {
        chapter_page(anchors::<Self>(html, ".has-medium-font-size a[href]", "", "")?, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let doc = Node::parse(&Self::get(key)?.body)?;
        selected::<Self>(key, &doc, ".entry-content .wp-block-spacer ~ p", "script, style, button, iframe")
    }
}

export_extended_source!(Source<Novel>);

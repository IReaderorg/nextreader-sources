// Adapted from IReader-extensions, sources/cn/aixdzs.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "zh";
    const ID: &'static str = "org.nextreader.zh.aixdzs";
    const NAME: &'static str = "Aixdzs";
    const BASE: &'static str = "https://m.aixdzs.com";
    const DESCRIPTION: &'static str = "爱下电子书移动版";
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "最新"), ("popular", "热门"),
    ];

    fn filters() -> Vec<FilterDef> {
        vec![select("sort", "排序", &["最新", "热门"])]
    }

    fn catalog(feed: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let path = if let Some(q) = query {
            if n != 1 { return Err(INVALID.into()); }
            format!("/search?k={}", encode(q))
        } else {
            let category = match choice(fields, "sort") {
                Some("热门") => "hot",
                None if feed == "popular" => "hot",
                _ => "new",
            };
            format!("/{category}/?page={n}")
        };
        let html = Self::get(&path)?.body;
        let books = cards::<Self>(
            &html, ".ix-list.ix-border-t li", ".ix-list-img-square a", "h3.nowrap", ".ix-list-img-square a img",
        )?;
        let more = query.is_none() && Node::parse(&html)?.select_first(".icon-arrow-r")?.is_some();
        Ok(book_page(books, more))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let mut info = details::<Self>(key, html, Info {
            title: ".ix-header.ix-border.ix-page h1", author: "p.ix-nowrap:first-child",
            cover: ".ix-list-img-square img", summary: "#intro font",
            genres: "p.ix-nowrap:first-child a", ..Info::default()
        })?;
        info.author = info.author.and_then(|s| {
            let value = s.trim_start_matches("作者").trim_start_matches([':', '：']);
            optional(value)
        });
        let doc = Node::parse(html)?;
        let state = text(&doc, "p.ix-nowrap:first-child span + *")?.unwrap_or_default();
        info.status = match state.as_str() {
            v if v.contains("连载") || v.contains("連載") || v.contains("Active") => Some("Ongoing".into()),
            v if v.contains("完结") || v.contains("完結") || v.contains("完本") => Some("Completed".into()),
            _ => status(&state),
        };
        Ok(info)
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let path = if n == 1 { key.to_owned() } else { format!("{key}?page={n}") };
        let html = Self::get(&path)?.body;
        let chapters = anchors::<Self>(&html, "ul.chapter li", "a", "a")?;
        let total = attr(&Node::parse(&html)?, "li.last > a", "data-page")?
            .and_then(|s| s.parse::<u32>().ok()).unwrap_or(n);
        chapter_page(chapters, n < total)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        body::<Self>(key, &Self::get(key)?.body, &["article.page-content"], "", "nav, ins, .ads")
    }
}

export_extended_source!(Source<Novel>);

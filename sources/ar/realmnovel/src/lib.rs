// Adapted from IReader-extensions, sources/ar/realmnovel.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.realmnovel";
    const NAME: &'static str = "RealmNovel";
    const BASE: &'static str = "https://realmnovel.com";
    const DESCRIPTION: &'static str = "روايات عربية مترجمة ومؤلفة";
    const PAGES: &'static [Action] = BOTH;

    fn catalog(_: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        let mut fields = Vec::new();
        if let Some(q) = query { fields.push(format!("q={}", encode(q))); }
        if n > 1 { fields.push(format!("page={n}")); }
        let url = if fields.is_empty() { "/".into() } else { format!("/?{}", fields.join("&")) };
        let html = Self::get(&url)?.body;
        let mut books = cards::<Self>(&html, "a.g3card", "", ".g3title", ".g3cover img")?;
        books.retain(|b| path(&b.key, Self::BASE, "/novel/").and_then(segment).is_ok());
        let next = Node::parse(&html)?.select_first("nav.pager.seo-pager a[rel=next]")?.is_some();
        Ok(book_page(books, next))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        segment(path(key, Self::BASE, "/novel/")?)?;
        details::<Self>(key, html, Info {
            title: "article.novel-head h1.h1",
            cover: "article.novel-head img.cover",
            summary: "article.novel-head p.desc",
            genres: "article.novel-head a.tag",
            state: "article.novel-head .badge:first-child",
            ..Info::default()
        })
    }

    fn index_html(key: &str, html: &str) -> R<ChapterPage> {
        let prefix = format!("{}/chapter/", key.trim_end_matches('/'));
        let rows = utilities::html_rows(
            html, "a.chapter-row[href]:not(.is-locked)", &[("", "href")], 10_000,
        )?;
        let mut chapters = Vec::new();
        for row in rows {
            let url = Self::key(field(&row, 0))?;
            let Some(number) = url.strip_prefix(&prefix).and_then(|s| s.split('?').next())
                .and_then(|s| s.trim_end_matches('/').parse::<u32>().ok()) else { continue };
            chapters.push(ChapterItem {
                key: url, number: Some(number as f32), title: format!("الفصل {number}"),
                date_upload: None,
            });
        }
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        if !key.contains("/chapter/") { return Err(INVALID.into()); }
        let html = Self::get(key)?.body;
        let mut pages = body::<Self>(key, &html, &[".chapter-content"], "h1.h1", "nav, .is-locked")?;
        pages.retain(|p| match p {
            Part::Text { text } => !["اقرأ فقط على", "إقرأ فقط على", "تابع القراءة", "الفصل السابق", "الفصل التالي"]
                .iter().any(|message| text.contains(*message)),
            _ => true,
        });
        Ok(pages)
    }
}

export_extended_source!(Source<Novel>);

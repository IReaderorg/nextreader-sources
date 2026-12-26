// Adapted from IReader-extensions, sources/ar/novelarab.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.novelarab";
    const NAME: &'static str = "NovelArab";
    const BASE: &'static str = "https://novelarab.com";
    const DESCRIPTION: &'static str = "روايات عربية مترجمة";
    const PAGES: &'static [Action] = BOTH;
    const FEEDS: &'static [(&'static str, &'static str)] =
        &[("latest", "الأحدث"), ("popular", "الأكثر شعبية")];

    fn filters() -> Vec<FilterDef> {
        vec![select("sort", "الترتيب", &["Latest", "Popular"])]
    }

    fn catalog(feed: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let url = if let Some(q) = query {
            if n != 1 { return Err(INVALID.into()); }
            format!("/?s={}&post_type=wp-manga", encode(q))
        } else {
            let popular = choice(fields, "sort").map_or(feed == "popular", |s| s == "Popular");
            let route = if popular { "ranking" } else { "new" };
            format!("/{route}/page/{n}")
        };
        let html = Self::get(&url)?.body;
        let mut books = cards::<Self>(
            &html, ".page-item-detail", ".post-title a", ".post-title a", ".item-thumb img",
        )?;
        if books.is_empty() {
            books = cards::<Self>(&html, ".c-tabs-item__content", "a[href*='/manga/']",
                ".post-title a, h3 a, h4 a, a[href*='/manga/']:not(.item-thumb)", "img")?;
        }
        books.retain(|b| path(&b.key, Self::BASE, "/manga/").and_then(segment).is_ok());
        Ok(book_page(books, query.is_none() && n < 100))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        segment(path(key, Self::BASE, "/manga/")?)?;
        details::<Self>(key, html, Info {
            title: ".manga-title h2, .post-title h1",
            author: ".manga-author", summary: ".excerpt-content p", cover: ".summary_image img",
            genres: ".genres-content a", ..Info::default()
        })
    }

    fn index_html(key: &str, html: &str) -> R<ChapterPage> {
        let prefix = format!("{}/", key.trim_end_matches('/'));
        let mut chapters = Vec::new();
        for row in utilities::html_rows(html, "a[href*='/manga/']", &[("", "href"), ("", "")], 10_000)? {
            let title = field(&row, 1);
            if !title.contains("الفصل") && !title.to_ascii_lowercase().contains("chapter") { continue; }
            let url = Self::key(field(&row, 0))?;
            if !url.starts_with(&prefix) || url == prefix { continue; }
            chapters.push(ChapterItem { key: url, title: title.into(), number: None, date_upload: None });
        }
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        if !path(key, Self::BASE, "/manga/")?.contains('/') { return Err(INVALID.into()); }
        body::<Self>(key, &Self::get(key)?.body, &[".reading-content"], "", "nav, .ads, button")
    }
}

export_extended_source!(Source<Novel>);

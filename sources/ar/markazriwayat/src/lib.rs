// Adapted from IReader-extensions, sources/ar/markazriwayat.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.markazriwayat";
    const NAME: &'static str = "MarkazRiwayat";
    const BASE: &'static str = "https://markazriwayat.com";
    const DESCRIPTION: &'static str = "مركز الروايات";
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("popular", "الأكثر شهرة"), ("latest", "أحدث الفصول"), ("new", "أضيف حديثاً"),
    ];
    const PAGES: &'static [Action] = DETAILS;

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        if n != 1 { return Err(INVALID.into()); }
        let books = if let Some(q) = query {
            let data = Self::json(&format!(
                "/wp-json/theam/v1/novel-search?term={}&per_page=20", encode(q),
            ))?;
            array(&data["items"])?.iter().filter_map(|row| Some(BookItem {
                key: Self::key(string(row, "link")).ok()?,
                title: optional(string(row, "title"))?,
                cover_url: Self::cover(string(row, "cover")), author: None,
            })).collect()
        } else if feed == "latest" {
            cards::<Self>(&Self::get("/")?.body, "article.latest-card", "a.latest-title",
                "a.latest-title", "a.latest-cover img")?
        } else {
            cards::<Self>(&Self::get(&format!("/{feed}/"))?.body, "a.lib-card", "",
                ".lib-card__title", ".lib-card__img img")?
        };
        Ok(book_page(books, false))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        segment(path(key, Self::BASE, "/novel/")?)?;
        details::<Self>(key, html, Info {
            title: "h1.manga-title", cover: ".manga-cover-wrap img", author: ".manga-author",
            summary: ".manga-summary", state: ".manga-status-pill", genres: ".pill-list .pill",
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        segment(path(key, Self::BASE, "/novel/")?)?;
        let html = Self::get(key)?.body;
        let doc = Node::parse(&html)?;
        let Some(id) = attr(&doc, "#manga-chapters-list", "data-manga-id")? else {
            if n != 1 || doc.select_first(".pagination .next")?.is_some() {
                return Err("page.incomplete".into());
            }
            let mut rows = anchors::<Self>(&html, ".ch-row", "a", ".ch-title")?;
            rows.reverse();
            return chapter_page(rows, false);
        };
        if !digits(&id) { return Err(INVALID.into()); }
        let api = format!(
            "/wp-json/theam/v1/manga-chapters?manga_id={id}&order=DESC&page={n}&per_page=100",
        );
        let data = Self::json(&api)?;
        let mut chapters = Vec::new();
        let mut times = Vec::new();
        for row in array(&data["items"])? {
            let url = Self::key(string(row, "url"))?;
            if !url.starts_with(&format!("{}/", key.trim_end_matches('/'))) { return Err(INVALID.into()); }
            chapters.push(ChapterItem {
                key: url, title: required(string(row, "label"))?, number: None, date_upload: None,
            });
            times.push(string(row, "date").into());
        }
        dates(&mut chapters, &times, None)?;
        chapter_page(chapters, data["has_more"].as_bool().ok_or(INVALID)?)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        if !path(key, Self::BASE, "/novel/")?.contains('/') { return Err(INVALID.into()); }
        body::<Self>(key, &Self::get(key)?.body, &[".reading-content"], "", ".theam-chobf, nav, button")
    }
}

export_extended_source!(Source<Novel>);

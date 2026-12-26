// Adapted from IReader-extensions, sources/ar/galaxynovels.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.galaxynovels";
    const NAME: &'static str = "GalaxyNovels";
    const BASE: &'static str = "https://galaxynovels.com";
    const DESCRIPTION: &'static str = "مجرة الروايات";
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("popular", "الأكثر شهرة"), ("new", "أضيف حديثا"), ("latest", "أحدث الفصول"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        let path = match (query, feed, n) {
            (Some(q), _, 1) => format!("/library/?q={}", encode(q)),
            (_, "latest", 1) => "/".to_owned(),
            (_, "new", 1) => "/recent/".to_owned(),
            (_, "new", _) => format!("/recent/?recent_page={n}"),
            (_, "popular", 1) => "/novels/?sort=popular&period=month".to_owned(),
            (_, "popular", _) => format!("/novels/page/{n}/?sort=popular&period=month"),
            _ => return Err(INVALID.into()),
        };
        let html = Self::get(&path)?.body;
        let row = match feed {
            "latest" => "article.wor-latest-item",
            "" => "article.wor-library-card, article.wor-novel-card",
            _ => "article.wor-novel-card",
        };
        let link = "h2.wor-library-card__title > a, h3 > a";
        let mut books = cards::<Self>(
            &html, row, link, link,
            "a.wor-library-card__cover > img, a.wor-novel-card__cover > img, img.wor-cover-img, a.wor-latest-item__cover > img, a.wor-latest-card__cover > img",
        )?;
        books.retain(|v| slug_of(&v.key).is_ok());
        let next = matches!(feed, "new" | "popular")
            && Node::parse(&html)?.select_first("a.next.page-numbers")?.is_some();
        Ok(book_page(books, next))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        details::<Self>(key, html, Info {
            title: "h1", cover: ".wor-single-hero__cover img, img.wor-cover-img",
            author: ".wor-single-hero__meta-text span", summary: ".wor-single-summary__text",
            genres: "a.wor-tag-pill", state: ".wor-cover-status--ongoing, .wor-cover-status--completed",
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        if n != 1 { return Err(INVALID.into()); }
        let slug = slug_of(key)?;
        let doc = Node::parse(&Self::get(key)?.body)?;
        let id = match attr(&doc, "[data-novel-id]", "data-novel-id")?.filter(|s| digits(s)) {
            Some(id) => id,
            None => index_id(slug)?,
        };
        let result = Self::json(&format!("/wp-json/wor-reader/v1/offline/novels/{id}"))?;
        let rows = array(&result["chapters"])?;
        let mut chapters = Vec::new();
        let mut times = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            if string(row, "access") != "public" { continue; }
            let key = Self::key(string(row, "url"))?;
            let position = ["position", "order", "number"].iter()
                .find_map(|k| number(&scalar(&row[*k]))).unwrap_or((index + 1) as f32);
            let name = ["label", "title"].iter().filter_map(|k| optional(string(row, k)))
                .collect::<Vec<_>>().join(" : ");
            let title = optional(&name).unwrap_or_else(|| format!("الفصل {position}"));
            chapters.push(ChapterItem { key, title, number: Some(position), date_upload: None });
            times.push(string(row, "published_at").to_owned());
        }
        if !rows.is_empty() && chapters.is_empty() { return Err(DENIED.into()); }
        dates(&mut chapters, &times, None)?;
        ordered(&mut chapters);
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (_, tail) = path(key, Self::BASE, "/novel/")?.split_once('/').ok_or(INVALID)?;
        if tail.is_empty() { return Err(INVALID.into()); }
        body::<Self>(key, &Self::get(key)?.body, &[
            ".wor-reader-text-surface", ".wor-reading-page__content", "[itemprop='text']",
        ], "", "nav, .hidden, [hidden], .ad")
    }
}

fn slug_of(key: &str) -> R<&str> {
    segment(path(key, Novel::BASE, "/novel/")?)
}

fn index_id(slug: &str) -> R<String> {
    let manifest = Novel::json("/wp-content/uploads/wor-reader-cache/search/manifest.json")?;
    let link = Novel::key(string(&manifest, "index"))?;
    path(&link, Novel::BASE, "/wp-content/uploads/wor-reader-cache/search/")?;
    let index = Novel::json(&link)?;
    for item in array(&index["items"])? {
        let Ok(url) = Novel::key(string(item, "u")) else { continue };
        if slug_of(&url).ok() == Some(slug) {
            let id = scalar(&item["id"]);
            if digits(&id) { return Ok(id); }
        }
    }
    Err(OFFLINE.into())
}

export_extended_source!(Source<Novel>);

// Adapted from IReader-extensions, sources/ar/procomicpro.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.procomicpro";
    const NAME: &'static str = "ProComicPro";
    const BASE: &'static str = "https://procomic.pro";
    const DESCRIPTION: &'static str = "روايات مترجمة";
    const ROWS: bool = false;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "أحدث الروايات"), ("popular", "الأكثر شعبية"),
    ];

    fn filters() -> Vec<FilterDef> {
        vec![select("sort", "الترتيب", &["الأحدث", "الأكثر شعبية"])]
    }

    fn catalog(feed: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let sort = match choice(fields, "sort") {
            Some("الأكثر شعبية") => "popular",
            None if feed == "popular" => "popular",
            _ => "latest",
        };
        let term = query.map(|q| format!("&search={}", encode(q))).unwrap_or_default();
        let data = Self::json(&format!(
            "/api/public/series/search?status=approved&limit=18&page={n}&sort={sort}&type=novels{term}",
        ))?;
        let mut books = Vec::new();
        for row in array(&data["data"])? {
            let id = scalar(&row["id"]);
            if !digits(&id) || !novel(row) { continue; }
            let Some(title) = optional(string(row, "title")) else { continue };
            let slug = segment(string(row, "slug")).unwrap_or("series");
            books.push(BookItem {
                key: Self::key(&format!("/ar/{slug}-{id}"))?, title, author: None, cover_url: cover(row),
            });
        }
        Ok(book_page(books, flag(&data["hasMore"]) == Some(true)))
    }

    fn details(key: &str) -> R<BookDetails> {
        let (_, id) = work(key)?;
        let item = Self::json(&format!("/api/content/{id}"))?;
        if !novel(&item) { return Err(OFFLINE.into()); }
        let meta = &item["metadata"];
        Ok(BookDetails {
            key: key.to_owned(), title: required(string(&item, "title"))?,
            author: optional(string(meta, "author")),
            description: optional(string(&item, "description")),
            cover_url: cover(&item), genres: labels(&meta["genres"], "name")?,
            status: status(string(meta, "status")).or_else(|| status(string(&item, "status"))),
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let (slug, id) = work(key)?;
        let data = Self::json(&format!("/api/public/chapters?contentId={id}&page={n}&limit=200"))?;
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let rows = array(&data["chapters"])?;
        for row in rows {
            if !string(row, "language").eq_ignore_ascii_case("ar") { continue; }
            let chapter = scalar(&row["id"]);
            if !digits(&chapter) { return Err(INVALID.into()); }
            if !seen.insert(chapter.clone()) { continue; }
            let value = scalar(&row["chapter_number"]);
            segment(&value)?;
            let raw = string(row, "title");
            let mut title = format!("الفصل {value}");
            if !raw.is_empty() && (!raw.contains(&value) || raw.chars().count() > value.chars().count() + 3) {
                title.push_str(&format!(" - {raw}"));
            }
            if let Some(name) = optional(string(row, "translator")) {
                title.push_str(&format!(" • {name}"));
            }
            chapters.push(ChapterItem {
                key: Self::key(&format!("/ar/chapter/{slug}-{value}-{chapter}"))?, title,
                number: number(&value), date_upload: None,
            });
        }
        ordered(&mut chapters);
        let more = flag(&data["hasMore"])
            .or_else(|| data["totalPages"].as_u64().map(|total| total > u64::from(n)))
            .unwrap_or(rows.len() >= 200);
        chapter_page(chapters, more)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let tail = segment(path(key, Self::BASE, "/ar/chapter/")?)?;
        let (_, id) = tail.rsplit_once('-').ok_or(INVALID)?;
        if !digits(id) { return Err(INVALID.into()); }
        let html = Self::get(key)?.body;
        if html.contains("افتح الفصل الآن") { return Err(LOCKED.into()); }
        if html.contains("التصفح الآمن مطلوب") { return Err("source.verification".into()); }
        body::<Self>(key, &html, &[
            ".chapter-text__content", ".chapter-content", ".reading-content", ".chapter-body",
            "[class*='chapter-text']", "[class*='chapter-content']", "article",
        ], "", "nav, .hidden, [hidden], .ad, .avatar, .logo, footer")
    }
}

fn work(key: &str) -> R<(&str, &str)> {
    let tail = segment(path(key, Novel::BASE, "/ar/")?)?;
    let (slug, id) = tail.rsplit_once('-').ok_or(INVALID)?;
    if !digits(id) { return Err(INVALID.into()); }
    Ok((segment(slug)?, id))
}

fn novel(row: &Value) -> bool {
    matches!(string(row, "type").to_ascii_lowercase().as_str(), "" | "novel" | "novels")
}

fn cover(row: &Value) -> Option<String> {
    Novel::cover(string(row, "coverImage")).or_else(|| Novel::cover(string(row, "thumbnail")))
}

export_extended_source!(Source<Novel>);

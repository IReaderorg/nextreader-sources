// Adapted from IReader-extensions, sources/ar/seanovel.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.seanovel";
    const NAME: &'static str = "SeaNovel";
    const BASE: &'static str = "https://seanovel.org";
    const DESCRIPTION: &'static str = "بحر الروايات";
    const ROWS: bool = false;
    const PAGES: &'static [Action] = DETAILS;

    fn catalog(_: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        let data = Self::json(&format!("/api/novels?limit=50&page={n}"))?;
        let rows = array(&data)?;
        let term = query.map(str::to_lowercase);
        let mut books = Vec::new();
        for row in rows {
            let Ok(slug) = segment(string(row, "slug")) else { continue };
            let original = string(row, "title_original");
            let Some(title) = optional(string(row, "title_ar")).or_else(|| optional(original))
                else { continue };
            if let Some(q) = &term
                && !(title.to_lowercase().contains(q) || original.to_lowercase().contains(q))
            {
                continue;
            }
            books.push(BookItem {
                key: Self::key(&format!("/novels/{slug}"))?, title,
                cover_url: cover(slug, row), author: None,
            });
        }
        // This API filters titles locally. A page of 50 non-matches may be followed by matches.
        let mut result = book_page(books, rows.len() >= 50);
        if term.is_some() && rows.len() >= 50 { result.has_next_page = true; }
        Ok(result)
    }

    fn details(key: &str) -> R<BookDetails> {
        let slug = segment(path(key, Self::BASE, "/novels/")?)?;
        let row = Self::json(&format!("/api/novel/{slug}"))?;
        let titles = ["title_ar", "title_original"].iter().filter_map(|k| optional(string(&row, k)))
            .collect::<Vec<_>>();
        Ok(BookDetails {
            key: key.to_owned(), title: required(&titles.join(" | "))?,
            author: optional(string(&row, "author")),
            description: optional(string(&row, "description")),
            cover_url: cover(slug, &row), genres: labels(&row["genres"], "name")?,
            status: status(string(&row, "status")),
        })
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        details::<Self>(key, html, Info {
            title: ".novel-title", cover: ".novel-cover", summary: ".novel-desc-section-ios",
            author: ".info-author-ios", genres: ".genre-pill-modern-ios", ..Info::default()
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let slug = segment(path(key, Self::BASE, "/novels/")?)?;
        let offset = (n - 1) * 100;
        let data = Self::json(&format!("/api/novel/{slug}/chapters?offset={offset}&limit=100"))?;
        let rows = array(&data["chapters"])?;
        let mut chapters = Vec::new();
        for row in rows {
            let raw = scalar(&row["id"]);
            let id = raw.strip_suffix(".0").unwrap_or(&raw);
            if !digits(id) { return Err(INVALID.into()); }
            chapters.push(ChapterItem {
                key: Self::key(&format!("/novels/{slug}/chapters/{id}"))?,
                title: optional(string(row, "title")).unwrap_or_else(|| format!("الفصل {id}")),
                number: number(id), date_upload: None,
            });
        }
        chapter_page(chapters, flag(&data["hasMore"]) == Some(true) && rows.len() >= 100)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (slug, id) = path(key, Self::BASE, "/novels/")?.split_once("/chapters/").ok_or(INVALID)?;
        segment(slug)?;
        if !digits(id) { return Err(INVALID.into()); }
        let html = Self::get(key)?.body;
        body::<Self>(key, &html, &["article.reader-content"], "", ".hidden, .sr-only, [hidden], nav")
    }
}

fn cover(slug: &str, row: &Value) -> Option<String> {
    let v = scalar(&row["cover_version"]);
    let version = if v.is_empty() { "1".into() } else { encode(&v) };
    Novel::cover(&format!("/api/novel/{slug}/cover?v={version}"))
}

export_extended_source!(Source<Novel>);

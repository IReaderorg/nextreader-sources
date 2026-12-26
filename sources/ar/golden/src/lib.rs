// Adapted from IReader-extensions, sources/ar/golden.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.golden";
    const NAME: &'static str = "Golden";
    const BASE: &'static str = "https://golden.rest";
    const DESCRIPTION: &'static str = "روايات جولدن";
    const ROWS: bool = false;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "أحدث الفصول"), ("novels", "الروايات"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        // The API mixes comics and novels. Consume one bounded page rather
        // than probing a guessed upper bound or crawling the catalog on search.
        let mut books = Vec::new();
        let more = if feed == "latest" {
            let data = Self::json(&format!("/api/releases?page={n}"))?;
            let rows = array(&data["releases"])?;
            books.extend(rows.iter().filter_map(|row| item(&row["manga"])));
            !rows.is_empty()
        } else {
            let offset = (n - 1) * 250;
            let data = Self::json(&format!("/api/mangas?limit=250&offset={offset}"))?;
            let rows = array(&data)?;
            let term = query.map(str::to_lowercase);
            for row in rows {
                if let Some(q) = &term
                    && !["title", "arabic_title", "english", "synonyms"].iter()
                        .any(|k| string(row, k).to_lowercase().contains(q))
                {
                    continue;
                }
                if let Some(book) = item(row) { books.push(book); }
            }
            rows.len() >= 250
        };
        let mut result = book_page(books, more);
        // A catalog page can consist entirely of other media.
        result.has_next_page = more;
        Ok(result)
    }

    fn details(key: &str) -> R<BookDetails> {
        let id = work_id(key)?;
        let data = Self::json(&format!("/api/mangas/{id}"))?;
        let row = if data["mangaData"].is_object() { &data["mangaData"] } else { &data };
        if flag(&row["is_novel"]) == Some(false) { return Err(OFFLINE.into()); }
        let mut summary = string(row, "summary").to_owned();
        if let Some(name) = optional(string(&row["type"], "title")) {
            summary.push_str(&format!("\nالنوع: {name}"));
        }
        let status = match scalar(&row["story_status"]).as_str() {
            "1" => Some("Ongoing".into()),
            "3" => Some("Completed".into()),
            _ => None,
        };
        Ok(BookDetails {
            key: key.to_owned(), title: required(string(row, "title"))?,
            author: optional(&labels(&row["authors"], "name")?.join("، ")),
            description: optional(&summary), cover_url: cover(id, string(row, "cover")),
            genres: labels(&row["categories"], "name")?, status,
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        if n != 1 { return Err(INVALID.into()); }
        let id = work_id(key)?;
        let data = Self::json(&format!("/api/mangas/{id}/releases"))?;
        let mut chapters = Vec::new();
        for row in array(&data["releases"])? {
            let release = scalar(&row["id"]);
            if !digits(&release) { return Err(INVALID.into()); }
            let part = number(&scalar(&row["chapter"])).unwrap_or_default();
            let volume = number(&scalar(&row["volume"])).unwrap_or_default();
            let mut title = String::new();
            if volume > 0.0 { title.push_str(&format!("Vol.{volume} ")); }
            title.push_str(&format!("Ch.{part}"));
            if let Some(label) = optional(string(row, "title")) { title.push_str(&format!(" - {label}")); }
            chapters.push(ChapterItem {
                key: Self::key(&format!("/api/releases/{release}"))?, title,
                number: Some(part), date_upload: None,
            });
        }
        ordered(&mut chapters);
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let id = path(key, Self::BASE, "/api/releases/")?;
        if !digits(id) { return Err(INVALID.into()); }
        let data = Self::json(key)?;
        public_chapter(&data)?;
        if flag(&data["manga"]["is_novel"]) == Some(false) { return Err(OFFLINE.into()); }
        let content = string(&data, "content");
        if !content.is_empty() { return prose::<Self>(key, content); }
        let storage = segment(string(&data, "storage_key")).map_err(|_| OFFLINE.to_owned())?;
        let rows = if data["webp_pages"].as_array().is_some_and(|v| !v.is_empty()) {
            &data["webp_pages"]
        } else { &data["pages"] };
        let mut pages = Vec::new();
        for row in array(rows)? {
            let name = segment(row.as_str().ok_or(INVALID)?)?;
            let url = Self::key(&format!("/uploads/releases/{storage}/hq/{name}"))?;
            pages.push(Part::ImageUrl { url, alt: None });
        }
        Ok(pages)
    }
}

fn work_id(key: &str) -> R<&str> {
    let id = path(key, Novel::BASE, "/mangas/").or_else(|_| path(key, Novel::BASE, "/api/mangas/"))?;
    if !digits(id) { return Err(INVALID.into()); }
    Ok(id)
}

fn item(row: &Value) -> Option<BookItem> {
    if flag(&row["is_novel"]) != Some(true) { return None; }
    let id = scalar(&row["id"]);
    if !digits(&id) { return None; }
    Some(BookItem {
        key: Novel::key(&format!("/mangas/{id}")).ok()?,
        title: optional(string(row, "title"))?,
        author: None, cover_url: cover(&id, string(row, "cover")),
    })
}

fn cover(id: &str, file: &str) -> Option<String> {
    if file.starts_with("https://") || file.starts_with("uploads/") || file.starts_with('/') {
        return Novel::cover(file);
    }
    let file = segment(file).ok()?;
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    let ext = if ext.eq_ignore_ascii_case("gif") { "gif" } else { "webp" };
    Novel::cover(&format!("/uploads/manga/cover/{id}/large_{stem}.{ext}"))
}

export_extended_source!(Source<Novel>);

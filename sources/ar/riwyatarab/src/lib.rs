// Adapted from IReader-extensions, sources/ar/riwyatarab.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.riwyatarab";
    const NAME: &'static str = "RiwyatArab";
    const BASE: &'static str = "https://riwayatarab.com";
    const DESCRIPTION: &'static str = "روايات عرب";
    const API: &'static [&'static str] = &["https://api.riwayatarab.com"];
    const ROWS: bool = false;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "آخر التحديثات"), ("popular", "الأكثر شعبية"), ("new", "الأحدث"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        let sort = match feed {
            "popular" => "views",
            "new" => "created_at",
            _ => "updated_at",
        };
        let term = query.map(|q| format!("&search={}", encode(q))).unwrap_or_default();
        let data = Self::json(&format!("{API}/novels?page={n}&limit=24&sort={sort}{term}"))?;
        let rows = array(&data["novels"])?;
        let mut books = Vec::new();
        for row in rows {
            let Ok(slug) = segment(string(row, "slug")) else { continue };
            let Some(title) = optional(string(row, "title")) else { continue };
            books.push(BookItem {
                key: Self::key(&format!("/novel/{slug}"))?, title, author: None,
                cover_url: Self::cover(string(row, "cover_image")),
            });
        }
        Ok(book_page(books, more(&data, n, rows.len() >= 24)))
    }

    fn details(key: &str) -> R<BookDetails> {
        let slug = segment(path(key, Self::BASE, "/novel/")?)?;
        let novel = Self::json(&format!("{API}/novels/{slug}"))?;
        let mut genres = labels(&novel["tags"], "name")?;
        if let Some(first) = optional(string(&novel, "category_name")) {
            genres.retain(|v| v != &first);
            genres.insert(0, first);
        }
        Ok(BookDetails {
            key: key.to_owned(),
            title: required(string(&novel, "title"))?,
            author: optional(string(&novel, "author")).filter(|v| v != "غير محدد"),
            description: optional(string(&novel, "description")),
            cover_url: Self::cover(string(&novel, "cover_image")),
            status: status(string(&novel, "status")), genres,
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let slug = segment(path(key, Self::BASE, "/novel/")?)?;
        let data = Self::json(&format!("{API}/novels/{slug}/chapters?page={n}&limit=100"))?;
        let mut chapters = Vec::new();
        let mut times = Vec::new();
        for (i, row) in array(&data["chapters"])?.iter().enumerate() {
            let chapter = segment(string(row, "slug"))?;
            let order = number(&scalar(&row["chapter_number"]))
                .unwrap_or(((n as usize - 1) * 100 + i + 1) as f32);
            chapters.push(ChapterItem {
                key: Self::key(&format!("/novel/{slug}/chapter/{chapter}"))?,
                title: optional(string(row, "title")).unwrap_or_else(|| format!("الفصل {order}")),
                number: Some(order), date_upload: None,
            });
            times.push(string(row, "created_at").to_owned());
        }
        dates(&mut chapters, &times, None)?;
        ordered(&mut chapters);
        chapter_page(chapters, more(&data, n, false))
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (slug, part) = path(key, Self::BASE, "/novel/")?.split_once("/chapter/").ok_or(INVALID)?;
        let data = Self::json(&format!("{API}/chapters/{}/{}", segment(slug)?, segment(part)?))?;
        public_chapter(&data)?;
        let content = string(&data, "content");
        if !content.is_empty() { return prose::<Self>(key, content); }
        body::<Self>(key, &Self::get(key)?.body, &[".chapter-content", "[itemprop='text']"], "", "")
    }
}

const API: &str = "https://api.riwayatarab.com/api";

fn more(root: &Value, n: u32, fallback: bool) -> bool {
    let paging = &root["pagination"];
    flag(&paging["hasNext"]).or_else(|| {
        let current = scalar(&paging["currentPage"]).parse::<u32>().unwrap_or(n);
        Some(current < scalar(&paging["totalPages"]).parse::<u32>().ok()?)
    }).unwrap_or(fallback)
}

export_extended_source!(Source<Novel>);

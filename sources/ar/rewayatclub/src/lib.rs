// Adapted from IReader-extensions, sources/ar/rewayatclub.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.rewayatclub";
    const NAME: &'static str = "Rewayat Club";
    const BASE: &'static str = "https://rewayat.club";
    const DESCRIPTION: &'static str = "نادي الروايات";
    const API: &'static [&'static str] = &["https://api.rewayat.club"];
    const ROWS: bool = false;
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "أحدث فصول الأسبوع"), ("novels", "جميع الروايات"),
    ];

    fn filters() -> Vec<FilterDef> {
        vec![
            select("sort", "الترتيب", &[
                "عدد الفصول (تنازلي)", "عدد الفصول (تصاعدي)", "الاسم (أ-ي)", "الاسم (ي-أ)",
            ]),
            select("category", "الفئات", &["جميع الروايات", "مترجمة", "مؤلفة", "مكتملة"]),
        ]
    }

    fn catalog(feed: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let path = if feed == "latest" && fields.is_empty() {
            format!("{HOST}/api/chapters/weekly/list/?page={n}")
        } else {
            let category = match choice(fields, "category") {
                Some("مترجمة") => 1,
                Some("مؤلفة") => 2,
                Some("مكتملة") => 3,
                _ => 0,
            };
            let order = match choice(fields, "sort") {
                Some("عدد الفصول (تصاعدي)") => "num_chapters",
                Some("الاسم (أ-ي)") => "english",
                Some("الاسم (ي-أ)") => "-english",
                _ => "-num_chapters",
            };
            let term = query.map(|q| format!("&search={}", encode(q))).unwrap_or_default();
            format!("{HOST}/api/novels/?type={category}&ordering={order}&page={n}{term}")
        };
        let data = Self::json(&path)?;
        let mut books = Vec::new();
        for row in array(&data["results"])? {
            let item = if row["novel"].is_object() { &row["novel"] } else { row };
            let Ok(slug) = segment(string(item, "slug")) else { continue };
            let Some(title) = optional(string(item, "arabic")) else { continue };
            let cover_url = ["poster_url", "poster"].iter().find_map(|k| {
                let poster = optional(string(item, k))?;
                if poster.contains("://") || poster.starts_with("//") {
                    Self::cover(&poster)
                } else {
                    Self::cover(&format!("{HOST}/{}", poster.trim_start_matches('/')))
                }
            });
            books.push(BookItem {
                key: Self::key(&format!("/novel/{slug}"))?, title, cover_url, author: None,
            });
        }
        Ok(book_page(books, !string(&data, "next").is_empty()))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let mut info = details::<Self>(key, html, Info {
            title: "h1.primary--text span, h1",
            author: ".novel-author",
            summary: "div.text-pre-line span",
            genres: ".v-slide-group__content a",
            cover: "meta[property='og:image'], .novel-cover img",
            ..Info::default()
        })?;
        info.status = values(&Node::parse(html)?, ".v-slide-group__content span.v-chip__content")?
            .iter().find_map(|s| status(s));
        Ok(info)
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let slug = segment(path(key, Self::BASE, "/novel/")?)?;
        let data = Self::json(&format!("{HOST}/api/chapters/{slug}/?ordering=number&page={n}"))?;
        let mut chapters = Vec::new();
        for row in array(&data["results"])? {
            let value = scalar(&row["number"]);
            if !digits(&value) { return Err(INVALID.into()); }
            chapters.push(ChapterItem {
                key: Self::key(&format!("/novel/{slug}/{value}"))?,
                title: optional(string(row, "title")).unwrap_or_else(|| format!("الفصل {value}")),
                number: number(&value), date_upload: None,
            });
        }
        chapter_page(chapters, !string(&data, "next").is_empty())
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (slug, id) = path(key, Self::BASE, "/novel/")?.split_once('/').ok_or(INVALID)?;
        if !digits(id) { return Err(INVALID.into()); }
        let row = Self::json(&format!("{HOST}/api/chapters/{}/{id}/", segment(slug)?))?;
        public_chapter(&row)?;
        let mut parts = Vec::new();
        for value in array(&row["content"])? {
            if let Some(line) = value.as_str() {
                parts.push(line);
            } else if value.is_array() {
                parts.extend(array(value)?.iter().filter_map(Value::as_str));
            }
            if parts.len() > 8192 { return Err(LIMIT.into()); }
        }
        prose::<Self>(key, &parts.join("\n"))
    }
}

const HOST: &str = "https://api.rewayat.club";

export_extended_source!(Source<Novel>);

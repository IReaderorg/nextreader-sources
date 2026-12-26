// Adapted from IReader-extensions, sources/ar/novltime.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.novltime";
    const NAME: &'static str = "NovelTime";
    const BASE: &'static str = "https://novltime.com";
    const DESCRIPTION: &'static str = "نوفل تايم";
    const ROWS: bool = false;
    const CURSORS: bool = true;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "الأحدث"), ("popular", "الأكثر شعبية"), ("rating", "الأعلى تقييمًا"),
    ];

    fn filters() -> Vec<FilterDef> {
        vec![
            select("sort", "الترتيب", &["الأحدث", "الأكثر شعبية", "الأعلى تقييمًا"]),
            select("genre", "التصنيف", GENRES),
        ]
    }

    fn catalog(feed: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let path = if let Some(q) = query {
            format!("/api/v1/search?q={}&limit=30", encode(q))
        } else {
            let sort = Self::FEEDS.iter().find(|f| Some(f.1) == choice(fields, "sort"))
                .map_or(feed, |f| f.0);
            let genre = GENRES.iter().position(|v| Some(*v) == choice(fields, "genre"))
                .and_then(|i| GENRE_KEYS.get(i)).filter(|g| !g.is_empty())
                .map(|g| format!("&genre={g}")).unwrap_or_default();
            format!("/api/v1/novels?limit=30&sort={sort}{genre}")
        };
        let (data, more) = cursor_page(&path, n, query.is_some())?;
        let mut books = Vec::new();
        for row in array(&data)? {
            let Ok(slug) = segment(string(row, "slug")) else { continue };
            books.push(BookItem {
                key: Self::key(&format!("/ar/novel/{slug}{}", suffix(row, "novelId")?))?,
                title: optional(string(row, "title")).unwrap_or_else(|| slug.to_owned()),
                cover_url: cover(row), author: None,
            });
        }
        Ok(book_page(books, more))
    }

    fn details(key: &str) -> R<BookDetails> {
        let (slug, _) = parts(key, "novelId")?;
        segment(slug)?;
        let result = Self::json(&format!("/api/v1/novels/{slug}"))?;
        let row = &result["data"];
        let title = optional(string(row, "title")).unwrap_or_else(|| slug.to_owned());
        let alternatives = labels(&row["alternativeTitles"], "title")?;
        let mut description = Vec::new();
        if let Some(value) = optional(string(row, "descriptionLong"))
            .or_else(|| optional(string(row, "descriptionShort")))
        {
            description.push(value);
        }
        if !alternatives.is_empty() {
            description.push(format!("الأسماء البديلة: {}", alternatives.join(" / ")));
        }
        if let Some(count) = row["stats"]["chapterCount"].as_u64().filter(|v| *v > 0) {
            description.push(format!("عدد الفصول: {count}"));
        }
        let author = optional(string(row, "author")).or_else(|| {
            let html = Self::get(&format!("/ar/novel/{slug}")).ok()?;
            text(&Node::parse(&html.body).ok()?, "a[href*='/ar/u/']").ok()?
        });
        Ok(BookDetails {
            key: key.to_owned(), title, author, description: optional(&description.join("\n\n")),
            cover_url: cover(row), genres: labels(&row["genres"], "name")?,
            status: status(string(row, "completionStatus")),
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let (slug, id) = parts(key, "novelId")?;
        segment(slug)?;
        let id = match id {
            Some(id) => id.to_owned(),
            None => {
                let info = Self::json(&format!("/api/v1/novels/{slug}"))?;
                checked(&scalar(&info["data"]["id"]))?.to_owned()
            }
        };
        let (data, more) = cursor_page(
            &format!("/api/v1/novels/{id}/chapters/published?limit=200&sort=asc"), n, false,
        )?;
        let mut chapters = Vec::new();
        for row in array(&data)? {
            let part = segment(string(row, "slug"))?;
            let order = number(&scalar(&row["order"]));
            let title = optional(string(row, "title")).unwrap_or_else(|| {
                order.map_or_else(|| part.to_owned(), |v| format!("الفصل {v}"))
            });
            chapters.push(ChapterItem {
                key: Self::key(&format!(
                    "/ar/novel/{slug}/chapter/{part}{}", suffix(row, "chapterId")?,
                ))?,
                title, number: order, date_upload: None,
            });
        }
        chapter_page(chapters, more)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (path, id) = parts(key, "chapterId")?;
        let (slug, part) = path.split_once("/chapter/").ok_or(INVALID)?;
        segment(slug)?;
        segment(part)?;
        if let Some(id) = id {
            let result = Self::json(&format!("/api/v1/chapters/{id}"))?;
            let row = &result["data"];
            public_chapter(row)?;
            if row["contentJson"].is_array() {
                let blocks = array(&row["contentJson"])?.iter()
                    .filter_map(|v| optional(string(v, "text")))
                    .map(|text| Part::Text { text }).collect::<Vec<_>>();
                if !blocks.is_empty() { return Ok(blocks); }
            }
            if let Some(content) = optional(string(row, "content")) {
                return prose::<Self>(key, &content);
            }
        }
        let page = Self::get(&format!("/ar/novel/{slug}/chapter/{part}"))?;
        body::<Self>(key, &page.body, &[".chapter-body", "article"], "", "nav, footer")
    }
}

const GENRES: &[&str] = &[
    "الكل", "أكشن", "مغامرة", "كوميديا", "دراما", "فانتازيا", "تاريخي",
    "رعب", "ليت-آر بي جي", "غموض", "خيال علمي", "شرائح الحياة", "نظام",
    "إثارة", "حضرية", "ووكسيا", "شيانكسيا",
];
const GENRE_KEYS: &[&str] = &[
    "", "action", "adventure", "comedy", "drama", "fantasy", "historical",
    "horror", "litrpg", "mystery", "scifi", "sliceoflife", "system",
    "thriller", "urban", "wuxia", "xianxia",
];

fn cover(row: &Value) -> Option<String> {
    Novel::cover(string(row, "coverURL")).or_else(|| Novel::cover(string(row, "coverUrl")))
}

fn checked(id: &str) -> R<&str> {
    if id.is_empty() || id.len() > 128
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(INVALID.into());
    }
    Ok(id)
}

fn suffix(row: &Value, name: &str) -> R<String> {
    let id = scalar(&row["id"]);
    if id.is_empty() { return Ok(String::new()); }
    Ok(format!("?{name}={}", checked(&id)?))
}

fn parts<'a>(key: &'a str, field: &str) -> R<(&'a str, Option<&'a str>)> {
    let (base, id) = if let Some((base, query)) = key.split_once('?') {
        let (name, value) = query.split_once('=').ok_or(INVALID)?;
        if name != field { return Err(INVALID.into()); }
        (base, Some(checked(value)?))
    } else {
        (key, None)
    };
    Ok((path(base, Novel::BASE, "/ar/novel/")?, id))
}

// ABI 1 sends numeric page indices. The host can remember opaque cursors
// for this request path. On older hosts and cache misses replay only a
// bounded prefix, never report a truncated chapter catalog as complete.
fn cursor_page(path: &str, n: u32, search: bool) -> R<(Value, bool)> {
    use nextreader_source_sdk::{capabilities::PAGINATION, host::pagination};

    let cache = PAGINATION.supported();
    let mut next = String::new();
    let mut seen = BTreeSet::new();
    let mut start = 1;
    if cache && let Ok(Some(cursor)) = pagination::resume(path, n)
        && n > 1 && !cursor.is_empty() && cursor.len() <= 1024
    {
        start = n;
        next = format!("&cursor={}", encode(&cursor));
        seen.insert(cursor);
    }
    if n - start >= 4 { return Err(LIMIT.into()); }
    for index in start..=n {
        let mut root = Novel::json(&format!("{path}{next}"))?;
        let meta = if search { &root["data"] } else { &root["meta"] };
        let rows = if search { &root["data"]["items"] } else { &root["data"] };
        let more = flag(&meta["hasMore"]).unwrap_or(false);
        if array(rows)?.is_empty() && more { return Err(INVALID.into()); }
        if more {
            let cursor = required(string(meta, "nextCursor"))?;
            if cursor.len() > 1024 || !seen.insert(cursor.clone()) { return Err(INVALID.into()); }
            if cache { let _ = pagination::remember(path, index + 1, &cursor); }
            next = format!("&cursor={}", encode(&cursor));
        }
        if index == n {
            let data = if search { root["data"]["items"].take() } else { root["data"].take() };
            return Ok((data, more));
        }
        if !more { return Err(OFFLINE.into()); }
    }
    Err(INVALID.into())
}

export_extended_source!(Source<Novel>);

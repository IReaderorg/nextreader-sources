// Adapted from IReader-extensions, sources/ar/linovels.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.linovels";
    const NAME: &'static str = "Linovels";
    const BASE: &'static str = "https://linovels.com";
    const DESCRIPTION: &'static str = "مملكة الروايات";
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "أحدث الروايات"), ("completed", "مكتملة"), ("popular", "الأكثر رواجاً"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        if matches!(feed, "completed" | "popular") {
            if n != 1 { return Err(INVALID.into()); }
            let label = if feed == "completed" { "Completed" } else { "hot" };
            let html = Self::get(&format!("/search/label/{label}/"))?.body;
            let mut list = cards::<Self>(&html, "a.zm-cc", "", "span.zm-cc-t", "img")?;
            list.retain(|v| !v.key.contains("-chapter-"));
            return Ok(book_page(list, false));
        }
        let start = 1 + (n - 1) * 20;
        let endpoint = match query {
            Some(q) => format!("{FEED}?alt=json&max-results=20&start-index={start}&q={}", encode(q)),
            None => format!("{FEED}/-/Series?alt=json&max-results=20&start-index={start}"),
        };
        let data = Self::json(&endpoint)?;
        let rows = entries(&data)?;
        let mut books = Vec::new();
        for row in rows {
            if query.is_some() && !objects(&row["category"])?.iter()
                .any(|v| string(v, "term").eq_ignore_ascii_case("series"))
            {
                continue;
            }
            let Some(title) = optional(string(&row["title"], "$t")) else { continue };
            let Some(key) = alternate(row) else { continue };
            books.push(BookItem {
                key, title, author: author(row),
                cover_url: Self::cover(string(&row["media$thumbnail"], "url")),
            });
        }
        let more = count(&data).is_some_and(|count| (start - 1) + (rows.len() as u32) < count);
        let mut page = book_page(books, more);
        if !rows.is_empty() && more { page.has_next_page = true; }
        Ok(page)
    }

    fn details(key: &str) -> R<BookDetails> {
        let mut item = Self::book_html(key, &Self::get(key)?.body)?;
        let query = format!("{FEED}?alt=json&max-results=10&q={}", encode(&item.title));
        if let Ok(data) = Self::json(&query) && let Ok(rows) = entries(&data)
            && let Some(entry) = rows.iter().find(|v| alternate(v).as_deref() == Some(key))
        {
            item.author = author(entry);
        }
        Ok(item)
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let doc = Node::parse(html)?;
        let genres = values(&doc, LABELS)?;
        let state = genres.iter().find_map(|s| status(s));
        let description = values(&doc, "p")?.into_iter().find(|s| {
            s.chars().count() > 80 && !["جميع الحقوق", "سياسة الخصوصية", "اشترك", "Linovels"]
                .iter().any(|marker| s.contains(*marker))
        });
        Ok(BookDetails {
            key: key.to_owned(), title: text(&doc, "h1")?.ok_or(INVALID)?,
            cover_url: artwork::<Self>(&doc, "meta[property='og:image'], img[data-src*='/uploads/']")?,
            description, author: None, genres, status: state,
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let html = Self::get(key)?.body;
        let doc = Node::parse(&html)?;
        let label = doc.select(LABELS)?.into_iter().rev().find_map(|a| {
            if GENERIC.contains(&a.text().trim().to_lowercase().as_str()) { return None; }
            let href = a.attr("href")?;
            let (_, label) = href.split_once("/search/label/")?;
            segment(label.split('?').next()?.trim_end_matches('/')).ok().map(str::to_owned)
        }).or(text(&doc, "h1")?.map(|s| encode(&s))).ok_or(OFFLINE)?;
        let base = format!("{FEED}/-/{label}?alt=json&max-results=150&start-index=");
        let data = Self::json(&format!("{base}1"))?;
        let rows = entries(&data)?;
        let total = count(&data).unwrap_or(rows.len() as u32);
        if total > 10_000 || (n - 1) * 150 >= total && n != 1 { return Err(LIMIT.into()); }
        let mut chapters = chapter_rows(rows)?;
        // Blogger delivers newest posts first. Request windows from the back
        // so the assembled catalog stays in reading order across pages.
        if total > 150 {
            let from_end = total - ((n - 1) * 150);
            let start = from_end.saturating_sub(150) + 1;
            if start != 1 {
                let window = Self::json(&format!("{base}{start}"))?;
                if count(&window).is_some_and(|v| v != total) { return Err(OFFLINE.into()); }
                chapters = chapter_rows(entries(&window)?)?;
            } else {
                chapters = chapter_rows(&rows[..rows.len().min(from_end as usize)])?;
            }
        }
        if n == 1 && chapters.is_empty() && total <= 150 {
            for link in doc.select("a[href*='-chapter-']")? {
                if let Some(href) = link.attr("href") && let Ok(url) = Self::key(&href)
                    && let Some(item) = chapter(url, "")
                {
                    chapters.push(item);
                }
            }
            if chapters.is_empty() {
                let title = text(&doc, "h1")?.ok_or(OFFLINE)?;
                let data = Self::json(&format!(
                    "{FEED}?alt=json&max-results=150&start-index=1&q={}", encode(&title),
                ))?;
                if count(&data).is_some_and(|v| v > 150) { return Err(LIMIT.into()); }
                let prefix = format!("{}-chapter-", key.trim_end_matches('/'));
                chapters = chapter_rows(entries(&data)?)?;
                chapters.retain(|v| v.key.starts_with(&prefix));
            }
        }
        ordered(&mut chapters);
        chapter_page(chapters, n * 150 < total)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let slug = segment(path(key, Self::BASE, "/")?)?;
        let url = format!("/wp-json/wp/v2/posts?slug={slug}&_fields=slug,title,content");
        match Self::json(&url) {
            Ok(raw) => {
                if let Some(row) = array(&raw)?.first() {
                    let content = &row["content"];
                    if flag(&content["protected"]) == Some(true) { return Err(DENIED.into()); }
                    if let Some(html) = optional(string(content, "rendered")) {
                        approval(&html)?;
                        return project::<Self>(key, &html, "nav, .ad, .adsbygoogle");
                    }
                }
            }
            Err(e) if e == "source.removed" => (),
            Err(e) => return Err(e),
        }
        let html = Self::get(key)?.body;
        approval(&html)?;
        body::<Self>(key, &html, &["article", "main"], "", "nav, footer, textarea, .ad, [hidden]")
    }
}

const FEED: &str = "/feeds/posts/default";
const LABELS: &str = "a[href*='/search/label/']";
const GENERIC: &[&str] = &[
    "series", "chapter", "novel", "web novel", "webnovel",
    "ongoing", "completed", "hiatus", "new", "hot",
    "جديدة", "مكتملة", "مستمرة", "رائجة", "جديدة مكتملة",
    "action", "adventure", "comedy", "drama", "fantasy", "horror",
    "mystery", "romance", "sci-fi", "slice of life", "supernatural",
    "tragedy", "historical", "martial arts", "xianxia", "wuxia",
    "reincarnation", "magic", "apocalypse", "harem", "school life",
    "china", "korea", "japan", "japanese", "chinese", "korean",
    "أكشن", "مغامرة", "كوميديا", "دراما", "فانتازيا", "خيال",
    "رعب", "غموض", "رومانسي", "خيال علمي", "حريم", "مدرسة",
];

fn count(data: &Value) -> Option<u32> {
    scalar(&data["feed"]["openSearch$totalResults"]["$t"]).parse().ok()
}

fn objects(value: &Value) -> R<&[Value]> {
    if value.is_null() { return Ok(&[]); }
    if value.is_object() { return Ok(std::slice::from_ref(value)); }
    array(value)
}

fn entries(data: &Value) -> R<&[Value]> {
    if !data["feed"].is_object() { return Err(INVALID.into()); }
    objects(&data["feed"]["entry"])
}

fn alternate(row: &Value) -> Option<String> {
    let link = objects(&row["link"]).ok()?.iter().find(|v| string(v, "rel") == "alternate")?;
    Novel::key(string(link, "href")).ok()
}

fn author(row: &Value) -> Option<String> {
    let item = objects(&row["author"]).ok()?.first()?;
    optional(string(&item["name"], "$t"))
}

fn chapter(key: String, title: &str) -> Option<ChapterItem> {
    let lower = title.to_lowercase();
    let value = lower.split_once("chapter").or_else(|| title.split_once("الفصل"))
        .or_else(|| key.split_once("-chapter-"))?.1;
    let number = first_number(value)?;
    Some(ChapterItem {
        key, title: format!("الفصل {number}"), number: Some(number), date_upload: None,
    })
}

fn chapter_rows(rows: &[Value]) -> R<Vec<ChapterItem>> {
    let mut chapters = Vec::new();
    let mut times = Vec::new();
    for row in rows {
        if let Some(key) = alternate(row) && let Some(item) = chapter(key, string(&row["title"], "$t")) {
            chapters.push(item);
            times.push(string(&row["published"], "$t").to_owned());
        }
    }
    dates(&mut chapters, &times, None)?;
    Ok(chapters)
}

fn approval(html: &str) -> R<()> {
    if ["قارئا عاديا", "قارئاً عادياً", "قارئ عادي", "انتظر دقائق", "أعد المحاولة", "اعد المحاوله"]
        .iter().any(|word| html.contains(*word))
    {
        return Err("source.verification".into());
    }
    Ok(())
}

export_extended_source!(Source<Novel>);

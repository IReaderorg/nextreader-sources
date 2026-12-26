// Adapted from IReader-extensions, sources/ar/sunovels.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.sunovels";
    const NAME: &'static str = "Sunovels";
    const BASE: &'static str = "https://sunovels.com";
    const DESCRIPTION: &'static str = "روايات عربية مترجمة";
    const PAGES: &'static [Action] = DETAILS;

    fn filters() -> Vec<FilterDef> {
        vec![
            select("status", "الحالة", &["الكل", "مكتمل", "جديد", "مستمر"]),
            select("category", "التصنيف", &[
            "الكل", "Wuxia", "Xianxia", "XUANHUAN", "أصلية", "أكشن", "إثارة",
            "إنتقال الى عالم أخر", "إيتشي", "الخيال العلمي", "بوليسي", "تاريخي",
            "تقمص شخصيات", "جريمة", "جوسى", "حريم", "حياة مدرسية", "خارقة للطبيعة",
            "خيالي", "دراما", "رعب", "رومانسي", "سحر", "سينن", "شريحة من الحياة",
            "شونين", "غموض", "فنون القتال", "قوى خارقة", "كوميدى", "مأساوي",
            "ما بعد الكارثة", "مغامرة", "ميكا", "ناضج", "نفسي", "فانتازيا",
            "رياضة", "ابراج", "الالهة", "شياطين", "السفر عبر الزمن", "رواية صينية",
            "رواية ويب", "لايت نوفل", "كوري", "+18", "إيسكاي", "ياباني", "مؤلفة"
            ]),
        ]
    }

    fn catalog(_: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let href = if let Some(q) = query {
            if n != 1 { return Err(INVALID.into()); }
            format!("/search?title={}", encode(q).replace("%20", "+"))
        } else {
            let mut url = format!("/library?page={}", n - 1);
            if let Some(genre) = choice(fields, "category").filter(|v| *v != "الكل") {
                url.push_str(&format!("&category={}", encode(genre).replace("%20", "+")));
            }
            match choice(fields, "status") {
                Some("مكتمل") => url.push_str("&status=Completed"),
                Some("جديد") => url.push_str("&status=New"),
                Some("مستمر") => url.push_str("&status=Ongoing"),
                _ => {}
            }
            url
        };
        let html = Self::get(&href)?.body;
        let mut books = cards::<Self>(&html, "li.list-item a[href*='/novel/']", "", "h4, h3", "img")?;
        let doc = Node::parse(&html)?;
        // Some list images contain only a placeholder. Public hydration data
        // binds each actual cover to a novel path, independent of list order.
        if books.iter().any(|b| b.cover_url.as_ref().is_none_or(|s| s.contains("/placeholder.gif"))) {
            let mut covers = std::collections::BTreeMap::new();
            for script in doc.select("script")? {
                let text = script.text().replace("\\\"", "\"");
                for part in text.split("\"href\":\"/novel/").skip(1).take(512) {
                    let Some((slug, tail)) = part.split_once('"') else { continue };
                    let row = tail.split('}').next().unwrap_or_default();
                    if row.len() > 4096 { continue; }
                    if let Some((_, rest)) = row.split_once("\"src\":\"/uploads/")
                        && let Some((file, _)) = rest.split_once('"')
                        && let Some(art) = Self::cover(&format!("/uploads/{file}"))
                    {
                        covers.insert(format!("{}/novel/{slug}", Self::BASE), art);
                    }
                }
            }
            for book in &mut books {
                if book.cover_url.as_ref().is_none_or(|s| s.contains("/placeholder.gif")) {
                    book.cover_url = covers.get(&book.key).cloned();
                }
            }
        }
        let more = query.is_none()
            && doc.select_first("ul.pagination li.next:not(.disabled) a[aria-disabled=false]")?.is_some();
        Ok(book_page(books, more))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        segment(path(key, Self::BASE, "/novel/")?)?;
        let doc = Node::parse(html)?;
        let raw = attr(&doc, "meta[property='og:title']", "content")?.ok_or(INVALID)?;
        let name = raw.strip_prefix("رواية ").unwrap_or(&raw);
        let title = name.rsplit_once(' ').filter(|(_, s)| digits(s)).map_or(name, |(t, _)| t);
        Ok(BookDetails {
            key: key.into(), title: required(title)?, author: None,
            description: attr(&doc, "meta[name=description]", "content")?,
            cover_url: artwork::<Self>(&doc, "meta[property='og:image']")?,
            genres: values(&doc, "a[href*='category']")?, status: status(&doc.text()),
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let slug = segment(path(key, Self::BASE, "/novel/")?)?;
        let load = |i| Self::get(&format!("/novel/{slug}?activeTab=chapters&page={i}"));
        let first = load(0)?;
        let doc = Node::parse(&first.body)?;
        let total = values(&doc, "ul.pagination a[aria-label^=Page]")?.iter()
            .filter_map(|s| s.parse::<u32>().ok()).max().unwrap_or(1);
        if total > 100 || n > total { return Err(LIMIT.into()); }
        let mut rows = chapter_rows(&first.body, key)?;
        let descending = rows.first().and_then(|c| c.number) > rows.last().and_then(|c| c.number);
        let page = if descending { total - n } else { n - 1 };
        if page > 0 { rows = chapter_rows(&load(page)?.body, key)?; }
        rows.sort_by(|a, b| a.number.partial_cmp(&b.number).unwrap_or(std::cmp::Ordering::Equal));
        chapter_page(rows, n < total)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        if !path(key, Self::BASE, "/novel/")?.contains('/') { return Err(INVALID.into()); }
        let html = Self::get(key)?.body;
        let mut pages = body::<Self>(key, &html, &["div.chapter-content", "section.page-in.content-wrap"],
            "h2", ".d-none, nav, script, style")?;
        pages.retain(|p| !matches!(p, Part::Text { text } if text.contains("شمس الروايات")
            || text.to_ascii_lowercase().contains("tahtoh") || text.starts_with('©')));
        Ok(pages)
    }
}
fn chapter_rows(html: &str, key: &str) -> R<Vec<ChapterItem>> {
    let prefix = format!("{}/", key.trim_end_matches('/'));
    let fields = [("", "href"), ("", "title"), ("strong.chapter-title", "")];
    let mut chapters = Vec::new();
    for row in utilities::html_rows(html, "ul.chaptersList a[href]", &fields, 10_000)? {
        let url = Novel::key(field(&row, 0))?;
        let Some(tail) = url.strip_prefix(&prefix) else { continue };
        let n = number(tail.split('?').next().unwrap_or_default().trim_end_matches('/'));
        let title = optional(field(&row, 1)).or_else(|| optional(field(&row, 2))).ok_or(INVALID)?;
        chapters.push(ChapterItem { key: url, title, number: n, date_upload: None });
    }
    Ok(chapters)
}

export_extended_source!(Source<Novel>);

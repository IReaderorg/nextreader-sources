// Adapted from IReader-extensions, sources/ar/riwyat.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.riwyat";
    const NAME: &'static str = "Riwyat(cenele)";
    const BASE: &'static str = "https://cenele.com";
    const DESCRIPTION: &'static str = "روايات عربية";
    const PAGES: &'static [Action] = BOTH;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "الأحدث"), ("views", "الأكثر مشاهدة"), ("rating", "الأعلى تقييماً"),
        ("promoted", "الأكثر ترويجاً"), ("title", "أبجديًا"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        if let Some(q) = query {
            if n != 1 { return Err(INVALID.into()); }
            let data = Self::json(&format!(
                "/wp-admin/admin-ajax.php?action=nhv_manga_suggest&term={}", encode(q),
            ))?;
            let mut books = Vec::new();
            for row in array(&data["data"]["items"])? {
                let Ok(key) = Self::key(string(row, "url")) else { continue };
                if !is_work(&key) { continue; }
                let Some(title) = optional(string(row, "title")) else { continue };
                books.push(BookItem {
                    key, title, author: None, cover_url: Self::cover(string(row, "thumb")),
                });
            }
            return Ok(book_page(books, false));
        }
        let sort = if feed == "latest" { String::new() } else { format!("m_orderby={feed}&") };
        let html = Self::get(&format!("/cont/?{sort}paged={n}"))?.body;
        let link = ".nhv-library-card__title a";
        let mut books = cards::<Self>(&html, ".nhv-library-card", link, link, ".nhv-library-card__cover img")?;
        books.retain(|v| is_work(&v.key));
        let more = Node::parse(&html)?.select_first("a.next.page-numbers")?.is_some();
        Ok(book_page(books, more))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        details::<Self>(key, html, Info {
            title: "h1.nhv-novel-title, h1.entry-title",
            cover: ".nhv-novel-cover img", summary: ".nhv-novel-synopsis p",
            author: ".nhv-novel-meta a[href*='/cont-author/']",
            genres: ".nhv-novel-genres a", state: ".nhv-novel-status",
        })
    }

    fn index_html(key: &str, html: &str) -> R<ChapterPage> {
        if !is_work(key) { return Err(INVALID.into()); }
        let prefix = format!("{}/", key.trim_end_matches('/'));
        let mut rows = anchors::<Self>(html, "li.wp-manga-chapter", "a", "a")?;
        // A recent-chapters card can duplicate rows from the full list.
        let mut recent = std::collections::BTreeMap::new();
        for row in anchors::<Self>(html, ".nhv-novel-recent li.wp-manga-chapter", "a", "a")? {
            *recent.entry(row.key).or_insert(0_u32) += 1;
        }
        rows.retain_mut(|row| {
            if let Some(count) = recent.get_mut(&row.key) && *count > 0 {
                *count -= 1;
                return false;
            }
            if !row.key.starts_with(&prefix) { return false; }
            row.number = row.title.strip_prefix("الفصل").and_then(first_number);
            true
        });
        if rows.is_empty() || Node::parse(html)?.select_first("[data-has-more='true'], [data-has-more='1']")?.is_some() {
            return Err(OFFLINE.into());
        }
        ordered(&mut rows);
        chapter_page(rows, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        path(key, Self::BASE, "/cont/")?.split_once('/').ok_or(INVALID)?;
        body::<Self>(key, &Self::get(key)?.body, &[
            ".reading-content.current", ".reading-content-wrap.chapter-type-text",
        ], "h3.chapter-name", "nav, .hidden, [hidden], .ad, .adsbygoogle, .comments-area")
    }
}

fn is_work(key: &str) -> bool {
    path(key, Novel::BASE, "/cont/").and_then(segment).is_ok()
}

export_extended_source!(Source<Novel>);

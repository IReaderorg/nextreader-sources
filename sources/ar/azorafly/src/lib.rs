// Adapted from IReader-extensions, sources/ar/azorafly.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.azorafly";
    const NAME: &'static str = "AzoraFly";
    const BASE: &'static str = "https://azorafly.com";
    const DESCRIPTION: &'static str = "روايات عربية مترجمة";
    const API: &'static [&'static str] = &["https://api.azorafly.com"];
    const ROWS: bool = false;

    fn catalog(_: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        let q = query.map(|q| format!("&searchTerm={}", encode(q))).unwrap_or_default();
        let data = Self::json(&format!(
            "{HOST}/query?page={n}&perPage=18&view=archive&seriesType=NOVEL&orderBy=lastChapterAddedAt&orderDirection=desc{q}",
        ))?;
        let mut books = Vec::new();
        for row in array(&data["posts"])? {
            if !matches!(string(row, "seriesType"), "" | "NOVEL") { continue; }
            let Some(title) = optional(string(row, "postTitle")) else { continue };
            let id = scalar(&row["id"]);
            if !digits(&id) { continue; }
            let slug = segment(string(row, "slug")).unwrap_or(&id);
            books.push(BookItem {
                key: Self::key(&format!("/series/{slug}"))?, title, author: None,
                cover_url: Self::cover(string(row, "featuredImage")),
            });
        }
        let total = data["totalCount"].as_u64().unwrap_or_default();
        Ok(book_page(books, u64::from(n) * 18 < total))
    }

    fn details(key: &str) -> R<BookDetails> {
        let id = segment(path(key, Self::BASE, "/series/")?)?;
        let data = post(id)?;
        let row = &data["post"];
        let mut lines = Vec::new();
        if let Some(html) = optional(string(row, "postContent")) {
            lines.extend(project::<Self>(key, &html, "")?.into_iter().filter_map(|v| {
                if let Part::Text { text } = v { Some(text) } else { None }
            }));
        }
        if let Some(alt) = optional(string(row, "alternativeTitles")) {
            lines.push(format!("الأسماء البديلة: {alt}"));
        }
        Ok(BookDetails {
            key: key.to_owned(), title: required(string(row, "postTitle"))?,
            author: optional(string(row, "author"))
                .or_else(|| optional(string(&row["createdby"], "name"))),
            description: optional(&lines.join("\n\n")),
            cover_url: Self::cover(string(row, "featuredImage")),
            genres: labels(&row["genres"], "name")?,
            status: status(string(row, "seriesStatus")),
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let slug = segment(path(key, Self::BASE, "/series/")?)?;
        let id = post_id(slug)?;
        let skip = (n - 1) * 500;
        let data = chapter_list(&id, skip)?;
        let rows = array(&data["post"]["chapters"])?;
        let parent = rows.iter().find_map(|r| segment(string(&r["mangaPost"], "slug")).ok())
            .unwrap_or(slug);
        let mut chapters = Vec::new();
        for row in rows {
            let part = segment(string(row, "slug"))?;
            let value = number(&scalar(&row["number"]));
            let title = optional(string(row, "title")).unwrap_or_else(|| {
                value.map_or_else(|| part.to_owned(), |v| format!("الفصل {v}"))
            });
            chapters.push(ChapterItem {
                key: Self::key(&format!("/series/{parent}/{part}"))?,
                title, number: value, date_upload: None,
            });
        }
        let total = data["totalChapterCount"].as_u64().unwrap_or_default();
        chapter_page(chapters, u64::from(skip) + (rows.len() as u64) < total)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (url, id) = match key.split_once('?') {
            Some((url, query)) => (url, Some(query.strip_prefix("chapterId=").ok_or(INVALID)?)),
            None => (key, None),
        };
        let path = path(url, Self::BASE, "/series/")?;
        if let Some(id) = id { return chapter(url, id); }
        let Some((slug, part)) = path.split_once('/') else { return visible(url) };
        segment(slug)?;
        segment(part)?;
        // Keep public slugs as the chapter identity. Prefer the visible page
        // to resolving the whole series again on every chapter turn.
        match visible(url) {
            Err(e) if e == OFFLINE => (),
            result => return result,
        }
        let post = post_id(slug)?;
        for skip in [0, 500] {
            let data = chapter_list(&post, skip)?;
            let rows = array(&data["post"]["chapters"])?;
            for item in rows {
                let name = segment(string(item, "slug"))?;
                if Self::key(&format!("/series/{slug}/{name}"))? == url {
                    public_chapter(item)?;
                    return chapter(url, &scalar(&item["id"]));
                }
            }
            if u64::from(skip) + rows.len() as u64 >= data["totalChapterCount"].as_u64().unwrap_or(0) {
                return Err(OFFLINE.into());
            }
        }
        Err(LIMIT.into())
    }
}

const HOST: &str = "https://api.azorafly.com/api";

fn post(slug: &str) -> R<Value> {
    let name = if digits(slug) { "postId" } else { "postSlug" };
    let value = Novel::json(&format!("{HOST}/post?{name}={slug}"))?;
    if !matches!(string(&value["post"], "seriesType"), "" | "NOVEL") {
        return Err(OFFLINE.into());
    }
    Ok(value)
}

fn post_id(slug: &str) -> R<String> {
    if digits(slug) { return Ok(slug.to_owned()); }
    let id = scalar(&post(slug)?["post"]["id"]);
    if !digits(&id) { return Err(INVALID.into()); }
    Ok(id)
}

fn chapter_list(id: &str, skip: u32) -> R<Value> {
    Novel::json(&format!("{HOST}/chapters?postId={id}&skip={skip}&take=500&order=asc&view=archive"))
}

fn chapter(key: &str, id: &str) -> R<Vec<Part>> {
    if !digits(id) { return Err(INVALID.into()); }
    let response = Novel::json(&format!("{HOST}/chapter?chapterId={id}"))?;
    let row = &response["chapter"];
    public_chapter(row)?;
    project::<Novel>(key, string(row, "content"), "")
}

fn visible(key: &str) -> R<Vec<Part>> {
    let html = Novel::get(key)?.body;
    body::<Novel>(
        key, &html, &[".novel-reader-content", "div.prose", "[itemprop='articleBody']"],
        "", ".hidden, [hidden], nav",
    )
}

export_extended_source!(Source<Novel>);

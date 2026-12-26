// Adapted from IReader-extensions, sources/en/gutenberg.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://www.gutenberg.org";
const API: &str = "https://gutendex.com/books";

#[derive(Default)]
pub struct Gutenberg;

impl Site for Gutenberg {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.gutenberg".into(), name: "Project Gutenberg".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into(), "https://gutendex.com".into()],
            supports_latest: false, description: "Read novels from Project Gutenberg.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "popular".into(), label: "Popular".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "popular") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("popular", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn details(&self, key: &str) -> Result<BookDetails, String> {
        let id = book_id(key)?;
        let result = data(self, &format!("{API}/{id}/"))?;
        let info = metadata(&result, &self.definition())?;
        if info.key != key { return Err(INVALID.into()); }
        Ok(info)
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 { return Err(UNSUPPORTED.into()); }
        let (_, doc) = self.edition(book_id(key)?)?;
        let title = text(&doc, "#pg-header .title, h1.title, title")?.unwrap_or_default();
        let mut tag = "h2";
        let mut count = 1;
        for candidate in ["h2", "h3", "h1"] {
            let n = doc.select(candidate)?.into_iter().filter(|h| !boilerplate(&h.text())).count();
            if n > count { tag = candidate; count = n; }
        }
        let mut part = String::new();
        let mut list = Vec::new();
        for (index, node) in doc.select(tag)?.into_iter().enumerate() {
            let Some(label) = clean(&node.text()) else { continue };
            if boilerplate(&label) || title.split([':', ';', '|']).next()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case(&label)) { continue; }
            if divider(&label) { part = label; continue; }
            let name = if part.is_empty() { label } else { format!("{part} — {label}") };
            let mut entry = chapter(format!("{key}?nr_chapter={tag}-{index}"), name.chars().take(200).collect());
            entry.number = Some((list.len() + 1) as f32);
            list.push(entry);
        }
        if list.is_empty() {
            let mut entry = chapter(format!("{key}?nr_chapter=full"), "Full text".into());
            entry.number = Some(1.0);
            list.push(entry);
        }
        chapters(list, false)
    }

    fn content(&self, key: &str) -> Result<Vec<Part>, String> {
        let (book, selector) = split_key(key)?;
        let (url, doc) = self.edition(book_id(book)?)?;
        if selector == "full" {
            let body = doc.select_first("body")?.ok_or(INVALID)?;
            return prose(&body.outer_html(), &url, ORIGIN, "#pg-header, #pg-footer, .pg-boilerplate");
        }
        let (tag, index) = selector.split_once('-').ok_or(INVALID)?;
        if !matches!(tag, "h1" | "h2" | "h3") { return Err(INVALID.into()); }
        let index = index.parse::<usize>().map_err(|_| INVALID)?;
        let headings = doc.select(tag)?;
        if index >= headings.len() { return Err("source.stale".into()); }
        // Locate the original heading ordinal even when heading labels repeat.
        // Use serialized DOM boundaries so inline artwork keeps its reading order.
        let html = doc.outer_html();
        let mut tail = html.as_str();
        for heading in headings.iter().take(index) {
            let marker = heading.outer_html();
            tail = tail.split_once(&marker).ok_or(INVALID)?.1;
        }
        let first = headings[index].outer_html();
        let start = tail.find(&first).ok_or(INVALID)?;
        let mut section = &tail[start..];
        if let Some(next) = headings.get(index + 1) {
            let end = section[first.len()..].find(&next.outer_html()).ok_or(INVALID)?;
            section = &section[..first.len() + end];
        }
        let mut parts = prose(section, &url, ORIGIN, "#pg-footer, .pg-boilerplate")?;
        if let Some(i) = parts.iter().position(|part| matches!(
            part, Part::Text { text } if text.to_ascii_uppercase().contains("END OF THE PROJECT GUTENBERG")
        )) { parts.truncate(i); }
        if parts.is_empty() { return Err(UNAVAILABLE.into()); }
        Ok(parts)
    }
}

impl Gutenberg {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let filter = if query.is_empty() { "sort=popular".to_owned() }
            else { format!("search={}", encode(query).replace("%20", "+")) };
        let result = data(self, &format!("{API}/?languages=en&{filter}&page={page}"))?;
        let mut list = Vec::new();
        let def = self.definition();
        for item in array(&result["results"])? {
            if item["copyright"].as_bool() == Some(true) { continue; }
            let book = metadata(item, &def)?;
            list.push(BookItem { key: book.key, title: book.title, author: book.author, cover_url: book.cover_url });
        }
        let next = string(&result["next"]);
        books(list, !next.is_empty() && next != "null" && page < 100)
    }
}

fn book_id(key: &str) -> Result<u32, String> {
    key.strip_prefix("https://www.gutenberg.org/ebooks/").and_then(|n| n.parse().ok())
        .filter(|id| *id != 0).ok_or_else(|| DENIED.into())
}

// Accept the original IReader locator, but persist valid HTTPS document keys.
fn split_key(key: &str) -> Result<(&str, String), String> {
    if let Some((book, selector)) = key.split_once("?nr_chapter=") {
        return Ok((book, selector.to_owned()));
    }
    let (book, locator) = key.split_once('|').ok_or(INVALID)?;
    let (index, tag) = locator.split_once('|').ok_or(INVALID)?;
    Ok((book, if locator == "-1|full" { "full".into() } else { format!("{tag}-{index}") }))
}

fn metadata(row: &Value, def: &Definition<'_>) -> Result<BookDetails, String> {
    if row["copyright"].as_bool() == Some(true) { return Err(DENIED.into()); }
    let id = row["id"].as_u64().ok_or(INVALID)?;
    let key = format!("{ORIGIN}/ebooks/{id}");
    let author = row["authors"].as_array().into_iter().flatten()
        .filter_map(|a| clean(string(&a["name"]))).collect::<Vec<_>>().join(", ");
    let genres: Vec<_> = row["subjects"].as_array().into_iter().flatten()
        .filter_map(|s| clean(string(s))).collect();
    let description = clean(string(&row["summaries"][0]))
        .or_else(|| clean(&genres[..genres.len().min(4)].join("; ")));
    let cover_url = def.link(&key, string(&row["formats"]["image/jpeg"]), Use::Cover).ok();
    Ok(BookDetails {
        key, title: clean(string(&row["title"])).ok_or(INVALID)?,
        author: clean(&author), cover_url, description, genres, status: Some("Completed".into()),
    })
}

fn boilerplate(raw: &str) -> bool {
    let label = raw.trim().to_ascii_uppercase();
    label.is_empty() || label.contains("PROJECT GUTENBERG")
        || matches!(label.as_str(), "CONTENTS" | "TABLE OF CONTENTS")
        || ["*** START", "*** END", "TRANSCRIBER", "BY ", "TRANSLATED BY "]
            .iter().any(|prefix| label.starts_with(prefix))
}

fn divider(raw: &str) -> bool {
    let label = raw.trim_end_matches('.').to_ascii_uppercase();
    let Some((kind, n)) = label.split_once(' ') else { return false };
    matches!(kind, "PART" | "BOOK" | "VOLUME" | "SECTION" | "EPISODE")
        && !n.trim().is_empty() && n.trim().bytes().all(|b| b.is_ascii_digit() || b"IVXLCDM".contains(&b))
}

impl Gutenberg {
    fn edition(&self, id: u32) -> Result<(String, Node), String> {
        let first = format!("{ORIGIN}/cache/epub/{id}/pg{id}-images.html");
        match get(self, &first) {
            Ok(html) => Ok((first, Node::parse(&html)?)),
            Err(err) if err == REMOVED => {
                let fallback = format!("{ORIGIN}/cache/epub/{id}/pg{id}.html");
                let doc = Node::parse(&get(self, &fallback)?)?;
                Ok((fallback, doc))
            }
            Err(err) => Err(err),
        }
    }
}

export_extended_source!(Factory<Gutenberg>);

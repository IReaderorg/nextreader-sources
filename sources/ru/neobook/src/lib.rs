// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/ru/neobook (Neobook.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::{utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use};
use std::collections::BTreeSet;
use serde_json::Value;

const BASE: &str = "https://neobook.org";
const INVALID: &str = "source.invalid_response";
const ORDER: &[(&str, &str)] = &[
    ("Сначала популярные", "popular"),
    ("Сначала новые", "new"),
    ("В случайном порядке", "rand"),
];

#[derive(Default)]
pub struct Neobook;

impl Site for Neobook {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.ru.neobook".into(), name: "Neobook".into(),
            lang: "ru".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into(), "https://api.neobook.org".into()], supports_latest: false,
            description: "Neobook".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular()] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Сортировка".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let mut req = match action {
            Operation::Catalog(browse, page @ 1..=100, filters) => {
                let term = match browse {
                    Browse::Listing("popular") => String::new(),
                    Browse::Search(s) if !s.trim().is_empty() && s.len() <= 1024 =>
                        encode_query_component(s.trim()),
                    _ => return Err(INVALID.into()),
                };
                let sort = order(filters)?;
                let body = format!("version=4.4&uid=0&utoken=&resource=general&action=get_bundle&bundle=bundle_books&target=feed&page={page}&filter_category_id=0&filter_completed=-1&filter_search={term}&filter_tags=&filter_sort={sort}&filter_timeread=0-999999");
                let mut form = HostHttpRequest::post("https://api.neobook.org/", body);
                form.headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
                form
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if book_id(key).is_some() =>
                HostHttpRequest::get(key),
            Operation::Content(key) if episode(key).is_some() => HostHttpRequest::get(key),
            _ => return Err(INVALID.into()),
        };
        req.use_cookies = false;
        req.allow_redirects = false;
        Ok(req)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, _: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let data = json(response)?;
        let rows = data.pointer("/bundle_books/feed").and_then(Value::as_array).ok_or(INVALID)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let Some(title) = text(row, "title") else { continue };
            let Some(id) = text(row, "token").filter(|id| segment(id)) else { continue };
            if !seen.insert(id) { continue; }
            let key = format!("{BASE}/book/{id}/");
            books.push(BookItem { key, title: title.into(), author: None, cover_url: cover(def, row) });
        }
        let has_next_page = !books.is_empty() && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let row = book(response, key)?;
        let user = &row["user"];
        let full = [text(user, "firstname"), text(user, "lastname")].into_iter()
            .flatten().collect::<Vec<_>>().join(" ");
        let author = if full.is_empty() { text(user, "initials").map(str::to_owned) } else { Some(full) };
        let status = match value(&row["status"]) {
            Some(1) => Some("Ongoing".into()),
            Some(2) => Some("Completed".into()),
            Some(3) => Some("Hiatus".into()),
            Some(4) => Some("Cancelled".into()),
            _ => None,
        };
        let genres = row["tags"].as_array().into_iter().flatten()
            .filter_map(Value::as_str).map(str::to_owned).collect();
        let description = text(&row, "text").or_else(|| text(&row, "text_fix"))
            .map(|s| s.replace("<br>", "\n"));
        Ok(BookDetails {
            key: key.into(), title: text(&row, "title").ok_or(INVALID)?.into(),
            cover_url: cover(def, &row), author, description, genres, status,
        })
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let data = book(response, key)?;
        let id = book_id(key).ok_or(INVALID)?;
        let rows = data["chapters"].as_array().ok_or(INVALID)?;
        if rows.len() > 10_000 { return Err("source.limit".into()); }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, row) in rows.iter().enumerate() {
            if value(&row["access"]) != Some(1) || value(&row["status"]) != Some(1) { continue; }
            let chapter = text(row, "token").filter(|s| segment(s)).ok_or(INVALID)?;
            if !seen.insert(chapter) { continue; }
            let title = text(row, "title").map(str::to_owned).unwrap_or_else(|| format!("Глава {}", i + 1));
            let number = value(&row["sort"]).unwrap_or((i + 1) as u64) as f32;
            chapters.push(ChapterItem {
                key: format!("{BASE}/reader/?book={id}&chapter={chapter}"), title,
                number: Some(number), date_upload: None,
            });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let (_, wanted) = episode(key).ok_or(INVALID)?;
        let data = assignment(&response.body, "var data =")?;
        let source = data["chapters"].as_array().ok_or(INVALID)?.iter()
            .find(|row| text(row, "token") == Some(wanted)).ok_or("source.unavailable")?;
        if ["access", "status"].iter().any(|k| !source[*k].is_null() && value(&source[*k]) != Some(1)) {
            return Err("source.subscription".into());
        }
        let body = text(&source["data"], "html").ok_or("source.unavailable")?;
        let pages = utilities::chapter(body, key, ".ads, nav", &[BASE])?;
        if pages.is_empty() { return Err("source.unavailable".into()); }
        Ok(pages)
    }
}

fn order(filters: &[FilterValue]) -> Result<&'static str, String> {
    match filters {
        [] => Ok(ORDER[0].1),
        [field] if field.id == "sort" => ORDER.iter()
            .find(|(name, _)| *name == field.value.as_str()).map(|(_, code)| *code)
            .ok_or_else(|| INVALID.into()),
        _ => Err(INVALID.into()),
    }
}

fn json(response: &HostHttpResponse) -> Result<Value, String> {
    if response.body.len() > 2 * 1024 * 1024 { return Err("source.limit".into()); }
    serde_json::from_str(&response.body).map_err(|_| INVALID.into())
}

fn text<'a>(item: &'a Value, field: &str) -> Option<&'a str> {
    item[field].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn segment(s: &str) -> bool {
    !s.is_empty() && s.len() <= 384 && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

// The site's "token" values here are public book and chapter slugs, never user credentials.
fn book_id(key: &str) -> Option<&str> {
    key.strip_prefix("https://neobook.org/book/")?.strip_suffix('/').filter(|id| segment(id))
}

fn episode(key: &str) -> Option<(&str, &str)> {
    let (book, chapter) = key.strip_prefix("https://neobook.org/reader/?book=")?.split_once("&chapter=")?;
    (segment(book) && segment(chapter)).then_some((book, chapter))
}

fn value(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn cover(def: &Definition<'_>, row: &Value) -> Option<String> {
    let href = row.pointer("/attachment/image/m")?.as_str()?;
    def.link(BASE, href.trim(), Use::Cover).ok()
}

// Consume just the literal public JSON object. No JavaScript runs in the guest.
fn assignment(html: &str, marker: &str) -> Result<Value, String> {
    let (_, value) = html.split_once(marker).ok_or("source.unavailable")?;
    let mut stream = serde_json::Deserializer::from_str(value.trim_start()).into_iter::<Value>();
    let object = stream.next().ok_or(INVALID)?.map_err(|_| INVALID)?;
    if !object.is_object() || stream.byte_offset() > 2 * 1024 * 1024 { return Err(INVALID.into()); }
    Ok(object)
}

fn book(response: &HostHttpResponse, key: &str) -> Result<Value, String> {
    let data = assignment(&response.body, "var postData =")?;
    if text(&data, "token") != Some(book_id(key).ok_or(INVALID)?) { return Err(INVALID.into()); }
    Ok(data)
}

export_extended_source!(Factory<Neobook>);

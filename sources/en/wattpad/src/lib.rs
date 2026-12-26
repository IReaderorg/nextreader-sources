// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/wattpad (Wattpad.kt).

use nextreader_source_sdk::{
    capabilities::{HTML_ROWS, Capability},
    export_extended_source,
    host::{utilities},
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{article};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use};
use std::collections::BTreeSet;
use serde_json::Value;

const BASE: &str = "https://www.wattpad.com";
const INVALID: &str = "source.invalid_response";
const FIELDS: &str = "id,title,description,cover,url,user,completed,mature,tags,paidModel";

#[derive(Default)]
pub struct Wattpad;

impl Site for Wattpad {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.wattpad".into(), name: "Wattpad".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: false,
            description: "Wattpad".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing { id: "popular".into(), label: "Stories".into() }] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page @ 1..=100, []) => {
                let mut url = format!("{BASE}/v4/stories?limit=20&offset={}&fields=stories({FIELDS}),nextUrl", (page - 1) * 20);
                match browse {
                    Browse::Listing("popular") => {}
                    Browse::Search(s) if !s.trim().is_empty() && s.len() <= 512 => {
                        url.push_str("&query=");
                        url.push_str(&encode_query_component(s.trim()));
                    }
                    _ => return Err(INVALID.into()),
                }
                url
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) => {
                let id = story_id(key).ok_or(INVALID)?;
                format!("{BASE}/api/v3/stories/{id}?fields={FIELDS},parts(id,title,url,paid,locked,isPaid,isLocked)")
            }
            Operation::Content(key) if part_id(key).is_some() => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut req = HostHttpRequest::get(url);
        req.use_cookies = false;
        req.allow_redirects = false;
        Ok(req)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, _: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let data = json(response)?;
        let rows = data["stories"].as_array().ok_or(INVALID)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            if !public(row) { continue; }
            let Some(id) = number(&row["id"]) else { continue };
            let Some(title) = text(row, "title") else { continue };
            if !seen.insert(id) { continue; }
            let key = text(row, "url").filter(|url| story_id(url) == Some(id))
                .map(str::to_owned).unwrap_or_else(|| format!("{BASE}/story/{id}"));
            books.push(BookItem {
                key, title: title.into(), author: text(&row["user"], "name").map(str::to_owned),
                cover_url: cover(def, row),
            });
        }
        let has_next_page = text(&data, "nextUrl").is_some() && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let row = checked(response, key)?;
        let status = match row["completed"].as_bool() {
            Some(true) => Some("Completed".into()),
            Some(false) => Some("Ongoing".into()),
            None => None,
        };
        let genres = row["tags"].as_array().into_iter().flatten().filter_map(Value::as_str)
            .map(str::to_owned).collect();
        Ok(BookDetails {
            key: key.into(), title: text(&row, "title").ok_or(INVALID)?.into(),
            author: text(&row["user"], "name").map(str::to_owned),
            description: text(&row, "description").map(str::to_owned),
            cover_url: cover(def, &row), genres, status,
        })
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let data = checked(response, key)?;
        let parts = data["parts"].as_array().ok_or(INVALID)?;
        if parts.len() > 10_000 { return Err("source.limit".into()); }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, row) in parts.iter().enumerate() {
            if !public(row) { continue; }
            let Some(url) = text(row, "url") else { continue };
            let Some(id) = part_id(url) else { continue };
            if number(&row["id"]) != Some(id) || !seen.insert(id) { continue; }
            let title = text(row, "title").map(str::to_owned).unwrap_or_else(|| format!("Part {}", i + 1));
            chapters.push(ChapterItem {
                key: url.into(), title, number: Some((i + 1) as f32), date_upload: None,
            });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, _: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let rows = utilities::html_rows(
            &response.body, "article.story-part .part-content .panel-reading p[data-p-id]",
            &[("", "")], 10_000,
        )?;
        let mut pages = Vec::new();
        for row in rows {
            let [Some(value)] = row.as_slice() else { continue };
            let text = value.trim();
            if !text.is_empty() { pages.push(ChapterPageContent::Text { text: text.into() }); }
        }
        if pages.is_empty() { return Err("source.unavailable".into()); }
        Ok(pages)
    }
}

fn json(response: &HostHttpResponse) -> Result<Value, String> {
    if response.body.len() > 2 * 1024 * 1024 { return Err("source.limit".into()); }
    serde_json::from_str(&response.body).map_err(|_| INVALID.into())
}

fn text<'a>(item: &'a Value, field: &str) -> Option<&'a str> {
    item[field].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn story_id(url: &str) -> Option<u64> {
    path_id(url.strip_prefix("https://www.wattpad.com/story/")?)
}

fn part_id(url: &str) -> Option<u64> {
    path_id(url.strip_prefix("https://www.wattpad.com/")?)
}

fn path_id(path: &str) -> Option<u64> {
    if path.contains(['/', '#', '?']) { return None; }
    let id = path.split('-').next()?;
    let n = id.parse::<u64>().ok()?;
    (n > 0 && n.to_string() == id).then_some(n)
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok()).filter(|v| *v > 0)
}

fn public(row: &Value) -> bool {
    let model = &row["paidModel"];
    if !(model.is_null() || model.as_str().is_some_and(|s| s.trim().is_empty())) { return false; }
    ["paid", "locked", "isPaid", "isLocked", "mature"].iter().all(|field| {
        let v = &row[*field];
        v.is_null() || v.as_bool() == Some(false) || v.as_u64() == Some(0)
            || matches!(v.as_str(), Some("0" | "false"))
    })
}

fn checked(response: &HostHttpResponse, key: &str) -> Result<Value, String> {
    let row = json(response)?;
    if number(&row["id"]) != story_id(key) { return Err(INVALID.into()); }
    if !public(&row) { return Err("source.unavailable".into()); }
    Ok(row)
}

fn cover(def: &Definition<'_>, row: &Value) -> Option<String> {
    def.link(BASE, text(row, "cover")?, Use::Cover).ok()
}

export_extended_source!(Factory<Wattpad>);

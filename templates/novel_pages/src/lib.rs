// Adapted from IReader-extensions, sources/en/ (English novel sources).
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Optional operations for public HTML and JSON novel catalogs. Every guest
//! supplies its own routes, selectors, listing semantics and access checks.
pub use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability, DATES, HTML_ROWS},
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent as Part,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component as encode,
};
pub use nextreader_template_simple_html::factory::{
    Definition, Operation, Site, Use, novel::{cover, has_next, text},
};
pub use serde_json::{Value, json};
use std::collections::BTreeSet;

mod html;
pub use html::*;

pub const INVALID: &str = "source.invalid_response";
pub const LIMIT: &str = "source.limit";
pub const DENIED: &str = "source.permission";
pub const PAID: &str = "source.subscription";
pub const UNSUPPORTED: &str = "source.unsupported";
pub const REMOVED: &str = "source.removed";
pub const UNAVAILABLE: &str = "source.unavailable";

pub fn clean(value: &str) -> Option<String> {
    let v = value.trim();
    (!v.is_empty()).then(|| v.to_owned())
}

pub fn parse(body: &str) -> Result<Value, String> {
    if body.len() > 2 * 1024 * 1024 {
        return Err(LIMIT.into());
    }
    serde_json::from_str(body).map_err(|_| INVALID.into())
}

pub fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

pub fn array(value: &Value) -> Result<&[Value], String> {
    value.as_array().map(Vec::as_slice).ok_or_else(|| INVALID.into())
}

pub fn number(value: &Value) -> Option<f32> {
    value.as_f64().map(|n| n as f32)
        .or_else(|| string(value).parse().ok()).filter(|n| n.is_finite() && *n >= 0.0)
}

pub fn slug(value: &str) -> Result<&str, String> {
    if value.is_empty() || value.len() > 512 || matches!(value, "." | "..")
        || !value.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return Err(INVALID.into());
    }
    Ok(value)
}

pub fn public_key(origin: &str, value: &str) -> Result<String, String> {
    let raw = value.trim().split('#').next().unwrap_or_default();
    if raw.is_empty() {
        return Err(INVALID.into());
    }
    let upgraded = raw.strip_prefix("http://").map(|rest| format!("https://{rest}"));
    let url = nextreader_template_simple_html::address::resolve(
        origin, upgraded.as_deref().unwrap_or(raw),
    ).map_err(|_| DENIED)?;
    if url.strip_prefix(origin).is_none_or(|path| !path.starts_with('/') || path.len() < 2) {
        return Err(DENIED.into());
    }
    Ok(url)
}

pub fn request(url: &str, payload: Option<(&str, &str)>) -> HostHttpRequest {
    let mut request = if let Some((content_type, body)) = payload {
        let mut req = HostHttpRequest::post(url, body);
        req.headers.insert("content-type".into(), content_type.into());
        req
    } else {
        HostHttpRequest::get(url)
    };
    request.allow_redirects = false;
    request.use_cookies = false;
    request
}

pub fn send(req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
    let reply = nextreader_source_sdk::host::http::request(req)?;
    match reply.status {
        200 => Ok(reply),
        401 => Err("source.authentication".into()),
        402 => Err(PAID.into()),
        403 => Err(DENIED.into()),
        404 | 410 => Err(REMOVED.into()),
        429 => Err("source.rate_limited".into()),
        _ => Err(UNAVAILABLE.into()),
    }
}

pub fn fetch(
    site: &impl Site, url: &str, payload: Option<(&str, &str)>,
) -> Result<String, String> {
    let def = site.definition();
    def.validate()?;
    if def.link(url, url, Use::Page)? != url {
        return Err(DENIED.into());
    }
    let response = site.send(&request(url, payload))?;
    def.check_response(url, &response)?;
    Ok(response.body)
}

pub fn get(site: &impl Site, url: &str) -> Result<String, String> {
    fetch(site, url, None)
}

pub fn data(site: &impl Site, url: &str) -> Result<Value, String> {
    parse(&get(site, url)?)
}

pub fn form(site: &impl Site, url: &str, pairs: &[(&str, &str)]) -> Result<String, String> {
    let body = pairs.iter().map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>().join("&");
    fetch(site, url, Some(("application/x-www-form-urlencoded", &body)))
}


pub fn select(id: &str, label: &str, options: &[&str]) -> FilterDef {
    FilterDef::Select {
        id: id.into(), label: label.into(),
        options: options.iter().map(|&s| s.to_owned()).collect(),
    }
}

/// Resolve only declared choices, preserving the listing default if absent.
pub fn selections<const N: usize>(
    filters: &[FilterValue], offered: [(&str, &[&str], usize); N],
) -> Result<[usize; N], String> {
    let mut out = offered.map(|(_, _, default)| default);
    let mut seen = [false; N];
    for field in filters {
        let idx = offered.iter().position(|&(id, _, _)| id == field.id).ok_or(UNSUPPORTED)?;
        if seen[idx] { return Err(INVALID.into()); }
        out[idx] = offered[idx].1.iter().position(|&s| s == field.value).ok_or(INVALID)?;
        seen[idx] = true;
    }
    Ok(out)
}

pub fn status(value: &str) -> Option<String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "ongoing" | "active" | "in progress" | "publishing" => Some("Ongoing".into()),
        "complete" | "completed" | "finished" => Some("Completed".into()),
        "hiatus" | "on hiatus" | "paused" => Some("Hiatus".into()),
        "cancelled" | "canceled" | "dropped" => Some("Cancelled".into()),
        _ => None,
    }
}

pub fn books(mut books: Vec<BookItem>, more: bool) -> Result<BookPage, String> {
    let mut seen = BTreeSet::new();
    books.retain(|row| !row.title.trim().is_empty() && seen.insert(row.key.clone()));
    if books.len() > 1024 || books.iter().any(|b| b.title.len() > 2048 || b.key.len() > 4096) {
        return Err(LIMIT.into());
    }
    Ok(BookPage { has_next_page: more && !books.is_empty(), books })
}

pub fn chapter(key: String, title: String) -> ChapterItem {
    ChapterItem { key, title, number: None, date_upload: None }
}

pub fn chapters(mut chapters: Vec<ChapterItem>, more: bool) -> Result<ChapterPage, String> {
    let mut seen = BTreeSet::new();
    let mut size = 0;
    chapters.retain(|row| !row.title.trim().is_empty() && seen.insert(row.key.clone()));
    if chapters.is_empty() {
        return Err(UNAVAILABLE.into());
    }
    for ch in &chapters {
        size += ch.key.len() + ch.title.len();
        if ch.title.len() > 2048 || ch.key.len() > 4096 || size > 2 * 1024 * 1024 {
            return Err(LIMIT.into());
        }
    }
    if chapters.len() > 10000 {
        return Err(LIMIT.into());
    }
    Ok(ChapterPage { chapters, has_next_page: more })
}

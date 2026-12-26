// Adapted from the public novel sources in IReader-extensions.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Common ABI 1 plumbing for public novel sites. URLs returned by a site
//! are metadata only. Every actual request still runs through the host.
mod html;
pub mod fans;

pub use html::*;
pub use nextreader_source_sdk::{
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent as Part,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component as encode,
};
pub use nextreader_template_simple_html::factory::{novel::text, page_window};
pub use serde_json::Value;
pub use std::collections::BTreeSet;

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability, DATES, HTML_ROWS},
    host::http,
};
use nextreader_template_simple_html::{address, factory::{Definition, Factory, Site}};

pub type R<T> = Result<T, String>;
pub type Source<P> = Factory<NovelSite<P>>;
pub const INVALID: &str = "source.invalid_response";
pub const DENIED: &str = "source.permission";
pub const LIMIT: &str = "source.limit";
pub const LOCKED: &str = "source.subscription";
pub const OFFLINE: &str = "source.unavailable";
pub const BOTH: &[Action] = &[Action::BookDetails, Action::Chapters];
pub const DETAILS: &[Action] = &[Action::BookDetails];

pub fn optional(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.trim().to_owned())
}

pub fn required(value: &str) -> R<String> {
    optional(value).ok_or_else(|| INVALID.into())
}

pub fn string<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap_or_default().trim()
}

pub fn scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

pub fn array(value: &Value) -> R<&[Value]> {
    let rows = value.as_array().ok_or(INVALID)?;
    if rows.len() > 10_000 { return Err(LIMIT.into()); }
    Ok(rows)
}

pub fn parse(body: &str) -> R<Value> {
    serde_json::from_str(body).map_err(|_| INVALID.into())
}

pub fn number(input: &str) -> Option<f32> {
    input.trim().parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 0.0)
}

pub fn digits(value: &str) -> bool {
    !value.is_empty() && value.len() <= 20 && value.bytes().all(|b| b.is_ascii_digit())
}

pub fn status(value: &str) -> Option<String> {
    let value = value.trim().to_ascii_lowercase();
    let matches = |words: &[&str]| words.iter().any(|s| value.contains(s));
    if matches(&["مكتمل", "مُكتمل", "منتهي", "منتهية", "complete", "finished"]) {
        Some("Completed".into())
    } else if matches(&["متوقف", "معلّق", "معلق", "hiatus", "paused"]) {
        Some("Hiatus".into())
    } else if matches(&["ملغ", "cancel", "dropped"]) {
        Some("Cancelled".into())
    } else if matches(&["مستمر", "جاري", "قيد النشر", "ongoing", "publishing"]) {
        Some("Ongoing".into())
    } else {
        None
    }
}

pub fn select(id: &str, label: &str, options: &[&str]) -> FilterDef {
    FilterDef::Select {
        id: id.into(), label: label.into(),
        options: options.iter().map(|s| (*s).into()).collect(),
    }
}

pub fn choice<'a>(fields: &'a [FilterValue], key: &str) -> Option<&'a str> {
    fields.iter().find(|f| f.id == key).map(|f| f.value.as_str())
}

pub fn book_page(mut books: Vec<BookItem>, more: bool) -> BookPage {
    let mut keys = BTreeSet::new();
    books.retain(|b| !b.title.is_empty() && keys.insert(b.key.clone()));
    BookPage { has_next_page: more && !books.is_empty(), books }
}

pub fn chapter_page(mut chapters: Vec<ChapterItem>, more: bool) -> R<ChapterPage> {
    if chapters.len() > 10_000 { return Err(LIMIT.into()); }
    let mut keys = BTreeSet::new();
    chapters.retain(|c| !c.title.is_empty() && keys.insert(c.key.clone()));
    if chapters.is_empty() { return Err(OFFLINE.into()); }
    Ok(ChapterPage { chapters, has_next_page: more })
}

pub fn dates(rows: &mut [ChapterItem], fields: &[String], reference: Option<&str>) -> R<()> {
    if fields.len() != rows.len() { return Err(INVALID.into()); }
    if fields.iter().all(String::is_empty) || !DATES.supported() { return Ok(()); }
    let refs = fields.iter().map(String::as_str).collect::<Vec<_>>();
    for (row, timestamp) in rows.iter_mut().zip(utilities::dates(&refs, reference)?) {
        row.date_upload = timestamp;
    }
    Ok(())
}

pub fn path<'a>(key: &'a str, base: &str, prefix: &str) -> R<&'a str> {
    key.strip_prefix(base).and_then(|v| v.strip_prefix(prefix))
        .map(|s| s.trim_end_matches('/'))
        .filter(|s| !s.is_empty() && !s.contains(['?', '#']))
        .ok_or_else(|| INVALID.into())
}

pub fn segment(value: &str) -> R<&str> {
    if value.is_empty() || value.contains(['/', '?', '#', '\\']) || matches!(value, "." | "..") {
        return Err(INVALID.into());
    }
    Ok(value)
}

/// Preserve percent-encoded slugs exactly. Encode Arabic bytes and spaces
/// before handing an address to the factory's restricted HTTPS resolver.
fn reference(raw: &str) -> R<String> {
    use std::fmt::Write as _;
    let raw = raw.trim().split('#').next().ok_or(INVALID)?;
    if raw.is_empty() || raw.len() > 4096 { return Err(INVALID.into()); }
    let mut result = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii() && byte != b' ' {
            result.push(byte as char);
        } else {
            let _ = write!(result, "%{byte:02X}");
        }
    }
    Ok(result)
}

pub fn same_origin(base: &str, url: &str) -> bool {
    url.strip_prefix(base).is_some_and(|tail| tail.starts_with('/'))
}

pub trait Profile: Default {
    const LANG: &'static str;
    const ID: &'static str;
    const BASE: &'static str;
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    const API: &'static [&'static str] = &[];
    const COVERS: &'static [&'static str] = &[];
    const FEEDS: &'static [(&'static str, &'static str)] = &[("latest", "الأحدث")];
    const PAGES: &'static [Action] = &[];
    const ROWS: bool = true;
    const CURSORS: bool = false;

    fn filters() -> Vec<FilterDef> { Vec::new() }

    fn key(raw: &str) -> R<String> {
        let url = address::resolve(Self::BASE, &reference(raw)?)?;
        if !same_origin(Self::BASE, &url) { return Err(DENIED.into()); }
        Ok(url)
    }

    fn cover(raw: &str) -> Option<String> {
        let url = address::resolve(Self::BASE, &reference(raw).ok()?).ok()?;
        (same_origin(Self::BASE, &url)
            || Self::COVERS.iter().any(|origin| same_origin(origin, &url))
            || Self::API.iter().any(|origin| same_origin(origin, &url))).then_some(url)
    }

    fn request(mut request: HostHttpRequest) -> R<HostHttpResponse> {
        let url = address::resolve(Self::BASE, &reference(&request.url)?)?;
        let allowed = |url: &str| same_origin(Self::BASE, url)
            || Self::API.iter().any(|origin| same_origin(origin, url));
        if !allowed(&url) { return Err(DENIED.into()); }
        request.url = url;
        request.use_cookies = false;
        request.allow_redirects = request.method == "GET";
        let result = http::request(&request)?;
        if !allowed(&result.final_url) { return Err(DENIED.into()); }
        match result.status {
            200 if !result.body.trim().is_empty() && result.body.len() <= 4 * 1024 * 1024 => Ok(result),
            401 => Err("source.authentication".into()),
            402 => Err(LOCKED.into()),
            403 => Err(DENIED.into()),
            404 | 410 => Err("source.removed".into()),
            429 => Err("source.rate_limited".into()),
            500..=599 => Err(OFFLINE.into()),
            _ => Err(INVALID.into()),
        }
    }

    fn get(url: &str) -> R<HostHttpResponse> {
        Self::request(HostHttpRequest::get(url))
    }

    fn json(url: &str) -> R<Value> {
        parse(&Self::get(url)?.body)
    }

    fn form(url: &str, fields: &[(&str, &str)]) -> R<HostHttpResponse> {
        let body = fields.iter().map(|(key, value)| format!("{}={}", encode(key), encode(value)))
            .collect::<Vec<_>>().join("&");
        let mut req = HostHttpRequest::post(url, body);
        req.headers.insert("content-type".into(), "application/x-www-form-urlencoded".into());
        Self::request(req)
    }

    fn catalog(feed: &str, page: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage>;

    fn details(key: &str) -> R<BookDetails> {
        Self::book_html(key, &Self::get(key)?.body)
    }

    fn book_html(_key: &str, _html: &str) -> R<BookDetails> {
        Err("page.unsupported".into())
    }

    fn chapters(key: &str, page: u32) -> R<ChapterPage> {
        if page != 1 { return Err(INVALID.into()); }
        Self::index_html(key, &Self::get(key)?.body)
    }

    fn index_html(_key: &str, _html: &str) -> R<ChapterPage> {
        Err("page.unsupported".into())
    }

    fn read(key: &str) -> R<Vec<Part>>;
}

#[derive(Default)]
pub struct NovelSite<P>(pub P);

impl<P: Profile> NovelSite<P> {
    fn browse(feed: &str, n: u32, q: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        if !(1..=100).contains(&n) || (q.is_none() && !P::FEEDS.iter().any(|v| v.0 == feed)) {
            return Err(INVALID.into());
        }
        let filters = P::filters();
        let mut seen = BTreeSet::new();
        for field in fields {
            if !seen.insert(&field.id) || !filters.iter().any(|f| {
                matches!(f, FilterDef::Select { id, options, .. }
                    if id == &field.id && options.contains(&field.value))
            }) { return Err(INVALID.into()); }
        }
        P::catalog(feed, n, q, fields)
    }
}

impl<P: Profile> Site for NovelSite<P> {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: P::ID.into(), name: P::NAME.into(), description: P::DESCRIPTION.into(),
            lang: P::LANG.into(), nsfw: false, version: 1,
            supports_latest: P::FEEDS.iter().any(|entry| entry.0 == "latest"),
            base_urls: std::iter::once(P::BASE).chain(P::API.iter().copied())
                .map(str::to_owned).collect(),
        });
        def.cover_origins = P::COVERS;
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        let mut features = vec![CHAPTER_HTML.required(), DATES.optional()];
        if P::ROWS { features.push(HTML_ROWS.required()); }
        if P::CURSORS { features.push(nextreader_source_sdk::capabilities::PAGINATION.optional()); }
        features
    }

    fn listings(&self) -> Vec<Listing> {
        P::FEEDS.iter().map(|&(id, label)| Listing { id: id.into(), label: label.into() }).collect()
    }

    fn page_actions(&self) -> Vec<Action> { P::PAGES.to_vec() }
    fn filters(&self) -> Vec<FilterDef> { P::filters() }

    fn list(&self, id: &str, page: u32, fields: &[FilterValue]) -> R<BookPage> {
        Self::browse(id, page, None, fields)
    }

    fn search(&self, query: &str, page: u32, fields: &[FilterValue]) -> R<BookPage> {
        let q = query.trim();
        if q.is_empty() || q.len() > 1024 || q.chars().any(char::is_control) {
            return Err(INVALID.into());
        }
        Self::browse("", page, Some(q), fields)
    }

    fn details(&self, key: &str) -> R<BookDetails> {
        P::details(&P::key(key)?)
    }

    fn parse_details(&self, _: &Definition<'_>, key: &str, page: &HostHttpResponse) -> R<BookDetails> {
        P::book_html(&P::key(key)?, &page.body)
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> R<ChapterPage> {
        let n = page.unwrap_or(1);
        if !(1..=100).contains(&n) { return Err(LIMIT.into()); }
        P::chapters(&P::key(key)?, n)
    }

    fn parse_chapters(&self, _: &Definition<'_>, key: &str, _: Option<u32>, page: &HostHttpResponse)
        -> R<ChapterPage>
    {
        P::index_html(&P::key(key)?, &page.body)
    }

    fn content(&self, key: &str) -> R<Vec<Part>> {
        let pages = P::read(&P::key(key)?)?;
        if pages.is_empty() { return Err(OFFLINE.into()); }
        if pages.len() > 8192 { return Err(LIMIT.into()); }
        Ok(pages)
    }
}

/// Arrays of labels can contain strings or named records, in display order.
pub fn labels(value: &Value, property: &str) -> R<Vec<String>> {
    if value.is_null() { return Ok(Vec::new()); }
    let mut labels = Vec::new();
    let mut seen = BTreeSet::new();
    for row in array(value)? {
        let name = row.as_str().unwrap_or_else(|| string(row, property)).trim();
        if !name.is_empty() && seen.insert(name) { labels.push(name.to_owned()); }
    }
    Ok(labels)
}

pub fn flag(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(v) => Some(*v),
        _ => match scalar(value).as_str() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        },
    }
}

pub fn public_chapter(value: &Value) -> R<()> {
    if ["locked", "is_locked", "isLocked", "is_premium", "isPremium", "paywalled"].iter()
        .any(|k| flag(&value[*k]) == Some(true))
        || ["isAccessible", "can_read", "is_free", "isFree"].iter()
            .any(|k| flag(&value[*k]) == Some(false))
    {
        return Err(LOCKED.into());
    }
    Ok(())
}

pub fn prose<P: Profile>(key: &str, content: &str) -> R<Vec<Part>> {
    if content.contains('<') || content.contains('&') {
        return project::<P>(key, &content.replace('\n', "<br>"), "");
    }
    let mut pages = Vec::new();
    for line in content.lines().filter_map(optional) {
        if pages.len() == 8192 { return Err(LIMIT.into()); }
        pages.push(Part::Text { text: line });
    }
    Ok(pages)
}

pub fn ordered(chapters: &mut [ChapterItem]) {
    if chapters.iter().all(|c| c.number.is_some()) {
        chapters.sort_by(|l, r| l.number.partial_cmp(&r.number).unwrap_or(std::cmp::Ordering::Equal));
    }
}

pub fn first_number(label: &str) -> Option<f32> {
    label.split(|c: char| !c.is_ascii_digit() && c != '.')
        .find_map(|s| number(s.trim_matches('.')))
}


/// Reading-page cleanup shared by the Chinese article layouts.
pub const READER_SKIP: &str = concat!(
    "ins, iframe, [class*='abg'], [class*='ads'], [id*='ads'], [class*='google'], ",
    "[id*='google'], [class*='recommend'], div[align='center'], a[href*='javascript:']",
);

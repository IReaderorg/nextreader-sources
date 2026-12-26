// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/uk/uaranobeclub (UaRanobeClub.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::{utilities},
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use};
use std::collections::BTreeSet;
use serde_json::{Value, json};

const BASE: &str = "https://uaranobe.club";
const INVALID: &str = "source.invalid_response";
const API: &str = "https://uaranobe.club/graphql";
const CATALOG: &str = "query Writings($skip: Int!, $search: String) {
    writingsCount(search: $search)
    writings(skip: $skip, search: $search) { title image slug }
}";
const DETAILS: &str = "query Writing($slug: String!) {
    writingBySlug(slug: $slug) { title image slug description genres { genre { name } } }
}";
const INDEX: &str = "query Writing($slug: String!) {
    writingBySlug(slug: $slug) {
        slug scanlators { scanlator { episodes(oldestFirst: false, slug: $slug) { subId seqTitle title slug } } }
    }
}";
const EPISODE: &str = "query EpisodeBySlug($slug: String!, $writingSlug: String!) {
    episodeBySlug(slug: $slug, writingSlug: $writingSlug) { text }
}";

#[derive(Default)]
pub struct UaRanobeClub;

impl Site for UaRanobeClub {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.uk.uaranobeclub".into(), name: "UA Ranobe Club".into(),
            lang: "uk".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: false,
            description: "UA Ranobe Club".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular()] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let (query, variables) = match action {
            Operation::Catalog(browse, page @ 1..=100, []) => {
                let term = match browse {
                    Browse::Listing("popular") => "",
                    Browse::Search(s) if !s.trim().is_empty() && s.len() <= 1024 => s.trim(),
                    _ => return Err(INVALID.into()),
                };
                (CATALOG, json!({"skip": (page - 1) * 10, "search": term}))
            }
            Operation::Details(key) => (DETAILS, json!({"slug": work(key)?})),
            Operation::Chapters(key, None | Some(1)) => (INDEX, json!({"slug": work(key)?})),
            Operation::Content(key) => {
                let (parent, slug) = key.split_once("&slug=").ok_or(INVALID)?;
                (EPISODE, json!({"writingSlug": work(parent)?, "slug": decode(slug)?}))
            }
            _ => return Err(INVALID.into()),
        };
        let payload = json!({"query": query, "variables": variables}).to_string();
        let mut req = HostHttpRequest::post(API, &payload);
        req.headers.insert("Content-Type".into(), "application/json".into());
        req.allow_redirects = false;
        req.use_cookies = false;
        Ok(req)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, _: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let data = data(response)?;
        let rows = data["writings"].as_array().ok_or(INVALID)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let key = format!("{API}?writingSlug={}", encoded(row)?);
            if seen.insert(key.clone()) {
                let title = text(row, "title").ok_or(INVALID)?.into();
                let cover_url = text(row, "image").and_then(|href| def.link(BASE, href, Use::Cover).ok());
                books.push(BookItem { key, title, author: None, cover_url });
            }
        }
        let more = data["writingsCount"].as_u64().map_or(rows.len() >= 10, |n| u64::from(page) * 10 < n);
        Ok(BookPage { has_next_page: more && !books.is_empty() && page < 100, books })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let data = data(response)?;
        let row = writing(&data, key)?;
        let genres = row["genres"].as_array().into_iter().flatten()
            .filter_map(|v| text(&v["genre"], "name")).map(str::to_owned).collect();
        Ok(BookDetails {
            key: key.into(), title: text(row, "title").ok_or(INVALID)?.into(),
            cover_url: text(row, "image").and_then(|href| def.link(BASE, href, Use::Cover).ok()),
            description: text(row, "description").map(str::to_owned),
            genres, author: None, status: None,
        })
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let data = data(response)?;
        // Keep the original edition: taking a different translation can move reading progress.
        let rows = writing(&data, key)?.pointer("/scanlators/0/scanlator/episodes")
            .and_then(Value::as_array).ok_or("source.unavailable")?;
        if rows.len() > 10_000 { return Err("source.limit".into()); }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let url = format!("{key}&slug={}", encoded(row)?);
            if !seen.insert(url.clone()) { continue; }
            let title = [text(row, "seqTitle"), text(row, "title")].into_iter()
                .flatten().collect::<Vec<_>>().join(". ");
            if title.is_empty() { return Err(INVALID.into()); }
            let number = row["subId"].as_f64().map(|n| n as f32)
                .or_else(|| text(row, "subId")?.parse().ok()).filter(|n| n.is_finite());
            chapters.push(ChapterItem { key: url, title, number, date_upload: None });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        chapters.reverse();
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, _: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let data = data(response)?;
        let raw = text(&data["episodeBySlug"], "text").ok_or("source.unavailable")?;
        let html = raw.replace("\r\n", "\n").replace('\n', "<br>");
        let pages = utilities::chapter(&html, BASE, ".ads, nav", &[BASE])?;
        if pages.is_empty() { return Err("source.unavailable".into()); }
        Ok(pages)
    }
}

fn text<'a>(row: &'a Value, field: &str) -> Option<&'a str> {
    row[field].as_str().map(str::trim).filter(|v| !v.is_empty())
}

fn data(response: &HostHttpResponse) -> Result<Value, String> {
    if response.body.len() > 2 * 1024 * 1024 { return Err("source.limit".into()); }
    let mut result: Value = serde_json::from_str(&response.body).map_err(|_| INVALID)?;
    let errors = &result["errors"];
    if !(errors.is_null() || errors.as_array().is_some_and(Vec::is_empty)) || !result["data"].is_object() {
        return Err(INVALID.into());
    }
    Ok(result["data"].take())
}

fn writing<'a>(data: &'a Value, key: &str) -> Result<&'a Value, String> {
    let row = &data["writingBySlug"];
    let slug = work(key)?;
    if text(row, "slug") != Some(slug.as_str()) { return Err(INVALID.into()); }
    Ok(row)
}

// These HTTPS operation keys preserve the two slugs. They aren't public
// permalinks. All requests use the single GraphQL endpoint above.
fn work(key: &str) -> Result<String, String> {
    decode(key.strip_prefix("https://uaranobe.club/graphql?writingSlug=").ok_or(INVALID)?)
}

fn encoded(row: &Value) -> Result<String, String> {
    let slug = text(row, "slug").ok_or(INVALID)?;
    if !valid(slug) { return Err(INVALID.into()); }
    Ok(encode_query_component(slug))
}

fn valid(value: &str) -> bool {
    !value.is_empty() && value.len() <= 384
        && value.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '\''))
}

fn decode(encoded: &str) -> Result<String, String> {
    if !encoded.is_ascii() || encoded.len() > 1152 { return Err(INVALID.into()); }
    let mut bytes = Vec::new();
    let mut input = encoded;
    while let Some((&first, _)) = input.as_bytes().split_first() {
        if first == b'%' {
            bytes.push(u8::from_str_radix(input.get(1..3).ok_or(INVALID)?, 16).map_err(|_| INVALID)?);
            input = &input[3..];
        } else {
            bytes.push(first);
            input = &input[1..];
        }
    }
    let slug = String::from_utf8(bytes).map_err(|_| INVALID)?;
    if !valid(&slug) || encode_query_component(&slug) != encoded { return Err(INVALID.into()); }
    Ok(slug)
}

export_extended_source!(Factory<UaRanobeClub>);

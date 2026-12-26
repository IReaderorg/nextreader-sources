// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, the public NovelDex catalog and reader HTML layouts.

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability, DATES},
    export_extended_source,
    host::{html::Node, utilities},
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterDef,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use};
use serde::Deserialize;
use std::collections::BTreeSet;

mod filters;
use filters::Query;

const BASE: &str = "https://noveldex.io";
const INVALID: &str = "source.invalid_response";

#[derive(Default)]
pub struct NovelDex;

impl Site for NovelDex {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.noveldex".into(),
            name: "NovelDex".into(),
            version: 1,
            lang: "en".into(),
            base_urls: vec![BASE.into()],
            nsfw: false,
            supports_latest: true,
            description: "Public NovelDex catalog and directly readable free novel chapters. Protected content is unavailable.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), DATES.optional()]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing::popular(),
            Listing::latest(),
            Listing { id: "updated".into(), label: "Updated".into() },
            Listing { id: "trending".into(), label: "Trending".into() },
        ]
    }

    fn filters(&self) -> Vec<FilterDef> {
        filters::definitions()
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, filters) if (1..=100).contains(&page) => {
                let options = Query::from_filters(filters)?;
                match browse {
                    Browse::Listing(listing) => options.catalog_url(listing, page)?,
                    Browse::Search(term) if page == 1 => {
                        let query: String = term.trim().chars().take(100).collect();
                        if query.chars().count() < 2 {
                            return Err("factory.query".into());
                        }
                        let q = encode_query_component(&query);
                        format!("{BASE}/api/ai/search?q={q}&limit=20&nsfw=exclude")
                    }
                    _ => return Err(INVALID.into()),
                }
            }
            Operation::Details(key) => {
                let slug = book_slug(key).ok_or(INVALID)?;
                format!("{BASE}/api/ai/series/{slug}?chapters=none")
            }
            Operation::Chapters(key, page) => {
                let slug = book_slug(key).ok_or(INVALID)?;
                let page = page.unwrap_or(1);
                if !(1..=100).contains(&page) {
                    return Err("source.limit".into());
                }
                format!("{BASE}/api/ai/series/{slug}/chapters?page={page}&limit=100&order=asc")
            }
            Operation::Content(key) if chapter_key(key).is_some() => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_catalog(
        &self,
        def: &Definition<'_>,
        browse: Browse<'_>,
        page: u32,
        filters: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let catalog: Catalog = decode(response)?;
        let search = matches!(browse, Browse::Search(_));
        let rows = if search { catalog.results } else { catalog.data }.ok_or(INVALID)?;
        let options = Query::from_filters(filters)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            if !row.eligible() {
                continue;
            }
            let status = row.status.as_deref().unwrap_or_default();
            if search && !options.matches(status, &row.labels()) {
                continue;
            }
            let BookDetails { key, title, author, cover_url, .. } = row.details(def)?;
            if seen.insert(key.clone()) {
                books.push(BookItem { key, title, author, cover_url });
            }
        }
        let has_next_page = !search && page < 100 && catalog.pagination.is_some_and(|p| p.has_more);
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let row: Series = decode(response)?;
        if !row.eligible() {
            return Err("source.unavailable".into());
        }
        let mut details = row.details(def)?;
        if book_slug(key) != book_slug(&details.key) {
            return Err(INVALID.into());
        }
        details.key = key.to_owned();
        Ok(details)
    }

    fn parse_chapters(
        &self,
        def: &Definition<'_>,
        key: &str,
        page: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let slug = book_slug(key).ok_or(INVALID)?;
        let index: Index = decode(response)?;
        let has_next_page = index.pagination.is_some_and(|p| p.has_more);
        if has_next_page && page.unwrap_or(1) >= 100 {
            return Err("source.limit".into());
        }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut published = Vec::new();
        if index.chapters.len() > 100 { return Err("source.limit".into()); }
        for row in index.chapters {
            if row.is_free != Some(true) {
                continue;
            }
            let raw = match &row.number {
                serde_json::Value::String(value) => value.trim().to_owned(),
                serde_json::Value::Number(n) => n.to_string(),
                _ => return Err(INVALID.into()),
            };
            let number = chapter_number(&raw).ok_or(INVALID)?;
            let label = if raw.contains('.') {
                raw.trim_end_matches('0').trim_end_matches('.')
            } else {
                &raw
            };
            let key = match nonempty(row.url) {
                Some(link) => def.link(BASE, &link, Use::Page)?,
                None => format!("{BASE}/series/novel/{slug}/chapter/{label}"),
            };
            if chapter_key(&key) != Some((slug, number)) {
                return Err(INVALID.into());
            }
            if !seen.insert(key.clone()) {
                continue;
            }
            let title = nonempty(row.title).unwrap_or_else(|| format!("Chapter {label}"));
            published.push(row.published_at.unwrap_or_default());
            chapters.push(ChapterItem { key, title, number: Some(number), date_upload: None });
        }
        if DATES.supported() && published.iter().any(|s| !s.is_empty()) {
            let input: Vec<_> = published.iter().map(String::as_str).collect();
            if let Ok(dates) = utilities::dates(&input, None)
                && dates.len() == chapters.len()
            {
                for (chapter, date) in chapters.iter_mut().zip(dates) { chapter.date_upload = date; }
            }
        }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        // Only accept the requested chapter's ordinary public article. Never
        // substitute adjacent sections, subscription previews or app payloads.
        let (_, number) = chapter_key(key).ok_or(INVALID)?;
        let doc = Node::parse(&response.body)?;
        let canonical = doc.select_first("link[rel=canonical]")?
            .and_then(|link| link.attr("href")).ok_or("source.unsupported")?;
        if def.link(key, canonical.trim(), Use::Page)?.trim_end_matches('/') != key.trim_end_matches('/') {
            return Err(INVALID.into());
        }
        let mut selected = None;
        for section in doc.select("article[data-reader-flow] section[data-chapter-number]")? {
            let id = section.attr("data-chapter-number").and_then(|s| chapter_number(s.trim()));
            if id != Some(number) {
                continue;
            }
            if selected.is_some() {
                return Err(INVALID.into());
            }
            selected = Some(section);
        }
        let section = selected.ok_or("source.unsupported")?;
        if section.attr("data-locked").is_some_and(|v| v != "false")
            || section.attr("data-free").is_some_and(|v| v != "true")
            || section.select_first("[data-paywall], [data-preview], [data-locked=true], .paywall")?.is_some()
        {
            return Err("source.subscription".into());
        }
        let mut html = String::from("<article>");
        for (index, node) in section.select("div[data-reader-prose]")?.into_iter().enumerate() {
            let fragment = node.outer_html();
            if index >= 64 || html.len() + fragment.len() > 1024 * 1024 {
                return Err("source.limit".into());
            }
            html.push_str(&fragment);
        }
        html.push_str("</article>");
        if html == "<article></article>" {
            return Err("source.unsupported".into());
        }
        let pages = utilities::chapter(&html, key, "footer, nav, .ads", &[BASE])?;
        if pages.is_empty() {
            return Err("source.unsupported".into());
        }
        Ok(pages)
    }
}

fn book_slug(key: &str) -> Option<&str> {
    let path = key.strip_prefix("https://noveldex.io/series/novel/")?;
    let slug = path.strip_suffix('/').unwrap_or(path);
    (!slug.is_empty() && slug.len() <= 512
        && slug.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
        .then_some(slug)
}

fn chapter_number(value: &str) -> Option<f32> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let valid = match value.split_once('.') {
        Some((base, suffix)) => digits(base) && digits(suffix),
        None => digits(value),
    };
    if !valid || value.len() > 16 {
        return None;
    }
    value.parse::<f32>().ok().filter(|n| n.is_finite())
}

fn chapter_key(key: &str) -> Option<(&str, f32)> {
    let (parent, number) = key.trim_end_matches('/').split_once("/chapter/")?;
    Some((book_slug(parent)?, chapter_number(number)?))
}

fn decode<T: serde::de::DeserializeOwned>(response: &HostHttpResponse) -> Result<T, String> {
    if response.body.len() > 1024 * 1024 {
        return Err("source.limit".into());
    }
    serde_json::from_str(&response.body).map_err(|_| INVALID.into())
}

fn nonempty(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

#[derive(Deserialize)]
struct Catalog {
    data: Option<Vec<Series>>,
    results: Option<Vec<Series>>,
    pagination: Option<Pagination>,
}

#[derive(Deserialize)]
struct Pagination {
    has_more: bool,
}

#[derive(Deserialize)]
struct Series {
    slug: String,
    title: String,
    url: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    is_nsfw: Option<bool>,
    author: Option<String>,
    description: Option<String>,
    cover_image: Option<String>,
    genres: Option<Vec<Label>>,
    tags: Option<Vec<Label>>,
    status: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Label {
    Text(String),
    Object { name: Option<String>, title: Option<String> },
}

impl Series {
    fn eligible(&self) -> bool {
        self.is_nsfw != Some(true)
            && !self.kind.as_deref().is_some_and(|v| v.eq_ignore_ascii_case("comic"))
            && !self.title.trim().is_empty()
            && !self.slug.trim().is_empty()
    }

    fn labels(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        self.genres.iter().chain(&self.tags).flatten().filter_map(|label| {
            let text = match label {
                Label::Text(text) => text,
                Label::Object { name, title } => name.as_ref().or(title.as_ref())?,
            };
            let text = text.trim();
            (!text.is_empty() && seen.insert(text.to_ascii_lowercase())).then(|| text.to_owned())
        }).collect()
    }

    fn details(self, def: &Definition<'_>) -> Result<BookDetails, String> {
        let genres = self.labels();
        let key = match nonempty(self.url) {
            Some(url) => def.link(BASE, &url, Use::Page)?,
            None => format!("{BASE}/series/novel/{}", self.slug),
        };
        if book_slug(&key) != Some(self.slug.as_str()) {
            return Err(INVALID.into());
        }
        let cover_url = nonempty(self.cover_image).and_then(|v| def.link(BASE, &v, Use::Cover).ok());
        let status = self.status.and_then(|s| match s.trim().to_ascii_uppercase().as_str() {
            "ONGOING" => Some("Ongoing".into()),
            "COMPLETED" => Some("Completed".into()),
            "HIATUS" => Some("Hiatus".into()),
            "DROPPED" | "CANCELLED" | "DISCONTINUED" => Some("Cancelled".into()),
            _ => None,
        });
        Ok(BookDetails {
            key,
            title: self.title.trim().into(),
            author: nonempty(self.author),
            description: nonempty(self.description),
            genres,
            cover_url,
            status,
        })
    }
}

#[derive(Deserialize)]
struct Index {
    chapters: Vec<Chapter>,
    pagination: Option<Pagination>,
}

#[derive(Deserialize)]
struct Chapter {
    is_free: Option<bool>,
    #[serde(default)]
    number: serde_json::Value,
    title: Option<String>,
    url: Option<String>,
    published_at: Option<String>,
}

export_extended_source!(Factory<NovelDex>);

//! Optional v1 HTML operations. Custom guests can keep their existing Source.
//! Inputs here are data. Only the SDK host provides HTML, settings and HTTP.

use crate::address::{origin, resolve};
use nextreader_source_sdk::protocol::{HostHttpResponse, SourceManifest};
use nextreader_source_sdk::simple::encode_query_component;
use std::collections::BTreeSet;

const UNSUPPORTED: &str = "factory.unsupported";
const CONFIG: &str = "factory.definition";
const PAGE: &str = "factory.page";
const QUERY: &str = "factory.query";
const MAX_PAGE: u32 = 100;

/// Slice a local collection after filtering and ordering. Page zero aliases the
/// first page. An unrepresentable offset is past the end, including on wasm32.
pub fn page_window(
    total: usize,
    page: u32,
    per_page: usize,
) -> Result<(std::ops::Range<usize>, bool), String> {
    if per_page == 0 {
        return Err(PAGE.into());
    }
    let start = usize::try_from(page.saturating_sub(1))
        .ok()
        .and_then(|index| index.checked_mul(per_page))
        .unwrap_or(total)
        .min(total);
    let end = start.checked_add(per_page).unwrap_or(total).min(total);
    Ok((start..end, end < total))
}

pub struct Definition<'a> {
    pub manifest: SourceManifest,
    /// Optional additional origins for catalog artwork alone. Never HTTP grants.
    pub cover_origins: &'a [&'a str],
    pub listings: &'a [ListingRoute<'a>],
    pub search: Option<Route<'a>>,
    pub cards: Option<Cards<'a>>,
    pub details: Option<Details<'a>>,
    pub chapters: Option<Chapters<'a>>,
    pub content: Option<Content<'a>>,
}

#[derive(Clone, Copy)]
pub enum Browse<'a> {
    Listing(&'a str),
    Search(&'a str),
}

pub struct ListingRoute<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub route: Route<'a>,
}

#[derive(Clone, Copy)]
pub struct Route<'a> {
    /// Root-relative. Exactly one {query} in the query string for search.
    /// A {page} token and a next-anchor selector must be declared together.
    pub pattern: &'a str,
    pub next: Option<&'a str>,
}

pub struct Paging<'a> {
    pub parameter: &'a str,
    pub next: &'a str,
}

pub struct Rows<'a> {
    pub row: &'a str,
    /// Omit either selector to read that field from the row itself.
    pub title: Option<&'a str>,
    pub link: Option<&'a str>,
}

pub struct Cards<'a> {
    pub rows: Rows<'a>,
    pub author: Option<&'a str>,
    pub cover: Option<&'a str>,
}

pub struct Details<'a> {
    pub title: &'a str,
    pub author: Option<&'a str>,
    pub summary: Option<&'a str>,
    pub cover: Option<&'a str>,
}

pub struct Chapters<'a> {
    pub rows: Rows<'a>,
    pub paging: Option<Paging<'a>>,
    pub order: Order,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Document,
    ReverseWithinPage,
}

pub struct Content<'a> {
    /// Select disjoint blocks and image elements in a single document-order pass.
    pub selector: &'a str,
    pub media: Media,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Media {
    Prose,
    Images,
    Mixed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Page,
    Cover,
    Image,
}

// A deliberately small CSS subset: named tags, IDs, classes, descendant and
// child combinators, comma groups. The host still parses every actual selector.
fn selector(value: &str) -> Result<(), String> {
    if value.len() > 1024 || value.bytes().any(|b| b.is_ascii_control()) {
        return Err(CONFIG.into());
    }
    for group in value.split([',', '>']) {
        if group.trim().is_empty() {
            return Err(CONFIG.into());
        }
        for token in group.split_ascii_whitespace() {
            for (index, name) in token.split(['#', '.']).enumerate() {
                if index == 0 && name.is_empty() {
                    continue;
                }
                if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    return Err(CONFIG.into());
                }
            }
        }
    }
    Ok(())
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 120
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// A checked request plus the only permitted continuation.
pub struct Page<'a> {
    url: String,
    next: Option<&'a str>,
    expected: Option<String>,
}

impl<'a> Page<'a> {
    fn new(
        number: u32,
        next: Option<&'a str>,
        build: impl Fn(u32) -> Result<String, String>,
    ) -> Result<Self, String> {
        if !(1..=MAX_PAGE).contains(&number) || (number > 1 && next.is_none()) {
            return Err(PAGE.into());
        }
        let url = build(number)?;
        let expected = next.map(|_| build(number + 1)).transpose()?;
        if expected.as_ref() == Some(&url) {
            return Err(PAGE.into());
        }
        Ok(Self {
            url,
            next,
            expected: expected.filter(|_| number < MAX_PAGE),
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn next_selector(&self) -> Option<&'a str> {
        self.next
    }

    pub fn has_next(&self, count: usize, href: Option<&str>) -> Result<bool, String> {
        let Some(link) = href else {
            return Ok(false);
        };
        if count == 0 || self.expected.as_deref() != Some(resolve(&self.url, link)?.as_str()) {
            return Err(PAGE.into());
        }
        Ok(true)
    }
}

impl<'a> Route<'a> {
    fn page(self, base: &str, query: Option<&str>, number: u32) -> Result<Page<'a>, String> {
        let p = self.pattern;
        if p.len() > 1024
            || !p.starts_with('/')
            || p.starts_with("//")
            || p.matches("{page}").count() != usize::from(self.next.is_some())
            || p.matches("{query}").count() != usize::from(query.is_some())
            || (query.is_some()
                && !p
                    .split_once('?')
                    .is_some_and(|(_, q)| q.contains("{query}")))
        {
            return Err(CONFIG.into());
        }
        if let Some(css) = self.next {
            selector(css)?;
        }
        if query.is_some_and(|q| q.len() > 1024 || q.trim().is_empty()) {
            return Err(QUERY.into());
        }
        let pattern = p.replace(
            "{query}",
            &encode_query_component(query.unwrap_or_default()),
        );
        Page::new(number, self.next, |i| {
            resolve(base, &pattern.replace("{page}", &i.to_string()))
        })
    }
}

impl<'a> Definition<'a> {
    /// Start with only the source manifest. Add the defaults this source needs.
    pub fn custom(manifest: SourceManifest) -> Self {
        Self {
            manifest,
            cover_origins: &[],
            listings: &[],
            search: None,
            cards: None,
            details: None,
            chapters: None,
            content: None,
        }
    }

    /// Run in the source crate's native tests before packaging. The host remains
    /// authoritative for identity, approved permissions and response budgets.
    pub fn validate(&self) -> Result<(), String> {
        let m = &self.manifest;
        if !identifier(&m.id)
            || m.name.trim().is_empty()
            || m.lang.trim().is_empty()
            || m.version == 0
            || m.base_urls.len() + self.cover_origins.len() > 32
            || self.listings.len() > 32
            || (!self.listings.is_empty()
                && m.supports_latest != self.listings.iter().any(|l| l.id == "latest"))
        {
            return Err(CONFIG.into());
        }
        let base = m.base_urls.first().ok_or(CONFIG)?;
        let mut origins = BTreeSet::new();
        for value in m
            .base_urls
            .iter()
            .map(String::as_str)
            .chain(self.cover_origins.iter().copied())
        {
            let key = origin(value)?;
            if value.strip_suffix('/').unwrap_or(value) != key || !origins.insert(key) {
                return Err(CONFIG.into());
            }
        }
        let mut ids = BTreeSet::new();
        for entry in self.listings {
            if !identifier(entry.id) || entry.label.trim().is_empty() || !ids.insert(entry.id) {
                return Err(CONFIG.into());
            }
            entry.route.page(base, None, 1)?;
        }
        if let Some(route) = self.search {
            route.page(base, Some("q"), 1)?;
        }
        if let Some(paging) = self.chapters.as_ref().and_then(|c| c.paging.as_ref()) {
            if !identifier(paging.parameter) {
                return Err(CONFIG.into());
            }
            selector(paging.next)?;
        }
        for rows in [
            self.cards.as_ref().map(|c| &c.rows),
            self.chapters.as_ref().map(|c| &c.rows),
        ]
        .into_iter()
        .flatten()
        {
            selector(rows.row)?;
            for css in [rows.title, rows.link].into_iter().flatten() {
                selector(css)?;
            }
        }
        if let Some(cards) = &self.cards {
            for css in [cards.author, cards.cover].into_iter().flatten() {
                selector(css)?;
            }
        }
        if let Some(details) = &self.details {
            selector(details.title)?;
            for css in [details.author, details.cover, details.summary]
                .into_iter()
                .flatten()
            {
                selector(css)?;
            }
        }
        let Some(content) = &self.content else {
            return Ok(());
        };
        selector(content.selector)?;
        let is_image = |group: &str| {
            group
                .trim()
                .rsplit([' ', '>'])
                .next()
                .and_then(|leaf| leaf.split(['.', '#']).next())
                .is_some_and(|tag| tag.eq_ignore_ascii_case("img"))
        };
        let mut groups = content.selector.split(',');
        let images = groups.clone().any(is_image);
        let text = groups.any(|group| !is_image(group));
        if images != (content.media != Media::Prose) || text != (content.media != Media::Images) {
            return Err(CONFIG.into());
        }
        Ok(())
    }

    pub fn catalog_page(&self, browse: Browse<'_>, page: u32) -> Result<Page<'a>, String> {
        self.validate()?;
        let base = self.manifest.base_urls.first().ok_or(CONFIG)?;
        match browse {
            Browse::Listing(id) => self
                .listings
                .iter()
                .find(|l| l.id == id)
                .ok_or("factory.listing")?
                .route
                .page(base, None, page),
            Browse::Search(query) => self.search.ok_or(QUERY)?.page(base, Some(query), page),
        }
    }

    pub fn chapter_page(&self, key: &str, page: Option<u32>) -> Result<Page<'a>, String> {
        self.validate()?;
        self.check_key(key)?;
        let number = page.unwrap_or(1);
        let Some(paging) = &self.chapters.as_ref().ok_or(UNSUPPORTED)?.paging else {
            return Page::new(number, None, |_| Ok(key.to_owned()));
        };
        let parameter = paging.parameter;
        let separator = if let Some((_, query)) = key.split_once('?') {
            for pair in query.split('&') {
                let name = pair.split('=').next().ok_or(PAGE)?;
                if !identifier(name) || name == parameter {
                    return Err(PAGE.into());
                }
            }
            '&'
        } else {
            '?'
        };
        Page::new(number, Some(paging.next), |i| {
            self.link(key, &format!("{key}{separator}{parameter}={i}"), Use::Page)
        })
    }

    fn permitted(&self, url: &str, usage: Use) -> Result<(), String> {
        let target = origin(url)?;
        let matches = |base: &str| base.strip_suffix('/').unwrap_or(base) == target;
        if self.manifest.base_urls.iter().any(|s| matches(s))
            || (usage == Use::Cover && self.cover_origins.iter().any(|s| matches(s)))
        {
            Ok(())
        } else {
            Err("factory.origin".into())
        }
    }

    fn check_key(&self, key: &str) -> Result<(), String> {
        self.permitted(key, Use::Page)?;
        if resolve(key, key)? != key {
            return Err("factory.key".into());
        }
        Ok(())
    }

    pub fn link(&self, document: &str, reference: &str, usage: Use) -> Result<String, String> {
        self.permitted(document, Use::Page)?;
        let url = resolve(document, reference)?;
        self.permitted(&url, usage)?;
        Ok(url)
    }

    /// Only complete responses to the requested document may enter this parser.
    pub fn check_response(
        &self,
        requested: &str,
        response: &HostHttpResponse,
    ) -> Result<(), String> {
        self.check_key(requested)?;
        if response.status != 200
            || response.final_url != requested
            || response.body.len() > 4 * 1024 * 1024
            || response.body.trim().is_empty()
        {
            return Err("factory.response".into());
        }
        Ok(())
    }
}

pub mod novel;
mod parse;
mod source;
pub use source::{Factory, Operation, Site};

#[cfg(test)]
mod tests;

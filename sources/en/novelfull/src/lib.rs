// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/novelfull (NovelFull.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::{encode_query_component, extract_details},
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://novelfull.com";
const INVALID: &str = "source.invalid_response";

#[derive(Default)]
pub struct NovelFull;

impl Site for NovelFull {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelfull".into(),
            name: "NovelFull".into(),
            version: 1,
            lang: "en".into(),
            base_urls: vec![BASE.into()],
            nsfw: false,
            supports_latest: true,
            description: "English novels from NovelFull.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![Listing::latest(), Listing::popular()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails]
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, []) if (1..=100).contains(&page) => match browse {
                Browse::Listing("latest") => format!("{BASE}/latest-release-novel?page={page}"),
                Browse::Listing("popular") => format!("{BASE}/most-popular?page={page}"),
                Browse::Search(query) if !query.trim().is_empty() && query.len() <= 1024 => {
                    let term = encode_query_component(query.trim());
                    format!("{BASE}/search?keyword={term}&page={page}")
                }
                _ => return Err(INVALID.into()),
            },
            Operation::Details(key) if book_slug(key).is_some() => key.to_owned(),
            Operation::Chapters(key, page) if book_slug(key).is_some() => {
                let page = page.unwrap_or(1);
                if !(1..=100).contains(&page) {
                    return Err("source.limit".into());
                }
                format!("{key}?page={page}")
            }
            Operation::Content(key) if chapter_parent(key).is_some() => key.to_owned(),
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
        _: Browse<'_>,
        page: u32,
        _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in doc.select("div.archive div.row")? {
            let Some(link) = row.select_first("h3.truyen-title a[href]")? else { continue };
            let href = link.attr("href").ok_or(INVALID)?;
            let Ok(key) = def.link(BASE, href.trim(), Use::Page) else { continue };
            let title = title(&link);
            if title.is_empty() || book_slug(&key).is_none() || !seen.insert(key.clone()) {
                continue;
            }
            let cover_url = novel::cover(def, &row, BASE, ".col-xs-3 img")?;
            books.push(BookItem { key, title, author: None, cover_url });
        }
        let has_next_page = !books.is_empty() && page < 100
            && more(def, &doc, &response.final_url, page)?;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        if book_slug(key).is_none() {
            return Err(INVALID.into());
        }
        let mut details = extract_details(
            &doc, BASE, key, ".info-holder h3.title", Some(".info a"), None, None,
        ).map_err(|_| INVALID)?;
        details.cover_url = novel::cover(def, &doc, BASE, ".book img")?;
        let description = texts(&doc, ".desc-text p")?.join("\n");
        details.description = (!description.is_empty()).then_some(description);
        details.genres = texts(&doc, "div.info > div:nth-child(3) a")?;
        details.status = doc.select_first("div.info > div:nth-child(5) a")?
            .and_then(|v| match v.text().trim().to_ascii_lowercase().as_str() {
                "ongoing" => Some("Ongoing".into()),
                "complete" | "completed" => Some("Completed".into()),
                _ => None,
            });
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
        let doc = Node::parse(&response.body)?;
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for link in doc.select("ul.list-chapter li a[href]")? {
            let href = link.attr("href").ok_or(INVALID)?;
            let key = def.link(BASE, href.trim(), Use::Page)?;
            if chapter_parent(&key) != Some(slug) {
                return Err(INVALID.into());
            }
            if !seen.insert(key.clone()) {
                continue;
            }
            let title = title(&link);
            if title.is_empty() {
                return Err(INVALID.into());
            }
            chapters.push(ChapterItem { key, title, number: None, date_upload: None });
        }
        if chapters.is_empty() {
            return Err(INVALID.into());
        }
        let page = page.unwrap_or(1);
        let has_next_page = more(def, &doc, &response.final_url, page)?;
        if has_next_page && page >= 100 {
            return Err("source.limit".into());
        }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self,
        _: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = match doc.select_first("#chapter-content")? {
            Some(root) => root,
            None => doc.select_first("div.txt")?.ok_or(INVALID)?,
        };
        if root.select_first("p, img")?.is_none() {
            return Err(INVALID.into());
        }
        let pages = utilities::chapter(
            &root.outer_html(), key, ".ads, .adsbygoogle, .chapter-nav, .chapter-control", &[BASE],
        )?;
        if pages.is_empty() {
            return Err(INVALID.into());
        }
        Ok(pages)
    }
}

fn book_slug(key: &str) -> Option<&str> {
    let path = key.strip_prefix(BASE)?.strip_prefix('/')?;
    let slug = path.strip_suffix(".html").unwrap_or(path);
    (!slug.is_empty() && !slug.contains(['/', '?', '#', '.'])).then_some(slug)
}

fn chapter_parent(key: &str) -> Option<&str> {
    let (parent, name) = key.rsplit_once('/')?;
    if name.is_empty() || name.contains(['?', '#']) {
        return None;
    }
    book_slug(parent)
}

fn title(link: &Node) -> String {
    link.attr("title").filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| link.text()).trim().to_owned()
}

fn texts(doc: &Node, css: &str) -> Result<Vec<String>, String> {
    Ok(doc.select(css)?.into_iter().map(|n| n.text().trim().to_owned())
        .filter(|s| !s.is_empty()).collect())
}

// NovelFull's data-page is zero-based. The endpoint and ABI use one-based pages.
fn more(def: &Definition<'_>, doc: &Node, url: &str, page: u32) -> Result<bool, String> {
    if let Some(last) = doc.select_first("ul > li.last > a[data-page]")? {
        let index = last.attr("data-page").and_then(|s| s.parse::<u32>().ok()).ok_or(INVALID)?;
        return Ok(index >= page);
    }
    novel::has_next(def, doc, url, ".pagination a[href]", "page", page)
}

export_extended_source!(Factory<NovelFull>);

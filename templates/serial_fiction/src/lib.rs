// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from the IReader SourceFactory profiles for serialized fiction.

//! Optional HTML profile for article-based novels. Sites with custom routes can
//! call the parsers independently, or implement Site directly.
use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability, HTML_ROWS},
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterValue,
        HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Operation, Site, Use, novel};
use std::collections::BTreeSet;

pub mod archive;

const INVALID: &str = "source.invalid_response";

#[derive(Clone, Copy)]
pub struct Grid {
    pub row: &'static str,
    pub anchor: &'static str,
    pub title: &'static str,
    pub use_title_attr: bool,
    pub cover: &'static str,
}

pub trait Profile {
    const ID: &'static str;
    const NAME: &'static str;
    const LANGUAGE: &'static str;
    const ORIGIN: &'static str;
    const ADULT: bool = false;

    const LATEST: &'static str;
    const SEARCH: &'static str;
    const MAX_PAGE: u32;
    const GRID: Grid;
    const RESULTS: Grid = Self::GRID;

    const TITLE: &'static str;
    const COVER: &'static str;
    const DESCRIPTION: &'static str;
    const AUTHOR: &'static str = "";
    const GENRES: &'static str = "";
    const STATUS: &'static str = "";

    const LINKS: &'static str;
    const TITLED_LINKS: bool = false;
    const REVERSE: bool = true;
    const ARTICLE: &'static str;
}

#[derive(Default)]
pub struct Serial<P>(pub P);

impl<P: Profile> Site for Serial<P> {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: P::ID.into(), name: P::NAME.into(), lang: P::LANGUAGE.into(), version: 1,
            nsfw: P::ADULT, base_urls: vec![P::ORIGIN.into()], supports_latest: true,
            description: P::NAME.into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest()] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, []) if (1..=P::MAX_PAGE).contains(&page) => {
                let (route, query) = match browse {
                    Browse::Listing("latest") => (P::LATEST, ""),
                    Browse::Search(term) if !term.trim().is_empty() && term.len() <= 1024 =>
                        (P::SEARCH, term.trim()),
                    _ => return Err(INVALID.into()),
                };
                if page > 1 && !route.contains("{page}") { return Err("factory.page".into()); }
                let path = route.replace("{page}", &page.to_string())
                    .replace("{query}", &encode_query_component(query));
                format!("{}{path}", P::ORIGIN)
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1))
            | Operation::Content(key) if document(P::ORIGIN, key) => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let (grid, route) = match browse {
            Browse::Listing(_) => (P::GRID, P::LATEST),
            Browse::Search(_) => (P::RESULTS, P::SEARCH),
        };
        let books = grid.books(def, &Node::parse(&response.body)?, &response.final_url)?;
        let has_next_page = !books.is_empty() && page < P::MAX_PAGE && route.contains("{page}");
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let field = |css: &str| if css.is_empty() { Ok(None) } else { novel::text(&doc, css) };
        let status = field(P::STATUS)?.map(|s| {
            (if s.contains("Completed") { "Completed" } else { "Ongoing" }).to_owned()
        });
        let description = texts(&doc, P::DESCRIPTION)?.join("\n");
        Ok(BookDetails {
            key: key.into(),
            title: field(P::TITLE)?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, P::COVER)?,
            author: field(P::AUTHOR)?,
            description: (!description.is_empty()).then_some(description),
            genres: texts(&doc, P::GENRES)?,
            status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let rows = utilities::html_rows(
            &response.body, P::LINKS, &[("", "href"), ("", ""), ("", "title")], 10_000,
        )?;
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let [Some(link), label, attr] = row.as_slice() else { return Err(INVALID.into()) };
            let href = link.trim();
            if href.is_empty() || href.starts_with('#') { continue; }
            let url = def.link(key, href, Use::Page)?;
            if url == key || !seen.insert(url.clone()) { continue; }
            let preferred = if P::TITLED_LINKS { attr } else { label };
            let title = [preferred, label, attr].into_iter()
                .filter_map(|s| s.as_deref().map(str::trim)).find(|s| !s.is_empty())
                .ok_or(INVALID)?;
            chapters.push(ChapterItem {
                key: url, title: title.into(), number: None, date_upload: None,
            });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        if P::REVERSE { chapters.reverse(); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first(P::ARTICLE)?.ok_or(INVALID)?;
        if root.select_first("p, img")?.is_none() { return Err(INVALID.into()); }
        article(&root, key, "nav, footer, h1, h2, h3, h4, .ads, .adsbygoogle, .comments", &[P::ORIGIN])
    }
}

pub fn document(origin: &str, key: &str) -> bool {
    key.strip_prefix(origin).and_then(|path| path.strip_prefix('/'))
        .is_some_and(|s| !s.is_empty() && !s.starts_with('/') && !s.contains(['#', '?']))
}

impl Grid {
    pub fn books(
        self, def: &Definition<'_>, doc: &Node, url: &str,
    ) -> Result<Vec<BookItem>, String> {
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in doc.select(self.row)? {
            let child = if self.anchor.is_empty() { None } else { row.select_first(self.anchor)? };
            if !self.anchor.is_empty() && child.is_none() { continue; }
            let anchor = child.as_ref().unwrap_or(&row);
            let Some(href) = anchor.attr("href") else { continue };
            if href.trim().is_empty() || href.starts_with('#') { continue; }
            let Ok(key) = def.link(url, href.trim(), Use::Page) else { continue };
            let attr = anchor.attr("title").filter(|s| !s.trim().is_empty());
            let text = if self.title.is_empty() {
                Some(anchor.text()).filter(|s| !s.trim().is_empty())
            } else {
                novel::text(&row, self.title)?
            };
            let Some(title) = (if self.use_title_attr { attr.or(text) } else { text.or(attr) })
                else { continue };
            if !seen.insert(key.clone()) { continue; }
            let cover_url = novel::cover(def, &row, url, self.cover)?;
            books.push(BookItem { key, title: title.trim().to_owned(), author: None, cover_url });
        }
        Ok(books)
    }
}

pub fn texts(root: &Node, css: &str) -> Result<Vec<String>, String> {
    if css.is_empty() { return Ok(Vec::new()); }
    Ok(root.select(css)?.into_iter().map(|n| n.text().trim().to_owned())
        .filter(|s| !s.is_empty()).collect())
}

pub fn article(
    node: &Node, key: &str, skip: &str, image_origins: &[&str],
) -> Result<Vec<ChapterPageContent>, String> {
    let pages = utilities::chapter(&node.outer_html(), key, skip, image_origins)?;
    if pages.is_empty() { return Err("source.unavailable".into()); }
    Ok(pages)
}

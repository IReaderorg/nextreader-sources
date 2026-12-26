// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/standardebooks (StandardEbooks.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{article, texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://standardebooks.org";
const INVALID: &str = "source.invalid_response";

#[derive(Default)]
pub struct StandardEbooks;

impl Site for StandardEbooks {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.standardebooks".into(), name: "Standard Ebooks".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Standard Ebooks".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest()] }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page @ 1..=100, []) => {
                let query = match browse {
                    Browse::Listing("latest") => String::new(),
                    Browse::Search(s) if !s.trim().is_empty() && s.len() <= 512 =>
                        format!("query={}&", encode_query_component(s.trim()).replace("%20", "+")),
                    _ => return Err(INVALID.into()),
                };
                format!("{BASE}/ebooks?{query}page={page}&per-page=24")
            }
            Operation::Details(key) if book(key) => key.to_owned(),
            Operation::Chapters(key, None | Some(1)) if book(key) => format!("{key}/text/single-page"),
            Operation::Content(key) => {
                let (parent, _) = section(key).ok_or(INVALID)?;
                format!("{parent}/text/single-page")
            }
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
        let doc = Node::parse(&response.body)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in doc.select("ol li")? {
            let Some(link) = row.select_first("a[href^='/ebooks/']")? else { continue };
            let href = link.attr("href").ok_or(INVALID)?;
            let Ok(key) = def.link(BASE, href.trim(), Use::Page) else { continue };
            if !book(&key) || !seen.insert(key.clone()) { continue; }
            let title = novel::text(&row, "p[property='schema:name'], .title, h3")?
                .or_else(|| link.attr("title").filter(|s| !s.trim().is_empty()))
                .unwrap_or_else(|| key.rsplit('/').next().unwrap_or_default().replace('-', " "));
            let author = novel::text(&row, "[property='schema:name'] + p, .author, .contributors a")?;
            let cover_url = cover(def, &row, "img")?;
            books.push(BookItem { key, title, author, cover_url });
        }
        let has_next_page = !books.is_empty() && page < 100
            && (doc.select_first("a[rel=next]")?.is_some()
                || texts(&doc, "nav.pagination a")?.iter().any(|s| s.contains("Next")));
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        if !book(key) { return Err(INVALID.into()); }
        let doc = Node::parse(&response.body)?;
        let unique = |css: &str| -> Result<Vec<String>, String> {
            let mut seen = BTreeSet::new();
            Ok(texts(&doc, css)?.into_iter().filter(|s| seen.insert(s.clone())).collect())
        };
        let authors = unique("[property='schema:author'] [property='schema:name'], .author a")?.join(", ");
        Ok(BookDetails {
            key: key.into(), title: novel::text(&doc, "h1")?.ok_or(INVALID)?,
            author: (!authors.is_empty()).then_some(authors),
            description: novel::text(&doc, "section#description, .description, [property='schema:description']")?,
            genres: unique("[property='schema:keywords'] a, .tags a, section#tags a")?,
            cover_url: cover(def, &doc, "img.cover, picture source, figure img")?,
            status: Some("Completed".into()),
        })
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut chapters = Vec::new();
        let rows = utilities::html_rows(
            &response.body, "section", &[("", "epub:type"), ("h1, h2, h3, h4", "")], 10_000,
        )?;
        for row in rows {
            let [Some(kind), title] = row.as_slice() else { continue };
            if !chapter(kind) { continue; }
            let index = chapters.len();
            let title = title.as_deref().map(str::trim).filter(|s| !s.is_empty())
                .map(|s| s.chars().take(200).collect::<String>())
                .unwrap_or_else(|| format!("Chapter {}", index + 1));
            chapters.push(ChapterItem {
                key: format!("{key}?section={index}"), title,
                number: Some((index + 1) as f32), date_upload: None,
            });
        }
        if chapters.is_empty() {
            if Node::parse(&response.body)?.select_first("main p, article p, body > p, section p, pre")?.is_none() {
                return Err("source.unavailable".into());
            }
            chapters.push(ChapterItem {
                key: format!("{key}?section=-1"), title: "Full text".into(), number: Some(1.0), date_upload: None,
            });
        }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let (_, wanted) = section(key).ok_or(INVALID)?;
        let doc = Node::parse(&response.body)?;
        let mut sections = doc.select("section")?.into_iter()
            .filter(|s| s.attr("epub:type").is_some_and(|kind| chapter(&kind)));
        let node = if wanted >= 0 {
            sections.nth(wanted as usize).ok_or("source.removed")?
        } else {
            if sections.next().is_some() { return Err("source.stale".into()); }
            doc.select_first("main, body")?.ok_or(INVALID)?
        };
        article(&node, &response.final_url, "nav, [role=doc-footnote], section section[epub\\:type~=chapter]", &[BASE])
    }
}

fn book(key: &str) -> bool {
    let Some(path) = key.strip_prefix("https://standardebooks.org/ebooks/") else { return false };
    let Some((author, title)) = path.split_once('/') else { return false };
    !author.is_empty() && !title.is_empty() && !title.contains('/') && !path.contains(['?', '#'])
}

fn section(key: &str) -> Option<(&str, i32)> {
    let (parent, part) = key.split_once("?section=")?;
    let id = part.parse::<i32>().ok()?;
    (book(parent) && (-1..10_000).contains(&id) && id.to_string() == part).then_some((parent, id))
}

fn chapter(kind: &str) -> bool {
    kind.contains("chapter") && !kind.contains("frontmatter") && !kind.contains("backmatter")
}

fn cover(def: &Definition<'_>, row: &Node, css: &str) -> Result<Option<String>, String> {
    let Some(image) = row.select_first(css)? else { return Ok(None) };
    Ok([image.attr("srcset"), image.attr("src")].into_iter().flatten()
        .filter_map(|s| def.link(BASE, s.split_whitespace().next()?, Use::Cover).ok()).next())
}

export_extended_source!(Factory<StandardEbooks>);

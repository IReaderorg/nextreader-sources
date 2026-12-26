// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/ru/ranobes (Ranobes.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{Grid, article, document};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://ranobes.com";
const INVALID: &str = "source.invalid_response";

#[derive(Default)]
pub struct Ranobes;

impl Site for Ranobes {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.ru.ranobes".into(), name: "Ranobes".into(),
            lang: "ru".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Ranobes".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest()] }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        // The original sort control always used this single Russian archive.
        let url = match action {
            Operation::Catalog(Browse::Listing("latest"), 1, []) => format!("{BASE}/ranobe/"),
            Operation::Catalog(Browse::Listing("latest"), page @ 2..=100, []) =>
                format!("{BASE}/ranobe/page/{page}/"),
            Operation::Catalog(Browse::Search(s), 1, []) if !s.trim().is_empty() && s.len() <= 1024 => {
                let query = encode_query_component(s.trim());
                format!("{BASE}/index.php?do=search&subaction=search&search_start=0&full_search=1&result_from=1&story={query}")
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if slug(key).is_some() =>
                key.to_owned(),
            Operation::Content(key) if document(BASE, key)
                && key.starts_with("https://ranobes.com/chapters/") && key.ends_with(".html") => key.to_owned(),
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
        let grid = Grid {
            row: "a[href*='/ranobe/']", anchor: "", title: "", use_title_attr: true, cover: "img",
        };
        let mut books = grid.books(def, &Node::parse(&response.body)?, &response.final_url)?;
        books.retain(|b| b.title != "Ранобэ" && slug(&b.key).is_some());
        let has_next_page = matches!(browse, Browse::Listing(_)) && !books.is_empty() && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        if slug(key).is_none() { return Err(INVALID.into()); }
        let doc = Node::parse(&response.body)?;
        let cover_url = novel::cover(def, &doc, key, ".novel-cover img, .full-text img")?
            .or(doc.select_first("meta[property='og:image']")?.and_then(|n| n.attr("content"))
                .and_then(|v| def.link(key, &v, Use::Cover).ok()));
        Ok(BookDetails {
            key: key.into(), title: novel::text(&doc, "h1, .novel-title")?.ok_or(INVALID)?,
            author: novel::text(&doc, ".author, .novel-info .author")?,
            description: novel::text(&doc, ".cont-text, .description, .full-text")?,
            cover_url, genres: Vec::new(), status: None,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let prefix = format!("{BASE}/chapters/{}/", slug(key).ok_or(INVALID)?);
        if Node::parse(&response.body)?.select_first(".chapters .load-more, .chapters [aria-busy=true]")?.is_some() {
            return Err("page.incomplete".into());
        }
        let rows = utilities::html_rows(
            &response.body, "a[href*='/chapters/']", &[("", "href"), ("", "")], 10_000,
        )?;
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let [Some(href), Some(name)] = row.as_slice() else { continue };
            let title = name.trim();
            if title.is_empty() || title.contains("Оглавление") || title.contains("Начать чтение") { continue; }
            let Ok(url) = def.link(key, href.trim(), Use::Page) else { continue };
            if !url.starts_with(&prefix) || !url.ends_with(".html") || !seen.insert(url.clone()) { continue; }
            chapters.push(ChapterItem { key: url, title: title.into(), number: None, date_upload: None });
        }
        if chapters.is_empty() { return Err("page.incomplete".into()); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first(".text, .chapter-content, .entry-content")?.ok_or("source.unavailable")?;
        if root.select_first("p, img")?.is_none() { return Err(INVALID.into()); }
        article(&root, key, "nav, .ads, .comments", &[BASE])
    }
}

fn slug(key: &str) -> Option<&str> {
    let path = key.strip_prefix("https://ranobes.com/ranobe/")?.strip_suffix(".html")?;
    let slug = path.split_once('-').filter(|(id, _)| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
        .map_or(path, |(_, slug)| slug);
    (!slug.is_empty() && !slug.contains(['/', '#', '?'])).then_some(slug)
}

export_extended_source!(Factory<Ranobes>);

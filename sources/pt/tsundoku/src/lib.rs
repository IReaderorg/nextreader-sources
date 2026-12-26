// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/pt/tsundoku (Tsundoku.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{Grid, article, document, texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://tsundoku.com.br";
const INVALID: &str = "source.invalid_response";
const ORDER: &[(&str, &str)] = &[
    ("Padrão", ""),
    ("A-Z", "title"),
    ("Z-A", "titlereverse"),
    ("Atualização", "update"),
    ("Recentes", "latest"),
    ("Popular", "popular"),
];

#[derive(Default)]
pub struct Tsundoku;

impl Site for Tsundoku {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.pt.tsundoku".into(), name: "Tsundoku Traduções".into(),
            lang: "pt".into(), version: 1, nsfw: true,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Tsundoku Traduções".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest()] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Ordenar por".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, filters) if (1..=100).contains(&page) => {
                let mut url = format!("{BASE}/manga/?");
                if page > 1 { url.push_str(&format!("page={page}&")); }
                url.push_str("type=novel");
                match browse {
                    Browse::Listing("latest") => {
                        let sort = if filters.is_empty() { "latest" } else { order(filters)? };
                        if !sort.is_empty() { url.push_str(&format!("&order={sort}")); }
                    }
                    Browse::Search(s) if !s.trim().is_empty() && s.len() <= 1024 => {
                        url.push_str("&title=");
                        url.push_str(&encode_query_component(s.trim()));
                    }
                    _ => return Err(INVALID.into()),
                }
                url
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1))
            | Operation::Content(key) if document(BASE, key) => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, _: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let grid = Grid {
            row: ".listupd .bsx", anchor: "a", title: ".tt", use_title_attr: false, cover: "img",
        };
        let books = grid.books(def, &doc, &response.final_url)?;
        let has_next_page = !books.is_empty() && page < 100 && doc.select_first(".hpage .r")?.is_some();
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let mut author = None;
        let mut status = None;
        for metadata in texts(&doc, ".tsinfo .imptdt")? {
            let line = metadata.trim();
            if let Some(value) = line.strip_prefix("Autor") {
                let name = value.trim().trim_start_matches(':').trim();
                if !name.is_empty() { author = Some(name.to_owned()); }
            }
            if line.starts_with("Status") {
                let value = line.to_lowercase();
                if value.contains("ongoing") || value.contains("andamento") {
                    status = Some("Ongoing".into());
                } else if value.contains("completed") || value.contains("completo") {
                    status = Some("Completed".into());
                }
            }
        }
        let description = texts(&doc, ".entry-content.entry-content-single > div")?.join("\n");
        Ok(BookDetails {
            key: key.into(), title: novel::text(&doc, "h1.entry-title")?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, ".main-info .thumb img")?,
            description: (!description.is_empty()).then_some(description),
            author, status, genres: texts(&doc, ".mgen a")?,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let rows = utilities::html_rows(
            &response.body, "#chapterlist ul > li:not(.locked):not(.premium)",
            &[("a", "href"), (".chapternum", ""), (".fa-lock", "")], 10_000,
        )?;
        let mut seen = BTreeSet::new();
        let mut chapters = Vec::new();
        for row in rows {
            let [Some(href), Some(name), None] = row.as_slice() else { continue };
            let url = def.link(key, href.trim(), Use::Page)?;
            if name.trim().is_empty() || !seen.insert(url.clone()) { continue; }
            chapters.push(ChapterItem { key: url, title: name.trim().into(), number: None, date_upload: None });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        chapters.reverse();
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let root = Node::parse(&response.body)?.select_first("#readerarea")?.ok_or(INVALID)?;
        article(&root, key, ".ads, nav", &[BASE])
    }
}

fn order(filters: &[FilterValue]) -> Result<&'static str, String> {
    match filters {
        [] => Ok(ORDER[0].1),
        [field] if field.id == "sort" => ORDER.iter()
            .find(|(name, _)| *name == field.value.as_str()).map(|(_, code)| *code)
            .ok_or_else(|| INVALID.into()),
        _ => Err(INVALID.into()),
    }
}

export_extended_source!(Factory<Tsundoku>);

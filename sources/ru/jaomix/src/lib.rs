// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/ru/jaomix (Jaomix.kt).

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

const BASE: &str = "https://jaomix.ru";
const INVALID: &str = "source.invalid_response";
const ORDER: &[(&str, &str)] = &[
    ("Топ недели", "topweek"),
    ("По алфавиту", "alphabet"),
    ("По дате обновления", "upd"),
    ("По дате создания", "new"),
    ("По просмотрам", "count"),
];

#[derive(Default)]
pub struct Jaomix;

impl Site for Jaomix {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.ru.jaomix".into(), name: "Jaomix".into(),
            lang: "ru".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: false,
            description: "Jaomix".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular()] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Сортировка".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), page @ 1..=100, _) if !s.trim().is_empty() && s.len() <= 1024 => {
                let query = encode_query_component(s.trim());
                let button = encode_query_component("Поиск по названию");
                format!("{BASE}/?searchrn={query}&but={button}&sortby=upd&gpage={page}")
            }
            Operation::Catalog(Browse::Listing("popular"), page @ 1..=100, filters) =>
                format!("{BASE}/?searchrn&sortby={}&gpage={page}", order(filters)?),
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
        let grid = Grid {
            row: "div.block-home > div.one", anchor: "div.img-home > a",
            title: "", use_title_attr: true, cover: "div.img-home > a > img",
        };
        let mut books = grid.books(def, &Node::parse(&response.body)?, &response.final_url)?;
        for book in &mut books {
            if let Some(cover) = &mut book.cover_url {
                *cover = cover.replace("-150x150.", ".");
            }
        }
        let has_next_page = !books.is_empty() && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let mut author = None;
        let mut genres = Vec::new();
        let mut status = None;
        for row in texts(&doc, "#info-book > p")? {
            let Some((label, value)) = row.split_once(':') else { continue };
            let value = value.trim();
            match label.trim() {
                "Автор" if !value.is_empty() => author = Some(value.to_owned()),
                "Жанры" => genres = value.split(',').map(str::trim).filter(|s| !s.is_empty())
                    .map(str::to_owned).collect(),
                "Статус" => {
                    let state = value.to_lowercase();
                    if state.contains("продолжается") { status = Some("Ongoing".into()); }
                    else if state.contains("заверш") || state.contains("закончен") {
                        status = Some("Completed".into());
                    }
                }
                _ => {}
            }
        }
        Ok(BookDetails {
            key: key.into(), title: novel::text(&doc, "div.desc-book > h1")?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, "div.img-book > img")?,
            description: novel::text(&doc, "div#desc-tab")?, author, genres, status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let rows = utilities::html_rows(
            &response.body, "div.title a[href][title]", &[("", "href"), ("", "title")], 10_000,
        )?;
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows.into_iter().rev() {
            let [Some(href), Some(name)] = row.as_slice() else { return Err(INVALID.into()) };
            let url = def.link(key, href.trim(), Use::Page)?;
            if !document(BASE, &url) || name.trim().is_empty() || !seen.insert(url.clone()) { continue; }
            chapters.push(ChapterItem {
                key: url, title: name.trim().into(), number: Some((chapters.len() + 1) as f32), date_upload: None,
            });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first("div.entry-content")?.ok_or(INVALID)?;
        article(&root, key, "div.adblock-service, nav, .ads", &[BASE])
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

export_extended_source!(Factory<Jaomix>);

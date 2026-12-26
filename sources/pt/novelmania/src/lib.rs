// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/pt/novelmania (NovelMania.kt).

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

const BASE: &str = "https://novelmania.com.br";
const INVALID: &str = "source.invalid_response";
const ORDER: &[(&str, &str)] = &[
    ("Qualquer ordem", ""),
    ("Ordem alfabética", "1"),
    ("Nº de Capítulos", "2"),
    ("Popularidade", "3"),
    ("Novidades", "4"),
];

#[derive(Default)]
pub struct NovelMania;

impl Site for NovelMania {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.pt.novelmania".into(), name: "Novel Mania".into(),
            lang: "pt".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: false,
            description: "Novel Mania".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular()] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Ordenar".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, filters) if (1..=100).contains(&page) => {
                let query = match browse {
                    Browse::Listing("popular") => String::new(),
                    Browse::Search(s) if !s.trim().is_empty() && s.len() <= 1024 =>
                        encode_query_component(s.trim()),
                    _ => return Err(INVALID.into()),
                };
                let order = order(filters)?;
                format!("{BASE}/novels?titulo={query}&categoria=&status=&nacionalidade=&ordem={order}&page%5Bpage%5D={page}")
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1))
            | Operation::Content(key) if document(BASE, key) && key.starts_with("https://novelmania.com.br/novels/") =>
                key.to_owned(),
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
            row: "div.top-novels.dark.col-6 > div.row.mb-2", anchor: "a.novel-title",
            title: "a.novel-title > h5", use_title_attr: false, cover: "img.card-image",
        };
        let books = grid.books(def, &Node::parse(&response.body)?, &response.final_url)?;
        let has_next_page = !books.is_empty() && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let text = |css: &str| novel::text(&doc, css);
        let description = texts(&doc, ".tab-pane.fade.show.active > div.text > p")?.join("\n\n");
        let status = match text(".novel-info > span.authors.mb-3")?.as_deref() {
            Some("Ativo") => Some("Ongoing".into()),
            Some("Pausado") => Some("Hiatus".into()),
            Some("Completo") => Some("Completed".into()),
            _ => None,
        };
        Ok(BookDetails {
            key: key.into(), title: text(".novel-info h1")?.ok_or(INVALID)?,
            author: text(".novel-info > span.authors.mb-1")?,
            description: (!description.is_empty()).then_some(description),
            cover_url: novel::cover(def, &doc, key, ".novel-img > img.img-responsive")?,
            genres: texts(&doc, "div.tags > ul.list-tags.mb-0 > li > a")?,
            status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let rows = utilities::html_rows(
            &response.body, "div.accordion.capitulo ol > li > a[href]",
            &[("", "href"), ("span.sub-vol", ""), ("strong", ""), ("", "")], 10_000,
        )?;
        let mut seen = BTreeSet::new();
        let mut chapters = Vec::new();
        for row in rows {
            let [Some(href), volume, chapter, text] = row.as_slice() else { return Err(INVALID.into()) };
            let url = def.link(key, href.trim(), Use::Page)?;
            if !url.starts_with(&format!("{}/", key.trim_end_matches('/'))) { return Err(INVALID.into()); }
            if !seen.insert(url.clone()) { continue; }
            let mut title = [volume, chapter].into_iter().filter_map(|s| s.as_deref())
                .map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" - ");
            if title.is_empty() { title = text.as_deref().unwrap_or_default().trim().to_owned(); }
            if title.is_empty() { return Err(INVALID.into()); }
            chapters.push(ChapterItem { key: url, title, number: None, date_upload: None });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let root = Node::parse(&response.body)?.select_first("div#chapter-content")?.ok_or(INVALID)?;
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

export_extended_source!(Factory<NovelMania>);

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/tu/novelgecesi (NovelGecesi.kt).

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

const BASE: &str = "https://www.novelgecesi.com";
const INVALID: &str = "source.invalid_response";
const ORDER: &[(&str, &str)] = &[
    ("Popüler", "popular"),
    ("En Yeni", "newest"),
    ("En Eski", "oldest"),
    ("Puan", "rating"),
];

#[derive(Default)]
pub struct NovelGecesi;

impl Site for NovelGecesi {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.tr.novelgecesi".into(), name: "Novel Gecesi".into(),
            lang: "tr".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Novel Gecesi".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing { id: "popular".into(), label: "Popüler".into() }, Listing { id: "latest".into(), label: "En Yeni".into() }, Listing { id: "rating".into(), label: "Puan".into() }] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Sıralama".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails] }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let def = self.definition();
        let page = page.unwrap_or(1);
        if page == 1 {
            let detail = def.response(self, Operation::Chapters(key, None))?;
            let doc = Node::parse(&detail.body)?;
            let has_index = doc.select("a[href*='chaptersPage']")?.into_iter().any(|a| {
                a.attr("href").and_then(|href| def.link(key, &href, Use::Page).ok())
                    .is_some_and(|url| url.split_once('?').is_some_and(|(path, query)| {
                        path.trim_end_matches('/') == key.trim_end_matches('/')
                            && query.split('&').any(|pair| pair == "chaptersPage=1")
                    }))
            });
            if !has_index { return self.parse_chapters(&def, key, None, &detail); }
        }
        def.fetch_chapters(self, key, Some(page))
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), 1, _) if !s.trim().is_empty() && s.len() <= 1024 =>
                format!("{BASE}/?q={}", encode_query_component(s.trim())),
            Operation::Catalog(Browse::Listing(id), page, filters) if (1..=50).contains(&page) => {
                let mode = if filters.is_empty() {
                    match id {
                        "latest" => "newest",
                        "popular" | "rating" => id,
                        _ => return Err(INVALID.into()),
                    }
                } else { order(filters)? };
                format!("{BASE}/seriler?sort={mode}&page={page}")
            }
            Operation::Details(key) | Operation::Chapters(key, None) | Operation::Content(key)
                if document(BASE, key) => key.to_owned(),
            Operation::Chapters(key, Some(page @ 1..=100)) if document(BASE, key) =>
                format!("{}?chaptersPage={page}", key.trim_end_matches('/')),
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
            row: "div.series-card", anchor: "div.series-image a", title: "h3.series-title a",
            use_title_attr: false, cover: "div.series-image img",
        };
        let books = grid.books(def, &Node::parse(&response.body)?, &response.final_url)?;
        let has_next_page = matches!(browse, Browse::Listing(_)) && !books.is_empty() && page < 50;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let field = |css: &str| novel::text(&doc, css);
        let status = field("span.series-status")?.and_then(|s| {
            let value = s.to_lowercase();
            if value.contains("devam") { Some("Ongoing".into()) }
            else if value.contains("tamamlandı") { Some("Completed".into()) }
            else if value.contains("askıda") { Some("Hiatus".into()) }
            else if value.contains("bırakıldı") { Some("Cancelled".into()) }
            else { None }
        });
        Ok(BookDetails {
            key: key.into(), title: field("h1.series-title")?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, "div.series-cover img")?,
            description: field("#series-description")?, author: field("span.series-author")?,
            genres: texts(&doc, "span.badge-secondary, a.genre-tag")?, status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let prefix = format!("{}/", key.trim_end_matches('/'));
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let fields = [("", "href"), (".episode-title", ""), ("", ""), ("", "class")];
        for row in utilities::html_rows(&response.body, "a[href]:not(.locked)", &fields, 10_000)? {
            let [Some(link), heading, fallback, class] = row.as_slice() else { continue };
            let href = link.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
            let Ok(url) = def.link(key, href, Use::Page) else { continue };
            if !url.strip_prefix(&prefix).is_some_and(|s| !s.is_empty() && !s.contains('/')) { continue; }
            let title = heading.as_ref().or(fallback.as_ref()).map(|s| s.trim()).unwrap_or_default();
            if title.is_empty() { continue; }
            let number = title.strip_prefix("Bölüm ").and_then(|s| s.split_whitespace().next())
                .and_then(|s| s.trim_end_matches([':', '.', ',']).replace(',', ".").parse::<f32>().ok())
                .filter(|n| n.is_finite());
            let episode = class.as_ref().is_some_and(|s| s.split_whitespace().any(|v| v == "episode-link"));
            if (number.is_some() || episode) && seen.insert(url.clone()) {
                chapters.push(ChapterItem { key: url, title: title.into(), number, date_upload: None });
            }
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        let doc = Node::parse(&response.body)?;
        let page = page.unwrap_or(1);
        let has_next_page = novel::has_next(def, &doc, key, "a[href*='chaptersPage']", "chaptersPage", page)?;
        if has_next_page && page >= 100 { return Err("source.limit".into()); }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let node = Node::parse(&response.body)?.select_first("#novel-content .content-text")?.ok_or(INVALID)?;
        let pages = article(&node, key, ".ads, nav", &[BASE])?;
        let [ChapterPageContent::Text { text }] = pages.as_slice() else { return Ok(pages) };
        let mut parts = Vec::new();
        let mut start = 0;
        for (i, c) in text.char_indices() {
            if matches!(c, '.' | '!' | '?') {
                let end = i + 1;
                if text[end..].trim_start().starts_with(|ch: char| ch.is_uppercase() || ch == '[') {
                    parts.push(ChapterPageContent::Text { text: text[start..end].trim().into() });
                    start = end;
                }
            }
        }
        if !text[start..].trim().is_empty() {
            parts.push(ChapterPageContent::Text { text: text[start..].trim().into() });
        }
        Ok(parts)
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

export_extended_source!(Factory<NovelGecesi>);

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/wuxiaworldsiteco (WuxiaWorld.kt).

use nextreader_source_sdk::{
    capabilities::{HTML_ROWS, CHAPTER_HTML, Capability, DATES},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{Grid, article, document, texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://wuxiaworldsite.co";
const INVALID: &str = "source.invalid_response";

#[derive(Default)]
pub struct WuxiaWorld;

impl Site for WuxiaWorld {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.wuxiaworldsiteco".into(), name: "WuxiaWorldSite.co".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "WuxiaWorldSite.co".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![HTML_ROWS.required(), CHAPTER_HTML.required(), DATES.optional()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest(), Listing::popular()] }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails] }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let def = self.definition();
        let response = def.response(self, Operation::Chapters(key, page))?;
        let doc = Node::parse(&response.body)?;
        let id = doc.select_first(".story-introduction__toggler span")?.and_then(|n| n.attr("data-id"))
            .filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_digit()))
            .ok_or(INVALID)?;
        let url = format!("{BASE}/get-full-list.ajax?id={id}");
        let mut request = HostHttpRequest::get(url.clone());
        request.allow_redirects = false;
        request.use_cookies = false;
        let index = self.send(&request)?;
        def.check_response(&url, &index)?;
        self.parse_chapters(&def, key, page, &index)
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let mut req = match action {
            Operation::Catalog(Browse::Search(s), 1, []) if !s.trim().is_empty() && s.len() <= 512 =>
                HostHttpRequest::get(format!("{BASE}/search/{}", encode_query_component(s.trim()))),
            Operation::Catalog(Browse::Listing(id), page @ 1..=100, []) => {
                let mode = match id {
                    "latest" => "real_time",
                    "popular" => "views",
                    _ => return Err(INVALID.into()),
                };
                let body = format!("count=6&genres_include=&keyword=&limit=6&order_by={mode}&order_type=DESC&page={page}");
                let mut form = HostHttpRequest::post(format!("{BASE}/ajax-story.ajax"), body);
                form.headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
                form
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1))
            | Operation::Content(key) if document(BASE, key) => HostHttpRequest::get(key),
            _ => return Err(INVALID.into()),
        };
        req.allow_redirects = false;
        req.use_cookies = false;
        Ok(req)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let grid = Grid { row: ".item", anchor: "a", title: "", use_title_attr: true, cover: "img" };
        let books = grid.books(def, &doc, &response.final_url)?;
        let has_next_page = matches!(browse, Browse::Listing(_)) && !books.is_empty() && page < 100
            && doc.select_first(".paging_section")?.is_some();
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let description = texts(&doc, ".story-introduction-content p")?.join("\n\n");
        let status = novel::text(&doc, ".a_tag_item:last-child")?.and_then(|v| {
            let value = v.to_ascii_lowercase();
            if value.contains("completed") { Some("Completed".into()) }
            else if value.contains("ongoing") { Some("Ongoing".into()) }
            else { None }
        });
        Ok(BookDetails {
            key: key.into(), title: novel::text(&doc, "h1.heading_read")?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, ".img-read img")?,
            author: novel::text(&doc, ".content-reading p")?,
            description: (!description.is_empty()).then_some(description),
            genres: texts(&doc, ".tags a")?, status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut dates = Vec::new();
        for row in utilities::html_rows(&response.body, "a[href]", &[("", "href"), ("", ""), ("i", "")], 10_000)? {
            let [Some(href), Some(name), date] = row.as_slice() else { continue };
            let url = def.link(key, href.trim(), Use::Page)?;
            if !document(BASE, &url) || url == key || !seen.insert(url.clone()) { continue; }
            let date = date.as_deref().map(str::trim).unwrap_or_default();
            let title = name.trim().strip_suffix(date).unwrap_or(name).trim().to_owned();
            if title.is_empty() { return Err(INVALID.into()); }
            dates.push(if date.len() <= 128 { date.to_owned() } else { String::new() });
            chapters.push(ChapterItem { key: url, title, number: None, date_upload: None });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        if DATES.supported() && dates.iter().any(|s| !s.is_empty()) {
            let reference = response.headers.iter()
                .find_map(|(k, v)| k.eq_ignore_ascii_case("date").then_some(v.as_str()));
            let input: Vec<_> = dates.iter().map(String::as_str).collect();
            for (chapter, date) in chapters.iter_mut().zip(utilities::dates(&input, reference)?) {
                chapter.date_upload = date;
            }
        }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first(".content-story")?.ok_or(INVALID)?;
        if root.select_first(".locked, .paywall")?.is_some() { return Err("source.subscription".into()); }
        article(&root, key, ".content-story > p:first-of-type, .ads, nav", &[BASE])
    }
}

export_extended_source!(Factory<WuxiaWorld>);

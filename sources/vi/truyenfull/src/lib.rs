// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/vi/truyenfull (TruyenFull.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{article, document, texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://truyenfull.io";
const INVALID: &str = "source.invalid_response";
const ORDER: &[(&str, &str)] = &[
    ("Truyện mới cập nhật", "truyen-moi"),
    ("Truyện hot", "truyen-hot"),
    ("Truyện full", "truyen-full"),
    ("Tiên hiệp hay", "tien-hiep-hay"),
    ("Kiếm hiệp hay", "kiem-hiep-hay"),
    ("Truyện teen hay", "truyen-teen-hay"),
    ("Ngôn tình hay", "ngon-tinh-hay"),
    ("Ngôn tình ngược", "ngon-tinh-nguoc"),
    ("Ngôn tình sủng", "ngon-tinh-sung"),
    ("Ngôn tình hài", "ngon-tinh-hai"),
    ("Đam mỹ hay", "dam-my-hay"),
    ("Đam mỹ hài", "dam-my-hai"),
    ("Đam mỹ h văn", "dam-my-h-van"),
    ("Đam mỹ sắc", "dam-my-sac"),
];

#[derive(Default)]
pub struct TruyenFull;

impl Site for TruyenFull {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.vi.truyenfull".into(), name: "Truyện Full".into(),
            lang: "vi".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Truyện Full".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular(), Listing::latest()] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Sắp xếp".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, filters) if (1..=100).contains(&page) => match browse {
                Browse::Search(s) if !s.trim().is_empty() && s.len() <= 1024 => {
                    let term = encode_query_component(s.trim());
                    format!("{BASE}/tim-kiem?tukhoa={term}&page={page}")
                }
                Browse::Listing(id @ ("latest" | "popular")) => {
                    let category = if filters.is_empty() && id == "popular" { "truyen-hot" } else { order(filters)? };
                    format!("{BASE}/danh-sach/{category}/trang-{page}")
                }
                _ => return Err(INVALID.into()),
            },
            Operation::Chapters(key, Some(page @ 2..=100)) if book(key) =>
                format!("{}/trang-{page}/", key.trim_end_matches('/')),
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if book(key) =>
                key.to_owned(),
            Operation::Content(key) if document(BASE, key) && key.contains("/chuong-") => key.to_owned(),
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
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in Node::parse(&response.body)?.select(".list-truyen .row")? {
            let Some(link) = row.select_first("h3.truyen-title > a[href]")? else { continue };
            let href = link.attr("href").ok_or(INVALID)?;
            let Ok(key) = def.link(&response.final_url, href.trim(), Use::Page) else { continue };
            let title = link.text().trim().to_owned();
            if !book(&key) || title.is_empty() || !seen.insert(key.clone()) { continue; }
            let cover_url = row.select_first("div[data-classname=cover]")?
                .and_then(|el| el.attr("data-image"))
                .and_then(|url| def.link(BASE, url.trim(), Use::Cover).ok());
            books.push(BookItem { key, title, author: None, cover_url });
        }
        let has_next_page = !books.is_empty() && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let title = doc.select_first("div.book > img")?.and_then(|image| image.attr("alt"))
            .map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).ok_or(INVALID)?;
        let mut author = None;
        let mut genres = Vec::new();
        let mut status = None;
        for row in doc.select(".info > div")? {
            let Some(label) = novel::text(&row, "h3")? else { continue };
            match label.trim_end_matches(':') {
                "Tác giả" => {
                    let name = row.text().trim().trim_start_matches("Tác giả").trim_start_matches(':').trim().to_owned();
                    author = (!name.is_empty()).then_some(name);
                }
                "Thể loại" => genres = texts(&row, "a")?,
                "Trạng thái" => {
                    status = match novel::text(&row, "h3 + *")?.as_deref() {
                        Some("Full") => Some("Completed".into()),
                        Some("Đang ra") => Some("Ongoing".into()),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        Ok(BookDetails {
            key: key.into(), title, author, genres, status,
            cover_url: novel::cover(def, &doc, key, "div.book > img")?,
            description: novel::text(&doc, "div.desc-text")?,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let page = page.unwrap_or(1);
        let prefix = format!("{}/", key.trim_end_matches('/'));
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in utilities::html_rows(
            &response.body, "ul.list-chapter > li > a[href]", &[("", "href"), ("", "")], 10_000,
        )? {
            let [Some(href), Some(name)] = row.as_slice() else { return Err(INVALID.into()) };
            let url = def.link(key, href.trim(), Use::Page)?;
            let tail = url.strip_prefix(&prefix).and_then(|p| p.strip_prefix("chuong-")).ok_or(INVALID)?;
            let number = tail.split(['-', '/']).next().and_then(|s| s.parse::<u32>().ok()).map(|n| n as f32);
            let title = name.trim().to_owned();
            if title.is_empty() || number.is_none() { return Err(INVALID.into()); }
            if seen.insert(url.clone()) {
                chapters.push(ChapterItem { key: url, title, number, date_upload: None });
            }
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        let mut has_next_page = false;
        for row in utilities::html_rows(
            &response.body, "ul.pagination.pagination-sm > li > a[href]", &[("", "href")], 256,
        )? {
            let [Some(link)] = row.as_slice() else { continue };
            let href = link.split('#').next().unwrap_or_default();
            if let Ok(url) = def.link(key, href, Use::Page)
                && let Some(n) = url.strip_prefix(&prefix).and_then(|p| p.strip_prefix("trang-"))
                && n.trim_end_matches('/').parse::<u32>().is_ok_and(|value| value > page)
            {
                has_next_page = true;
            }
        }
        if has_next_page && page >= 100 { return Err("source.limit".into()); }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first("#chapter-c")?.ok_or(INVALID)?;
        let mut pages = article(&root, key, ".ads, nav", &[BASE])?;
        if let Some(text) = novel::text(&doc, ".chapter-title")?
            && !matches!(pages.first(), Some(ChapterPageContent::Text { text: s }) if *s == text)
        {
            pages.insert(0, ChapterPageContent::Text { text });
        }
        Ok(pages)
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

fn book(key: &str) -> bool {
    document(BASE, key) && key.strip_prefix("https://truyenfull.io/")
        .is_some_and(|s| !s.trim_end_matches('/').contains('/'))
}

export_extended_source!(Factory<TruyenFull>);

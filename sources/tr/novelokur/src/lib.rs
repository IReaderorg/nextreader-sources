// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/tu/novelokur (NovelOkur.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, UTILITIES, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{Grid, article, document, texts, archive};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;
use serde_json::Value;

const BASE: &str = "https://novelokur.com.tr";
const INVALID: &str = "source.invalid_response";
const FORM: &str = r#"formData\.append\(\s*['"]nonce['"]\s*,\s*['"]([a-zA-Z0-9]+)['"]"#;
const GRID: Grid = Grid {
    row: "a.novel-card-horizontal[href]", anchor: "", title: ".title",
    use_title_attr: false, cover: ".cover img",
};

#[derive(Default)]
pub struct NovelOkur;

impl Site for NovelOkur {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.tr.novelokur".into(), name: "Novel Okur".into(),
            lang: "tr".into(), version: 1, nsfw: true,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Novel Okur".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required(), UTILITIES.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest()] }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, []) if (1..=100).contains(&page) => match browse {
                Browse::Listing("latest") => format!("{BASE}/novel/"),
                Browse::Search(s) if !s.trim().is_empty() && s.len() <= 1024 =>
                    format!("{BASE}/novel/?search={}", encode_query_component(s.trim())),
                _ => return Err(INVALID.into()),
            },
            Operation::Details(key) | Operation::Chapters(key, None | Some(1))
                if document(BASE, key) && key.starts_with("https://novelokur.com.tr/novel/") => key.to_owned(),
            Operation::Content(key) if document(BASE, key) && key.starts_with("https://novelokur.com.tr/chapter/") =>
                key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32, filters: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let (doc, more) = if page > 1 {
            let term = match browse { Browse::Search(s) => s.trim(), _ => "" };
            let data: Value = archive::query(
                self, Operation::Catalog(browse, page, filters), def, BASE, &response.body, FORM,
                &[("action", "load_more_novels"), ("page", &page.to_string()), ("status", ""),
                  ("language", ""), ("orderby", "name"), ("genre", ""), ("search", term), ("nonce", "")],
            )?;
            let html = data["html"].as_str().ok_or(INVALID)?;
            (Node::parse(html)?, archive::more(&data, page, "max_pages")?)
        } else {
            let doc = Node::parse(&response.body)?;
            let more = doc.select_first("#novel-grid")?.and_then(|n| n.attr("data-max-pages"))
                .and_then(|v| v.parse::<u32>().ok()).is_some_and(|last| last > 1);
            (doc, more)
        };
        let mut books = GRID.books(def, &doc, &response.final_url)?;
        books.retain(|b| b.key.starts_with("https://novelokur.com.tr/novel/") && document(BASE, &b.key));
        let has_next_page = !books.is_empty() && more && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let text = |css: &str| novel::text(&doc, css);
        let status = match text(".status-badge")?.as_deref() {
            Some("Tamamlandı") => Some("Completed".into()),
            Some("Devam Ediyor") => Some("Ongoing".into()),
            _ => None,
        };
        Ok(BookDetails {
            key: key.into(), title: text("h1.novel-title")?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, ".novel-cover img")?,
            author: text(".novel-info .author-name")?,
            description: text("#novelSynopsis")?,
            genres: texts(&doc, ".novel-tags a")?, status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut add = |href: &str, name: &str| -> Result<(), String> {
            let url = def.link(key, href.trim(), Use::Page)?;
            if !url.starts_with("https://novelokur.com.tr/chapter/") || !document(BASE, &url) {
                return Err(INVALID.into());
            }
            let title = name.trim();
            if !title.is_empty() && seen.insert(url.clone()) {
                let number = title.strip_prefix("Bölüm ").and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.trim_end_matches([':', '.', ',']).replace(',', ".").parse::<f32>().ok())
                    .filter(|n| n.is_finite());
                chapters.push(ChapterItem { key: url, title: title.into(), number, date_upload: None });
            }
            Ok(())
        };
        let has_next_page = false;
        for row in utilities::html_rows(
            &response.body, ".chapter-list a.chapter-item[href]:not(.locked)",
            &[("", "href"), (".chapter-title", "")], 10_000,
        )? {
            if let [Some(link), Some(title)] = row.as_slice() { add(link, title)?; }
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let root = Node::parse(&response.body)?.select_first("article#chapterContent")?.ok_or(INVALID)?;
        if root.select_first(".locked, .paywall")?.is_some() { return Err("source.subscription".into()); }
        if root.select_first("p, img")?.is_none() { return Err(INVALID.into()); }
        article(&root, key, ".ads, nav, footer", &[BASE])
    }
}

export_extended_source!(Factory<NovelOkur>);

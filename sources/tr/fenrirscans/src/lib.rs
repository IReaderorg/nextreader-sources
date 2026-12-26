// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/tu/fenrirscans (FenrirScans.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, UTILITIES, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
};
use nextreader_template_serial_fiction::{Grid, article, document, texts, archive};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;
use serde_json::Value;

const BASE: &str = "https://fenrirscans.com";
const INVALID: &str = "source.invalid_response";
const FORM: &str = r#"\bstarlab_ajax\s*=\s*\{[^}]*?"nonce"\s*:\s*"([a-zA-Z0-9]+)""#;
const GRID: Grid = Grid {
    row: ".novel-card-dark", anchor: ".novel-card-title-dark a[href]", title: "",
    use_title_attr: false, cover: ".novel-card-cover-dark img",
};

#[derive(Default)]
pub struct FenrirScans;

impl Site for FenrirScans {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.tr.fenrirscans".into(), name: "Fenrir Scans".into(),
            lang: "tr".into(), version: 1, nsfw: true,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Fenrir Scans".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required(), UTILITIES.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest()] }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, []) if (1..=100).contains(&page) => match browse {
                Browse::Listing("latest") => if page == 1 { format!("{BASE}/novel/") }
                    else { format!("{BASE}/novel/page/{page}/") },
                Browse::Search(s) if !s.trim().is_empty() && s.len() <= 1024 =>
                    format!("{BASE}/novel/"),
                _ => return Err(INVALID.into()),
            },
            Operation::Details(key) | Operation::Chapters(key, None | Some(1..=100))
                if document(BASE, key) && key.starts_with("https://fenrirscans.com/novel/") => key.to_owned(),
            Operation::Content(key) if document(BASE, key) && key.starts_with("https://fenrirscans.com/chapter/") =>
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
        let (doc, more) = if matches!(browse, Browse::Search(_)) {
            let term = match browse { Browse::Search(s) => s.trim(), _ => "" };
            let data: Value = archive::query(
                self, Operation::Catalog(browse, page, filters), def, BASE, &response.body, FORM,
                &[("action", "filter_novels_archive"), ("nonce", ""), ("search", term),
                  ("genre", ""), ("type", ""), ("status", ""), ("sort", "alphabetical"),
                  ("order", "asc"), ("page", &page.to_string())],
            )?;
            let html = data["html"].as_str().ok_or(INVALID)?;
            (Node::parse(html)?, archive::more(&data, page, "max_pages")?)
        } else {
            let doc = Node::parse(&response.body)?;
            let more = doc.select_first("a.next-page")?.is_some();
            (doc, more)
        };
        let mut books = GRID.books(def, &doc, &response.final_url)?;
        books.retain(|b| b.key.starts_with("https://fenrirscans.com/novel/") && document(BASE, &b.key));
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
            key: key.into(), title: text("h1.novel-title-main")?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, ".novel-cover-large img")?,
            author: text(".novel-author .author-link")?,
            description: text(".description-full")?.or(text(".description-short")?),
            genres: texts(&doc, ".novel-genres-main .genre-tag-main")?, status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut add = |href: &str, name: &str| -> Result<(), String> {
            let url = def.link(key, href.trim(), Use::Page)?;
            if !url.starts_with("https://fenrirscans.com/chapter/") || !document(BASE, &url) {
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
        let doc = Node::parse(&response.body)?;
        let page = page.unwrap_or(1);
        let has_next_page = if let Some(pager) = doc.select_first(".chapters-pagination-nav[data-novel-id]")? {
            let id = pager.attr("data-novel-id").filter(|s| !s.is_empty() && s.len() <= 20
                && s.bytes().all(|c| c.is_ascii_digit())).ok_or(INVALID)?;
            let data = archive::query(
                self, Operation::Chapters(key, Some(page)), def, BASE, &response.body, FORM,
                &[("action", "get_all_novel_chapters"), ("nonce", ""), ("novel_id", &id), ("page", &page.to_string())],
            )?;
            for entry in data["chapters"].as_array().ok_or(INVALID)? {
                add(entry["value"].as_str().ok_or(INVALID)?, entry["text"].as_str().ok_or(INVALID)?)?;
            }
            archive::more(&data, page, "total_pages")?
        } else {
            if page != 1 { return Err(INVALID.into()); }
            for row in utilities::html_rows(
                &response.body, ".chapters-list a.chapter-title-link[href]:not(.locked)",
                &[("", "href"), ("", "")], 10_000,
            )? {
                if let [Some(link), Some(title)] = row.as_slice() { add(link, title)?; }
            }
            false
        };
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let root = Node::parse(&response.body)?.select_first("#htmlContent")?.ok_or(INVALID)?;
        if root.select_first(".locked, .paywall")?.is_some() { return Err("source.subscription".into()); }
        if root.select_first("p, img")?.is_none() { return Err(INVALID.into()); }
        article(&root, key, ".ads, nav, footer", &[BASE])
    }
}

export_extended_source!(Factory<FenrirScans>);

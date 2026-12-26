// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/jp/syosetu (Syosetu.kt).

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
use nextreader_template_serial_fiction::{texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://ncode.syosetu.com";
const INVALID: &str = "source.invalid_response";
const CATALOG: &str = "https://yomou.syosetu.com";
const PERIOD: &[(&str, &str)] = &[
    ("日間", "daily"),
    ("週間", "weekly"),
    ("月間", "monthly"),
    ("四半期", "quarter"),
    ("年間", "yearly"),
    ("累計", "total"),
];
const TYPE: &[(&str, &str)] = &[
    ("すべて", "total"),
    ("連載中", "r"),
    ("完結済", "er"),
    ("短編", "t"),
];

#[derive(Default)]
pub struct Syosetu;

impl Site for Syosetu {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.ja.syosetu".into(), name: "Syosetu".into(),
            lang: "ja".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into(), "https://yomou.syosetu.com".into()], supports_latest: false,
            description: "Syosetu".into(),
        });
        def.cover_origins = &["https://sbo.syosetu.com"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular()] }

    fn filters(&self) -> Vec<FilterDef> {
        [("period", "集計期間", PERIOD), ("type", "作品種別", TYPE)]
            .into_iter().map(|(id, label, rows)| FilterDef::Select {
                id: id.into(), label: label.into(),
                options: rows.iter().map(|(s, _)| (*s).into()).collect(),
            }).collect()
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), page @ 1..=100, _)
                if !s.trim().is_empty() && s.len() <= 1024 =>
                format!("{CATALOG}/search.php?order=hyoka&p={page}&word={}", encode_query_component(s.trim())),
            Operation::Catalog(Browse::Listing("popular"), page @ 1..=100, filters) => {
                let period = selected(filters, "period", PERIOD, "total")?;
                let kind = selected(filters, "type", TYPE, "total")?;
                format!("{CATALOG}/rank/list/type/{period}_{kind}/?p={page}")
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if work(key) =>
                key.to_owned(),
            Operation::Chapters(key, Some(page @ 2..=100)) if work(key) => format!("{key}?p={page}"),
            Operation::Content(key) if work(key) || episode(key).is_some() => key.to_owned(),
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
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in doc.select(".p-ranklist-item__detail, .searchkekka_box, .smpnovel_list")? {
            let Some(link) = row.select_first(".p-ranklist-item__title a, .novel_h a, a.read_button")?
                else { continue };
            let Some(href) = link.attr("href") else { continue };
            let Some(key) = canonical(def, &href) else { continue };
            let title = novel::text(&row, ".novel_h")?.unwrap_or_else(|| link.text().trim().to_owned());
            if !work(&key) || title.is_empty() || !seen.insert(key.clone()) { continue; }
            let author = novel::text(&row, ".p-ranklist-item__author, a[href*='mypage.syosetu.com']")?;
            let cover_url = cover(def, &key);
            books.push(BookItem { key, title, author, cover_url });
        }
        let has_next_page = !books.is_empty() && page < 100
            && novel::has_next(def, &doc, &response.final_url, ".c-pager a, .pager a, .page_bar a", "p", page)?;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        if !work(key) { return Err(INVALID.into()); }
        let doc = Node::parse(&response.body)?;
        let date = novel::text(&doc, ".p-novel__date-published")?.unwrap_or_default();
        let notes = texts(&doc, ".c-announce")?.join(" ");
        let status = if date.starts_with("最終エピソード掲載日") || date.starts_with("掲載日") {
            Some("Completed".into())
        } else if notes.contains("更新されていません") {
            Some("Hiatus".into())
        } else if date.starts_with("最新エピソード掲載日") || notes.contains("連載中") || notes.contains("未完結") {
            Some("Ongoing".into())
        } else if notes.contains("完結") { Some("Completed".into()) } else { None };
        let meta = |css: &str| -> Result<Option<String>, String> {
            Ok(doc.select_first(css)?.and_then(|n| n.attr("content")))
        };
        let author = novel::text(&doc, ".p-novel__author")?
            .map(|s| s.trim_start_matches("作者：").trim().to_owned()).filter(|s| !s.is_empty());
        let genres = meta("meta[property='og:description']")?.unwrap_or_default()
            .split_whitespace().map(str::to_owned).collect();
        let cover_url = meta("meta[property='og:image']")?
            .and_then(|v| def.link(key, &v, Use::Cover).ok()).or_else(|| cover(def, key));
        Ok(BookDetails {
            key: key.into(), title: novel::text(&doc, ".p-novel__title")?.ok_or(INVALID)?,
            author, genres, status, cover_url,
            description: novel::text(&doc, "#novel_ex, .p-novel__summary")?.or(meta("meta[name=description]")?),
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let doc = Node::parse(&response.body)?;
        let page = page.unwrap_or(1);
        if page == 1 && doc.select_first(".p-novel__body .p-novel__text")?.is_some()
            && doc.select_first(".p-eplist__sublist, .p-novel__title--rensai")?.is_none()
        {
            let title = novel::text(&doc, ".p-novel__title")?.ok_or(INVALID)?;
            return Ok(ChapterPage {
                chapters: vec![ChapterItem { key: key.into(), title, number: Some(1.0), date_upload: None }],
                has_next_page: false,
            });
        }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in utilities::html_rows(
            &response.body, ".p-eplist__sublist a[href]", &[("", "href"), ("", "")], 10_000,
        )? {
            let [Some(href), Some(name)] = row.as_slice() else { continue };
            let Some(url) = canonical(def, href) else { continue };
            let Some(number) = episode(&url) else { continue };
            let title = name.trim().to_owned();
            if !url.starts_with(key) || title.is_empty() || !seen.insert(url.clone()) { continue; }
            chapters.push(ChapterItem { key: url, title, number: Some(number as f32), date_upload: None });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        let mut has_next_page = novel::has_next(def, &doc, key, "a.c-pager__item--next", "p", page)?;
        if let Some(href) = doc.select_first("a.c-pager__item--last")?.and_then(|n| n.attr("href"))
            && let Ok(url) = def.link(key, &href, Use::Page)
            && let Some(n) = url.strip_prefix(&format!("{key}?p="))
        {
            has_next_page |= n.parse::<u32>().is_ok_and(|v| v > page);
        }
        if has_next_page && page >= 100 { return Err("source.limit".into()); }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let mut pages = Vec::new();
        for (index, section) in doc.select(".p-novel__body .p-novel__text")?.into_iter().enumerate() {
            if index >= 12 { return Err("source.limit".into()); }
            pages.extend(utilities::chapter(&section.outer_html(), key, "rt, rp, nav, .ads", &[BASE])?);
        }
        if pages.is_empty() { return Err("source.unavailable".into()); }
        if let Some(text) = novel::text(&doc, ".p-novel__title")? {
            pages.insert(0, ChapterPageContent::Text { text });
        }
        Ok(pages)
    }
}

fn selected(
    filters: &[FilterValue], key: &str, values: &[(&str, &'static str)], default: &'static str,
) -> Result<&'static str, String> {
    let Some(field) = filters.iter().find(|f| f.id == key) else { return Ok(default) };
    values.iter().find(|(name, _)| *name == field.value.as_str())
        .map(|(_, code)| *code).ok_or_else(|| INVALID.into())
}

fn canonical(def: &Definition<'_>, href: &str) -> Option<String> {
    let href = href.trim().split(['?', '#']).next()?;
    let url = def.link(BASE, href, Use::Page).ok()?;
    let path = url.strip_prefix(BASE).or_else(|| url.strip_prefix(CATALOG))?;
    Some(format!("{BASE}{}/", path.trim_end_matches('/')))
}

fn work(key: &str) -> bool {
    key.strip_prefix("https://ncode.syosetu.com/").and_then(|p| p.strip_suffix('/'))
        .is_some_and(|id| id.len() > 1 && id.starts_with(['n', 'N'])
            && id.bytes().all(|c| c.is_ascii_alphanumeric()))
}

fn episode(key: &str) -> Option<u32> {
    let (parent, n) = key.strip_suffix('/')?.rsplit_once('/')?;
    work(&format!("{parent}/")).then_some(())?;
    n.parse::<u32>().ok().filter(|v| *v > 0)
}

fn cover(def: &Definition<'_>, key: &str) -> Option<String> {
    let path = key.strip_prefix(BASE)?;
    def.link(key, &format!("https://sbo.syosetu.com{path}twitter.png"), Use::Cover).ok()
}

export_extended_source!(Factory<Syosetu>);

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/webnovel (Webnovel.kt).

// Also adapted from sources/en/webnovelcom/Webnovel.kt (legacy ID 16).
use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, Capability, DATES},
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

const BASE: &str = "https://www.webnovel.com";
const INVALID: &str = "source.invalid_response";
const KIND: &[(&str, &str)] = &[
    ("Novel", "novel"),
    ("Fanfic", "fanfic"),
];
const SORT: &[(&str, &str)] = &[
    ("Popular", "1"),
    ("Recommended", "2"),
    ("Most Collections", "3"),
    ("Rating", "4"),
    ("Time Updated", "5"),
];
const STATUS: &[(&str, &str)] = &[
    ("All", "0"),
    ("Ongoing", "1"),
    ("Completed", "2"),
];
const GENDER: &[(&str, &str)] = &[
    ("All", ""),
    ("Male", "1"),
    ("Female", "2"),
];

#[derive(Default)]
pub struct Webnovel;

impl Site for Webnovel {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.webnovel".into(), name: "Webnovel".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Webnovel".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required(), DATES.optional()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular(), Listing::latest()] }

    fn filters(&self) -> Vec<FilterDef> {
        [("kind", "Type", KIND), ("sort", "Sort by", SORT), ("status", "Status", STATUS), ("gender", "Gender", GENDER)]
            .into_iter().map(|(id, label, rows)| FilterDef::Select {
                id: id.into(), label: label.into(),
                options: rows.iter().map(|(s, _)| (*s).into()).collect(),
            }).collect()
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(q), page @ 1..=200, filters) if q.len() <= 512 => {
                let (kind, query) = if let Some(term) = q.trim().strip_prefix("fanfic ") {
                    ("fanfic", term.trim())
                } else {
                    (selected(filters, "kind", KIND, "novel")?, q.trim())
                };
                if query.is_empty() { return Err(INVALID.into()); }
                let term = encode_query_component(query).replace("%20", "+");
                format!("{BASE}/search?keywords={term}&type={kind}&pageIndex={page}")
            }
            Operation::Catalog(Browse::Listing(id @ ("popular" | "latest")), page @ 1..=200, filters) => {
                let kind = selected(filters, "kind", KIND, "novel")?;
                let sort = selected(filters, "sort", SORT, if id == "popular" { "1" } else { "5" })?;
                let status = selected(filters, "status", STATUS, "0")?;
                let gender = selected(filters, "gender", GENDER, "")?;
                if kind == "fanfic" && (!matches!(sort, "1" | "5") || status != "0" || !gender.is_empty()) {
                    return Err("source.unsupported".into());
                }
                if gender.is_empty() && status == "0" {
                    format!("{BASE}/stories/{kind}?pageIndex={page}&orderBy={sort}")
                } else {
                    let group = if gender.is_empty() { String::new() } else { format!("gender={gender}&") };
                    format!("{BASE}/stories/novel?{group}bookStatus={status}&orderBy={sort}&pageIndex={page}")
                }
            }
            Operation::Details(key) if book_link(key, false) => key.to_owned(),
            Operation::Chapters(key, None | Some(1)) if book_link(key, false) =>
                format!("{}/catalog", key.trim_end_matches('/')),
            Operation::Content(key) if book_link(key, true) => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut req = HostHttpRequest::get(url);
        req.use_cookies = false;
        req.allow_redirects = false;
        Ok(req)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let row = match browse {
            Browse::Listing(_) => ".j_category_wrapper li a.g_thumb",
            Browse::Search(_) => "li a.g_thumb",
        };
        let mut books = Grid { row, anchor: "", title: "", use_title_attr: true, cover: "img" }
            .books(def, &doc, &response.final_url)?;
        books.retain(|book| book_link(&book.key, false));
        let next = doc.select_first(".j_page_next:not(.disabled):not([aria-disabled=true])")?;
        let has_next_page = page < 200 && !books.is_empty() && (next.is_some() || books.len() >= 20);
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        if !book_link(key, false) { return Err(INVALID.into()); }
        let doc = Node::parse(&response.body)?;
        let title = doc.select_first(".g_thumb > img[alt]")?.and_then(|n| n.attr("alt"))
            .filter(|s| !s.trim().is_empty()).or(novel::text(&doc, "div.g_col h2")?).ok_or(INVALID)?;
        let description = texts(&doc, ".j_synopsis > p, div.g_txt_over p.c_000")?.join("\n");
        let genres = doc.select_first(".det-hd-detail > .det-hd-tag[title]")?
            .and_then(|n| n.attr("title")).unwrap_or_default().split(',')
            .map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
        let author = novel::text(&doc, "p.ell a.c_primary")?
            .or(novel::text(&doc, ".det-info .c_s + *")?);
        Ok(BookDetails {
            key: key.into(), title, author, genres,
            cover_url: novel::cover(def, &doc, key, ".g_thumb > img")?,
            description: (!description.is_empty()).then_some(description),
            status: novel::text(&doc, ".det-hd-detail svg[title=Status] + *")?,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let doc = Node::parse(&response.body)?;
        let volumes = doc.select(".volume-item")?;
        if volumes.len() > 200 { return Err("source.limit".into()); }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut dates = Vec::new();
        let mut locked = false;
        let mut budget = 10_000_u32;
        let prefix = format!("{}/", key.trim_end_matches('/'));
        for volume in volumes {
            let name = volume.text();
            let number = name.split_once("Volume ").and_then(|(_, s)| s.split_whitespace().next())
                .and_then(|s| s.trim_end_matches(':').parse::<u32>().ok());
            if budget == 0 { return Err("source.limit".into()); }
            let rows = utilities::html_rows(
                &volume.outer_html(), "li", &[("a", "href"), ("a", "title"), ("a", ""),
                    ("svg, .locked, .vip, .paid, [data-locked=true]", ""), (".oh small", ""), ("", "class")], budget,
            )?;
            budget -= rows.len() as u32;
            for row in rows {
                let [link, attr, label, lock, date, class] = row.as_slice() else { return Err(INVALID.into()) };
                if lock.is_some() || class.as_deref().is_some_and(|s| s.split_whitespace()
                    .any(|c| matches!(c, "locked" | "vip" | "paid"))) {
                    locked = true;
                    continue;
                }
                let Some(href) = link.as_deref().filter(|s| !s.trim().is_empty()) else { continue };
                let url = def.link(&response.final_url, href.trim(), Use::Page)?;
                if !url.starts_with(&prefix) || !book_link(&url, true) || !seen.insert(url.clone()) { continue; }
                let title = attr.as_deref().filter(|s| !s.trim().is_empty()).or(label.as_deref())
                    .map(str::trim).filter(|s| !s.is_empty()).ok_or(INVALID)?;
                let title = number.map_or_else(|| title.to_owned(), |id| format!("Volume {id}: {title}"));
                chapters.push(ChapterItem { key: url, title, number: None, date_upload: None });
                dates.push(date.clone().unwrap_or_default());
            }
        }
        if chapters.is_empty() {
            return Err(if locked { "source.subscription" } else { "source.unavailable" }.into());
        }
        apply_dates(&mut chapters, &dates, response);
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first(".cha-lock, .cha-unlock, .cha-preview, .j_unlock, .j_chapter_lock, .paywall, [data-locked=true]")?.is_some() {
            return Err("source.subscription".into());
        }
        let root = doc.select_first(".cha-content, .cha-words")?.ok_or("source.unavailable")?;
        let mut body = article(&root, key, ".para-comment, .cha-tit, .cha-comment, .ads, nav", &[])?;
        if let Some(text) = novel::text(&doc, ".cha-tit")? {
            body.insert(0, ChapterPageContent::Text { text });
        }
        Ok(body)
    }
}

fn selected(
    filters: &[FilterValue], key: &str, values: &[(&str, &'static str)], default: &'static str,
) -> Result<&'static str, String> {
    let Some(field) = filters.iter().find(|f| f.id == key) else { return Ok(default) };
    values.iter().find(|(name, _)| *name == field.value.as_str())
        .map(|(_, code)| *code).ok_or_else(|| INVALID.into())
}

fn book_link(url: &str, chapter: bool) -> bool {
    if !document(BASE, url) { return false; }
    let Some(rest) = url[BASE.len()..].strip_prefix("/book/") else { return false };
    let mut parts = rest.trim_end_matches('/').split('/');
    if !parts.next().is_some_and(|s| !s.is_empty()) { return false; }
    if chapter && !parts.next().is_some_and(|s| !s.is_empty() && s != "catalog") { return false; }
    parts.next().is_none()
}

fn apply_dates(chapters: &mut [ChapterItem], dates: &[String], response: &HostHttpResponse) {
    if !DATES.supported() || dates.is_empty() { return; }
    let reference = response.headers.iter()
        .find_map(|(k, v)| k.eq_ignore_ascii_case("date").then_some(v.as_str()));
    for (group, stamps) in chapters.chunks_mut(256).zip(dates.chunks(256)) {
        let dates = stamps.iter().map(String::as_str).collect::<Vec<_>>();
        let Ok(parsed) = utilities::dates(&dates, reference) else { continue };
        for (c, when) in group.iter_mut().zip(parsed) { c.date_upload = when; }
    }
}

export_extended_source!(Factory<Webnovel>);

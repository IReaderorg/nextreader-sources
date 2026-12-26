// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/readnovelfull (ReadNovelFull.kt).

use nextreader_source_sdk::{
    capabilities::{HTML_ROWS, Capability, CHAPTER_HTML},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{Grid};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;
use nextreader_template_readnovelfull as family;

const BASE: &str = "https://readnovelfull.com";
const INVALID: &str = "source.invalid_response";
const SORT: &[(&str, &str)] = &[
    ("Latest", "latest-release-novel"),
    ("Popular", "hot-novel"),
    ("Completed", "completed-novel"),
    ("Most popular", "most-popular-novel"),
];
const GENRE: &[(&str, &str)] = &[
    ("All", ""),
    ("Action", "action"),
    ("Adult", "adult"),
    ("Adventure", "adventure"),
    ("Comedy", "comedy"),
    ("Drama", "drama"),
    ("Eastern", "eastern"),
    ("Ecchi", "ecchi"),
    ("Fanfiction", "fanfiction"),
    ("Fantasy", "fantasy"),
    ("Game", "game"),
    ("Harem", "harem"),
    ("Historical", "historical"),
    ("Horror", "horror"),
    ("Isekai", "isekai"),
    ("Martial arts", "martial-arts"),
    ("Mature", "mature"),
    ("Mystery", "mystery"),
    ("Psychological", "psychological"),
    ("Romance", "romance"),
    ("School life", "school-life"),
    ("Sci-fi", "sci-fi"),
    ("Seinen", "seinen"),
    ("Slice of life", "slice-of-life"),
    ("Supernatural", "supernatural"),
    ("Tragedy", "tragedy"),
    ("Wuxia", "wuxia"),
    ("Xianxia", "xianxia"),
    ("Xuanhuan", "xuanhuan"),
];

#[derive(Default)]
pub struct ReadNovelFull;

impl Site for ReadNovelFull {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.readnovelfull".into(), name: "ReadNovelFull".into(),
            lang: "en".into(), version: 1, nsfw: true,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "ReadNovelFull".into(),
        });
        def.cover_origins = &["https://img.readnovelfull.com"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![HTML_ROWS.required(), CHAPTER_HTML.optional()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest()] }

    fn filters(&self) -> Vec<FilterDef> {
        [("sort", "Sort by", SORT), ("genre", "Genre", GENRE)]
            .into_iter().map(|(id, label, rows)| FilterDef::Select {
                id: id.into(), label: label.into(),
                options: rows.iter().map(|(s, _)| (*s).into()).collect(),
            }).collect()
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn send(&self, request: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        family::send(request)
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let def = self.definition();
        let response = def.response(self, Operation::Chapters(key, page))?;
        let doc = Node::parse(&response.body)?;
        let Some(id) = doc.select_first("[data-novel-id]")?.and_then(|n| n.attr("data-novel-id"))
            else { return self.parse_chapters(&def, key, page, &response) };
        if id.is_empty() || id.len() > 20 || !id.bytes().all(|c| c.is_ascii_digit()) { return Err(INVALID.into()); }
        let url = format!("{BASE}/ajax/chapter-archive?novelId={id}");
        let mut req = HostHttpRequest::get(url.clone());
        req.allow_redirects = false;
        req.use_cookies = false;
        let archive = self.send(&req)?;
        def.check_response(&url, &archive)?;
        self.parse_chapters(&def, key, page, &archive)
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), page @ 1..=100, _) if !s.trim().is_empty() && s.len() <= 512 =>
                format!("{BASE}/novel-list/search?keyword={}&page={page}", encode_query_component(s.trim())),
            Operation::Catalog(Browse::Listing("latest"), page @ 1..=100, filters) => {
                let mode = selected(filters, "sort", SORT, "latest-release-novel")?;
                let genre = selected(filters, "genre", GENRE, "")?;
                let mut url = format!("{BASE}/novel-list/{mode}?page={page}");
                if !genre.is_empty() { url.push_str(&format!("&genre={genre}")); }
                url
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if slug(key).is_some() =>
                key.to_owned(),
            Operation::Content(key) if chapter(key).is_some() => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut req = HostHttpRequest::get(url);
        req.use_cookies = false;
        req.allow_redirects = false;
        Ok(req)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, _: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let grid = Grid {
            row: ".row", anchor: ".novel-title a", title: "", use_title_attr: false, cover: "img.cover, img",
        };
        let mut books = grid.books(def, &Node::parse(&response.body)?, &response.final_url)?;
        let mut seen = BTreeSet::new();
        books.retain_mut(|book| {
            let Some(name) = book.key.rsplit('/').next().filter(|s| !s.is_empty()) else { return false };
            let name = name.strip_suffix(".html").unwrap_or(name);
            let key = format!("{BASE}/{name}.html");
            if slug(&key).is_none() || !seen.insert(key.clone()) { return false; }
            book.key = key;
            true
        });
        let has_next_page = !books.is_empty() && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        if slug(key).is_none() { return Err(INVALID.into()); }
        let doc = Node::parse(&response.body)?;
        let title = novel::text(&doc, "h3.title")?.filter(|s| !s.to_ascii_lowercase().contains("loading"))
            .ok_or("page.incomplete")?;
        let author = doc.select_first("[itemprop=author] meta[itemprop=name]")?
            .and_then(|n| n.attr("content")).filter(|v| !v.trim().is_empty());
        Ok(BookDetails {
            key: key.into(), title, author, cover_url: novel::cover(def, &doc, key, ".book img")?,
            description: novel::text(&doc, ".desc-text")?, genres: Vec::new(), status: None,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let parent = slug(key).ok_or(INVALID)?;
        let doc = Node::parse(&response.body)?;
        if doc.select_first("#list-chapter .pagination a, #list-chapter .load-more")?.is_some() {
            return Err("page.incomplete".into());
        }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in utilities::html_rows(
            &response.body, "ul.list-chapter li a[href*='/chapter-']",
            &[("", "href"), (".nchr-text", ""), ("", "")], 10_000,
        )? {
            let [Some(href), nested, fallback] = row.as_slice() else { continue };
            let Ok(url) = def.link(key, href.trim(), Use::Page) else { continue };
            let Some((slug, n)) = chapter(&url) else { continue };
            let title = nested.as_ref().or(fallback.as_ref()).map(|s| s.trim()).unwrap_or_default();
            if slug != parent || title.is_empty() || title.to_ascii_lowercase().contains("start reading")
                || !seen.insert(url.clone()) { continue; }
            chapters.push((n, ChapterItem {
                key: url, title: title.into(), number: Some(n as f32), date_upload: None,
            }));
        }
        if chapters.is_empty() { return Err("page.incomplete".into()); }
        chapters.sort_by_key(|(n, _)| *n);
        Ok(ChapterPage {
            chapters: chapters.into_iter().map(|(_, c)| c).collect(),
            has_next_page: false,
        })
    }

    fn parse_content(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let mut rules = family::definition(def.manifest.clone(), &[]);
        if let Some(content) = &mut rules.content {
            content.selector = "#chr-content, .chr-c, .chapter-content";
        }
        family::prose(&rules, key, response)
    }
}

fn selected(
    filters: &[FilterValue], key: &str, values: &[(&str, &'static str)], default: &'static str,
) -> Result<&'static str, String> {
    let Some(field) = filters.iter().find(|f| f.id == key) else { return Ok(default) };
    values.iter().find(|(name, _)| *name == field.value.as_str())
        .map(|(_, code)| *code).ok_or_else(|| INVALID.into())
}

fn slug(key: &str) -> Option<&str> {
    let path = key.strip_prefix("https://readnovelfull.com/")?.strip_suffix(".html")?;
    (!path.is_empty() && !path.contains(['/', '#', '?', '.'])).then_some(path)
}

fn chapter(key: &str) -> Option<(&str, u32)> {
    let (parent, tail) = key.strip_prefix("https://readnovelfull.com/")?.rsplit_once("/chapter-")?;
    if parent.is_empty() || parent.contains(['/', '#', '?']) || tail.contains(['/', '#', '?']) { return None; }
    let number = tail.strip_suffix(".html")?.split('-').next()?.parse().ok()?;
    Some((parent, number))
}

export_extended_source!(Factory<ReadNovelFull>);

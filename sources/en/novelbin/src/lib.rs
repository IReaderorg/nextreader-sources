// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/novelbin (NovelBin.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterDef,
        FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const GENRES: &[&str] = &[
    "All", "Action", "Adult", "Adventure", "Anime & comics", "Comedy", "Drama",
    "Eastern", "Ecchi", "Fantasy", "Game", "Harem", "Historical", "Horror", "Isekai",
    "Martial arts", "Mature", "Mystery", "Psychological", "Romance", "School life",
    "Sci-fi", "Seinen", "Slice of life", "Supernatural", "Tragedy", "Wuxia", "Xianxia",
    "Xuanhuan",
];

const BASE: &str = "https://novelbin.com";
const INVALID: &str = "source.invalid_response";

#[derive(Default)]
pub struct NovelBin;

impl Site for NovelBin {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelbin".into(),
            name: "NovelBin".into(),
            version: 1,
            lang: "en".into(),
            base_urls: vec![BASE.into()],
            nsfw: true,
            supports_latest: true,
            description: "English web novels from NovelBin. The source includes adult titles.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![Listing::latest(), Listing::popular()]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![
            FilterDef::Select {
                id: "sort".into(),
                label: "Browse order".into(),
                options: ["Listing order", "Rating", "Name"].map(String::from).into(),
            },
            FilterDef::Select {
                id: "genre".into(),
                label: "Browse genre".into(),
                options: GENRES.iter().copied().map(String::from).collect(),
            },
        ]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, filters) if (1..=100).contains(&page) => {
                match browse {
                    Browse::Search(query) => {
                        let query = query.trim();
                        if query.is_empty() || query.len() > 1024 {
                            return Err(INVALID.into());
                        }
                        let query = encode_query_component(query);
                        format!("{BASE}/search?keyword={query}&page={page}")
                    }
                    Browse::Listing(listing) => browse_url(listing, page, filters)?,
                }
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1))
                if book(key) => key.to_owned(),
            Operation::Content(key) if chapter(key).is_some() => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_catalog(
        &self,
        def: &Definition<'_>,
        _: Browse<'_>,
        page: u32,
        _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in doc.select(".row")? {
            let Some(link) = row.select_first("h3.novel-title a[href]")? else { continue };
            let href = link.attr("href").ok_or(INVALID)?;
            let Ok(key) = def.link(&response.final_url, href.trim(), Use::Page) else { continue };
            let title = link.text().trim().to_owned();
            if !book(&key) || title.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            let cover_url = novel::cover(def, &row, BASE, "img.cover")?;
            books.push(BookItem { key, title, author: None, cover_url });
        }
        // Some lists have no navigation widget. IReader requests one more
        // page in that case, stopping on an empty response.
        let has_next_page = !books.is_empty() && page < 100
            && (doc.select_first(".pagination")?.is_none()
                || novel::has_next(def, &doc, &response.final_url, ".pagination a[href]", "page", page)?);
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = document(def, key, response)?;
        let title = field(&doc, "h3.title", "og:title")?.ok_or(INVALID)?;
        let author = field(&doc, ".novel-info .author a", "og:novel:author")?;
        let description = field(
            &doc, ".novel-description-block, #novel-description-content", "og:description",
        )?;
        let cover_url = doc.select_first("meta[property='og:image']")?
            .and_then(|v| v.attr("content"))
            .and_then(|v| def.link(key, v.trim(), Use::Cover).ok());
        Ok(BookDetails {
            key: key.into(), title, author, cover_url, description,
            genres: vec![], status: None,
        })
    }

    fn parse_chapters(
        &self,
        def: &Definition<'_>,
        key: &str,
        _: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let doc = document(def, key, response)?;
        if doc.select_first(
            "#list-chapter [aria-busy=true], #list-chapter.loading, #list-chapter .load-more, #list-chapter a[rel=next]",
        )?.is_some() {
            return Err(INVALID.into());
        }
        let mut rows = Vec::new();
        let mut seen = BTreeSet::new();
        for link in doc.select("#list-chapter a[href], .chapter-item a[href]")? {
            let Some(href) = link.attr("href") else { continue };
            let Ok(url) = def.link(key, href.trim(), Use::Page) else { continue };
            let Some((parent, number)) = chapter(&url) else { continue };
            if parent != key || !seen.insert(url.clone()) {
                continue;
            }
            let text = link.select_first(".nchr-text")?.map_or_else(|| link.text(), |n| n.text());
            let title = text.trim();
            if title.is_empty() || title.to_ascii_lowercase().contains("start reading") {
                seen.remove(&url);
                continue;
            }
            rows.push((number, ChapterItem {
                key: url, title: title.into(), number: Some(number as f32), date_upload: None,
            }));
        }
        if rows.is_empty() {
            return Err(INVALID.into());
        }
        rows.sort_by_key(|(number, _)| *number);
        Ok(ChapterPage {
            chapters: rows.into_iter().map(|(_, row)| row).collect(),
            has_next_page: false,
        })
    }

    fn parse_content(
        &self,
        _: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first("#chr-content, .chr-c, .chapter-content")?.ok_or(INVALID)?;
        if root.select_first("p, img")?.is_none() {
            return Err(INVALID.into());
        }
        let pages = utilities::chapter(
            &root.outer_html(), key, ".ads, .adsbygoogle, .chr-nav, .chapter-nav", &[BASE],
        )?;
        if pages.is_empty() || matches!(pages.as_slice(), [ChapterPageContent::Text { text }]
            if text.trim().to_ascii_lowercase().starts_with("loading")) {
            return Err(INVALID.into());
        }
        Ok(pages)
    }
}

fn browse_url(listing: &str, page: u32, filters: &[FilterValue]) -> Result<String, String> {
    let mut order = match listing {
        "latest" => "",
        "popular" => "popular",
        _ => return Err(INVALID.into()),
    };
    let mut genre = String::new();
    for field in filters {
        match (field.id.as_str(), field.value.as_str()) {
            ("sort", "Listing order") | ("genre", "All") => {}
            ("sort", "Rating") => order = "rating",
            ("sort", "Name") => order = "name",
            ("genre", "Anime & comics") => genre = "anime-comics".into(),
            ("genre", name) if GENRES.contains(&name) => {
                genre = name.to_ascii_lowercase().replace(' ', "-");
            }
            _ => return Err(INVALID.into()),
        }
    }
    let mut url = format!("{BASE}/sort/latest?page={page}");
    if !order.is_empty() {
        url.push_str("&sort=");
        url.push_str(order);
    }
    if !genre.is_empty() {
        url.push_str("&genre=");
        url.push_str(&genre);
    }
    Ok(url)
}

fn book(key: &str) -> bool {
    key.strip_prefix("https://novelbin.com/b/").is_some_and(|slug| {
        !slug.is_empty() && !slug.contains(['/', '?', '#'])
    })
}

fn chapter(key: &str) -> Option<(&str, u32)> {
    let (parent, tail) = key.rsplit_once("/chapter-")?;
    if !book(parent) || tail.contains(['/', '?', '#']) {
        return None;
    }
    let id = tail.split('-').next()?.parse().ok()?;
    Some((parent, id))
}

fn document(def: &Definition<'_>, key: &str, response: &HostHttpResponse) -> Result<Node, String> {
    if !book(key) {
        return Err(INVALID.into());
    }
    let doc = Node::parse(&response.body)?;
    if let Some(canonical) = doc.select_first("link[rel=canonical]")?.and_then(|n| n.attr("href"))
        && def.link(key, canonical.trim(), Use::Page)? != key
    {
        return Err(INVALID.into());
    }
    Ok(doc)
}

fn field(doc: &Node, css: &str, property: &str) -> Result<Option<String>, String> {
    let visible = |text: &str| !text.trim().is_empty() && !text.to_ascii_lowercase().contains("loading");
    if let Some(value) = doc.select_first(css)?.map(|v| v.text()).filter(|v| visible(v)) {
        return Ok(Some(value.trim().into()));
    }
    let meta = doc.select_first(&format!("meta[property='{property}']"))?;
    Ok(meta.and_then(|m| m.attr("content"))
        .filter(|v| visible(v))
        .map(|v| v.trim().into()))
}

export_extended_source!(Factory<NovelBin>);

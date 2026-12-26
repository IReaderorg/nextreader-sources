// Adapted from IReader-extensions, sources/multisrc/mtlnovel.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Optional MTLNovel parsers and route defaults for the simple HTML factory.
use nextreader_source_sdk::{
    capabilities::CHAPTER_HTML,
    host::{html::Node, utilities},
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent as Part,
        HostHttpResponse, SourceManifest,
    },
};
use nextreader_template_simple_html::factory::{
    Browse, Cards, Chapters, Content, Definition, Details, ListingRoute, Media, Order, Route, Rows,
    Site, Use,
};
use serde::Deserialize;
use std::collections::BTreeSet;

const INVALID: &str = "source.invalid_response";
const LIMIT: &str = "source.limit";
const LISTINGS: &[ListingRoute<'static>] = &[
    ListingRoute {
        id: "latest",
        label: "Latest",
        route: Route {
            pattern: "/novel-list/?orderby=date&order=desc&status=all&pg={page}",
            next: Some("#pagination a"),
        },
    },
    ListingRoute {
        id: "popular",
        label: "Popular",
        route: Route { pattern: "/monthly-rank/page/{page}/", next: Some("#pagination a") },
    },
];

pub fn definition(manifest: SourceManifest) -> Definition<'static> {
    let mut def = Definition::custom(manifest);
    def.listings = LISTINGS;
    def.cover_origins = &["https://www.mtlnovels.com"];
    // The autosuggest endpoint takes the canonical AMP publication as a
    // literal query parameter. Requests stay on the selected language site.
    def.search = Some(Route {
        pattern: "/wp-admin/admin-ajax.php?action=autosuggest&q={query}&__amp_source_origin=https%3A%2F%2Fwww.mtlnovels.com",
        next: None,
    });
    def.cards = Some(Cards {
        rows: Rows { row: "div.box", title: None, link: Some("a.list-title") },
        author: None,
        cover: Some("amp-img.list-img"),
    });
    def.details = Some(Details {
        title: "h1.entry-title", author: Some("#author a"), summary: Some("div.desc p"),
        cover: Some("div.nov-head img"),
    });
    def.chapters = Some(Chapters {
        rows: Rows { row: "div.ch-list p a", link: None, title: None },
        paging: None,
        order: Order::ReverseWithinPage,
    });
    def.content = Some(Content {
        selector: "div.par p, div.par img", media: Media::Mixed,
    });
    def
}

fn text(raw: String) -> Option<String> {
    let s = raw.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

fn artwork(site: &impl Site, def: &Definition<'_>, url: &str, raw: &str) -> Option<String> {
    let value = raw.trim();
    let mapped = value.strip_prefix("https://www.mtlnovel.net/")
        .or_else(|| value.strip_prefix("http://www.mtlnovel.net/"))
        .or_else(|| value.strip_prefix("//www.mtlnovel.net/"))
        .map(|path| format!("https://www.mtlnovels.com/wp-content/uploads/{path}"));
    site.image(def, url, mapped.as_deref().unwrap_or(value), Use::Cover).ok()
}

fn cover(
    site: &impl Site, def: &Definition<'_>, url: &str, node: &Node, css: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(css) = css else { return Ok(None) };
    Ok(node.select_first(css)?.and_then(|image| {
        ["src", "data-src"].into_iter()
            .find_map(|attr| artwork(site, def, url, &image.attr(attr)?))
    }))
}

pub fn catalog(
    site: &impl Site, def: &Definition<'_>, browse: Browse<'_>, number: u32,
    response: &HostHttpResponse,
) -> Result<BookPage, String> {
    if matches!(browse, Browse::Search(_)) {
        return suggestions(site, def, response);
    }
    let rules = def.cards.as_ref().ok_or(INVALID)?;
    let url = &response.final_url;
    let doc = Node::parse(&response.body)?;
    let rows = doc.select(rules.rows.row)?;
    if rows.len() > 256 {
        return Err(LIMIT.into());
    }
    let mut books = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        let Some(link) = row.select_first(rules.rows.link.ok_or(INVALID)?)? else { continue };
        let key = def.link(url, &link.attr("href").ok_or(INVALID)?, Use::Page)?;
        if !seen.insert(key.clone()) {
            continue;
        }
        let title = link.attr("aria-label").and_then(text)
            .or_else(|| text(link.text())).ok_or(INVALID)?;
        if title.len() > 2048 {
            return Err(LIMIT.into());
        }
        books.push(BookItem {
            key, title, author: None, cover_url: cover(site, def, url, &row, rules.cover)?,
        });
    }
    if books.is_empty() && doc.select_first("#pagination")?.is_none() {
        return Err(INVALID.into());
    }
    let mut has_next_page = false;
    if number < 100 && !books.is_empty() {
        let next = def.catalog_page(browse, number + 1)?;
        has_next_page = doc.select(next.next_selector().ok_or(INVALID)?)?
            .into_iter().filter_map(|a| a.attr("href"))
            .any(|href| def.link(url, &href, Use::Page).is_ok_and(|link| link == next.url()));
    }
    Ok(BookPage { books, has_next_page })
}

#[derive(Deserialize)]
struct Suggestions {
    items: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    results: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    title: String,
    permalink: String,
    cn: Option<String>,
    thumbnail: Option<String>,
}

fn suggestions(
    site: &impl Site, def: &Definition<'_>, response: &HostHttpResponse,
) -> Result<BookPage, String> {
    if response.body.len() > 512 * 1024 {
        return Err(LIMIT.into());
    }
    let data: Suggestions = serde_json::from_str(&response.body).map_err(|_| INVALID)?;
    let mut books = Vec::new();
    let mut seen = BTreeSet::new();
    if let Some(group) = data.items.into_iter().next() {
        if group.results.len() > 256 {
            return Err(LIMIT.into());
        }
        for item in group.results {
            let key = def.link(&response.final_url, &item.permalink, Use::Page)?;
            if !seen.insert(key.clone()) {
                continue;
            }
            let title = text(Node::parse(&item.title)?.text()).ok_or(INVALID)?;
            let author = item.cn.and_then(text);
            let cover_url = item.thumbnail.and_then(|raw| artwork(site, def, &key, &raw));
            books.push(BookItem { key, title, author, cover_url });
        }
    }
    Ok(BookPage { books, has_next_page: false })
}

fn fields(doc: &Node, css: &str) -> Result<Vec<String>, String> {
    Ok(doc.select(css)?.into_iter().filter_map(|n| text(n.text())).collect())
}

pub fn details(
    site: &impl Site, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
) -> Result<BookDetails, String> {
    let rules = def.details.as_ref().ok_or(INVALID)?;
    let doc = Node::parse(&response.body)?;
    let title = text(doc.select_first(rules.title)?.ok_or(INVALID)?.text()).ok_or(INVALID)?;
    let author = text(fields(&doc, rules.author.ok_or(INVALID)?)?.join(", "));
    let description = text(fields(&doc, rules.summary.ok_or(INVALID)?)?.join("\n"));
    let genres = fields(&doc, "#currentgen a")?;
    if title.len() > 2048 || genres.len() > 128 || description.as_ref().is_some_and(|s| s.len() > 262144) {
        return Err(LIMIT.into());
    }
    Ok(BookDetails {
        key: key.to_owned(), title, author, description, genres, status: None,
        cover_url: cover(site, def, key, &doc, rules.cover)?,
    })
}

pub fn chapter_list(
    site: &impl Site, def: &Definition<'_>, key: &str, page: Option<u32>,
) -> Result<ChapterPage, String> {
    if key.contains(['?', '#']) {
        return Err(INVALID.into());
    }
    let path = format!("{}/chapter-list/", key.trim_end_matches('/'));
    def.fetch_chapters(site, &path, page)
}

pub fn chapters(
    site: &impl Site, def: &Definition<'_>, url: &str, response: &HostHttpResponse,
) -> Result<ChapterPage, String> {
    let config = def.chapters.as_ref().ok_or(INVALID)?;
    let doc = Node::parse(&response.body)?;
    let rows = doc.select(config.rows.row)?;
    if rows.len() > 4096 {
        return Err(LIMIT.into());
    }
    let mut seen = BTreeSet::new();
    let mut chapters = Vec::new();
    let mut bytes = 0;
    for anchor in rows {
        let key = def.link(url, &anchor.attr("href").ok_or(INVALID)?, Use::Page)?;
        if !seen.insert(key.clone()) {
            continue;
        }
        let title = text(anchor.text()).ok_or(INVALID)?;
        bytes += key.len() + title.len();
        if bytes > 1024 * 1024 || title.len() > 2048 {
            return Err(LIMIT.into());
        }
        chapters.push(ChapterItem { key, title, number: None, date_upload: None });
    }
    if chapters.is_empty() {
        return Err(INVALID.into());
    }
    site.order(config.order).apply(&mut chapters);
    Ok(ChapterPage { chapters, has_next_page: false })
}

pub fn content(
    site: &impl Site, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
) -> Result<Vec<Part>, String> {
    let doc = Node::parse(&response.body)?;
    let root = doc.select_first("div.par")?.ok_or(INVALID)?;
    let mut pages = if CHAPTER_HTML.supported() {
        let origin = def.manifest.base_urls.first().ok_or(INVALID)?;
        utilities::chapter(&root.outer_html(), key, "", &[origin.as_str()])?
    } else {
        def.parse_content(site, key, response)?
    };
    if let Some(title) = doc.select_first("h1.main-title")?.and_then(|n| text(n.text())) {
        pages.insert(0, Part::Text { text: title });
    }
    Ok(pages)
}

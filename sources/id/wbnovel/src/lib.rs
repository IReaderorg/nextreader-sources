// Adapted from IReader-extensions, sources/multisrc/skynovel.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterPageContent as Part, FilterValue, HostHttpRequest,
        HostHttpResponse, SourceManifest,
    },
};
use nextreader_template_simple_html::factory::{
    Browse, Cards, Chapters, Content, Definition, Details, Factory, ListingRoute, Media,
    Operation, Order, Route, Rows, Site, Use,
};
use std::collections::BTreeSet;

const ORIGIN: &str = "https://wbnovel.com";
const INVALID: &str = "source.invalid_response";
const NEXT: &str = ".nav-previous a, .pagination a, a.next";

const fn listing(
    id: &'static str, label: &'static str, pattern: &'static str,
) -> ListingRoute<'static> {
    ListingRoute { id, label, route: Route { pattern, next: Some(NEXT) } }
}

const LISTINGS: &[ListingRoute<'static>] = &[
    listing("latest", "Latest", "/all-novel/page/{page}/?m_orderby=latest"),
    listing("popular", "Trending", "/all-novel/page/{page}/?m_orderby=trending"),
    listing("new", "New", "/all-novel/page/{page}/?m_orderby=new-manga"),
    listing("views", "Most Views", "/all-novel/page/{page}/?m_orderby=views"),
    listing("rating", "Rating", "/all-novel/page/{page}/?m_orderby=rating"),
];

#[derive(Default)]
pub struct WbNovel;

impl Site for WbNovel {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.id.wbnovel".into(),
            name: "WbNovel".into(),
            lang: "id".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true,
            description: "Novel bahasa Indonesia dari WbNovel.".into(),
        });
        def.listings = LISTINGS;
        def.search = Some(Route {
            pattern: "/page/{page}/?s={query}&post_type=wp-manga",
            next: Some(NEXT),
        });
        def.cards = Some(Cards {
            rows: Rows { row: ".page-item-detail .item-thumb", title: None, link: Some("a") },
            author: None, cover: Some("a img"),
        });
        def.details = Some(Details {
            title: ".post-title", author: Some(".author-content a"),
            summary: Some(".summary__content p, summary__content p"),
            cover: Some(".summary_image a img"),
        });
        def.chapters = Some(Chapters {
            rows: Rows { row: ".wp-manga-chapter a", title: None, link: None },
            paging: None, order: Order::Document,
        });
        def.content = Some(Content {
            selector: ".reading-content p, .reading-content img", media: Media::Mixed,
        });
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn request(
        &self, def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        if matches!(action, Operation::Catalog(Browse::Listing(_), page, _) if page > 50) {
            return Err("factory.page".into());
        }
        let mut request = def.request(action)?;
        request.use_cookies = false;
        Ok(request)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32,
        _filters: &[FilterValue], response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let url = &response.final_url;
        let doc = Node::parse(&response.body)?;
        let cards = def.cards.as_ref().ok_or(INVALID)?;
        let (selector, max) = match browse {
            Browse::Listing(_) => (cards.rows.row, 50),
            Browse::Search(_) => (".c-tabs-item .row", 100),
        };
        let rows = doc.select(selector)?;
        if rows.len() > 256 {
            return Err("source.limit".into());
        }
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let Some(link) = row.select_first("a[href]")? else { continue };
            let key = def.link(url, &link.attr("href").ok_or(INVALID)?, Use::Page)?;
            if !seen.insert(key.clone()) {
                continue;
            }
            let title = link.attr("title").and_then(text)
                .or_else(|| text(link.text()))
                .or(row.select_first(".post-title a, h3 a, h4 a")?.and_then(|a| text(a.text())))
                .ok_or(INVALID)?;
            let cover_url = cover(def, url, &row, cards.cover.ok_or(INVALID)?)?;
            books.push(BookItem { key, title, author: None, cover_url });
        }
        if books.is_empty() && doc.select_first(".c-tabs-item, .no-results, .page-listing-item")?.is_none() {
            return Err(INVALID.into());
        }
        let mut has_next_page = false;
        if !books.is_empty() && page < max {
            let next = def.catalog_page(browse, page + 1)?;
            has_next_page = doc.select(NEXT)?.into_iter().filter_map(|a| a.attr("href"))
                .any(|raw| def.link(url, &raw, Use::Page).is_ok_and(|link| link == next.url()));
        }
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let rules = def.details.as_ref().ok_or(INVALID)?;
        let title = text(doc.select_first(rules.title)?.ok_or(INVALID)?.text()).ok_or(INVALID)?;
        let author = text(values(&doc, rules.author.ok_or(INVALID)?)?.join(", "));
        let description = text(values(&doc, rules.summary.ok_or(INVALID)?)?.join("\n"));
        let genres = values(&doc, ".genres-content a")?;
        let cover_url = cover(def, key, &doc, rules.cover.ok_or(INVALID)?)?;
        Ok(BookDetails { key: key.to_owned(), title, author, description, cover_url, genres, status: None })
    }

    fn parse_content(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        let mut pages = if CHAPTER_HTML.supported() {
            let body = doc.select_first(".reading-content")?.ok_or(INVALID)?;
            utilities::chapter(&body.outer_html(), key, ".cha-tit, .ads", &[ORIGIN])?
        } else {
            def.parse_content(self, key, response)?
        };
        if let Some(title) = doc.select_first(".cha-tit")?.and_then(|n| text(n.text())) {
            pages.insert(0, Part::Text { text: title });
        }
        Ok(pages)
    }
}

fn cover(
    def: &Definition<'_>, key: &str, node: &Node, css: &str,
) -> Result<Option<String>, String> {
    let Some(img) = node.select_first(css)? else { return Ok(None) };
    Ok(["data-src", "src"].into_iter().find_map(|attr| {
        def.link(key, &img.attr(attr)?, Use::Cover).ok()
    }))
}

fn text(raw: String) -> Option<String> {
    let value = raw.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn values(doc: &Node, selector: &str) -> Result<Vec<String>, String> {
    Ok(doc.select(selector)?.into_iter().filter_map(|n| text(n.text())).collect())
}

export_extended_source!(Factory<WbNovel>);

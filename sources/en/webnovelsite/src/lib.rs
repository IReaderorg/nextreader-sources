// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/en/webnovelsite (WebNovelSite.kt).

use nextreader_source_sdk::{
    capabilities::{Capability, CHAPTER_HTML, HTML_ROWS, DATES},
    export_extended_source,
    host::{html::Node},
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{Grid, document, texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, novel};
use nextreader_template_madara::{self as madara, Profile};

const BASE: &str = "https://webnovel.site";
const INVALID: &str = "source.invalid_response";
impl Profile for WebNovelSite {
    const ID: &'static str = "org.nextreader.en.webnovelsite";
    const NAME: &'static str = "Web Novel Site";
    const LANGUAGE: &'static str = "en";
    const ORIGIN: &'static str = BASE;
}
const ORDER: &[(&str, &str)] = &[
    ("Latest", ""),
    ("Popular", "trending"),
    ("New", "new-manga"),
    ("Most Views", "views"),
    ("Rating", "rating"),
];

#[derive(Default)]
pub struct WebNovelSite;

impl Site for WebNovelSite {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.webnovelsite".into(), name: "Web Novel Site".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Web Novel Site".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), HTML_ROWS.optional(), DATES.optional()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::latest(), Listing::popular(), Listing { id: "new".into(), label: "New".into() }, Listing { id: "views".into(), label: "Most Views".into() }, Listing { id: "rating".into(), label: "Rating".into() }] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Sort by".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), page @ 1..=100, _) if !s.trim().is_empty() && s.len() <= 512 => {
                let query = encode_query_component(s.trim());
                format!("{BASE}/page/{page}/?s={query}&post_type=wp-manga")
            }
            Operation::Catalog(Browse::Listing(id), page @ 1..=100, filters) => {
                let sort = if filters.is_empty() {
                    match id {
                        "latest" => "",
                        "popular" => "trending",
                        "new" => "new-manga",
                        "views" | "rating" => id,
                        _ => return Err(INVALID.into()),
                    }
                } else { order(filters)? };
                let mut url = format!("{BASE}/novel-list/page/{page}/");
                if !sort.is_empty() { url.push_str(&format!("?m_orderby={sort}")); }
                url
            }
            Operation::Details(key) if book(key) => key.to_owned(),
            Operation::Chapters(key, None | Some(1)) if book(key) =>
                return Ok(post(format!("{}/ajax/chapters/", key.trim_end_matches('/')))),
            Operation::Content(key) if document(BASE, key)
                && key.strip_prefix("https://webnovel.site/novel/").is_some_and(|s| s.trim_end_matches('/').contains('/')) =>
                key.to_owned(),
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
        let search = matches!(browse, Browse::Search(_));
        let grid = Grid {
            row: if search { ".c-tabs-item__content" } else { ".page-content-listing .c-image-hover a" },
            anchor: if search { "a[title], .post-title a" } else { "" }, title: "",
            use_title_attr: true, cover: "img",
        };
        let mut books = grid.books(def, &doc, &response.final_url)?;
        books.retain(|b| book(&b.key));
        let has_next_page = !books.is_empty() && page < 100
            && doc.select_first(".nav-previous")?.is_some();
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let mut details = madara::details::<Self>(def, key, response)?;
        if details.description.is_none() {
            let text = texts(&Node::parse(&response.body)?, ".description-summary p")?.join("\n\n");
            details.description = (!text.is_empty()).then_some(text);
        }
        Ok(details)
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        madara::chapter_rows::<Self>(def, key, page.unwrap_or(1), response)
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        madara::content::<Self>(key, &response.body)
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
    document(BASE, key) && key.strip_prefix("https://webnovel.site/novel/")
        .is_some_and(|s| !s.is_empty() && !s.trim_end_matches('/').contains('/'))
}

fn post(url: String) -> HostHttpRequest {
    let mut request = HostHttpRequest::post(url, "");
    request.headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
    request.allow_redirects = false;
    request.use_cookies = false;
    request
}

export_extended_source!(Factory<WebNovelSite>);

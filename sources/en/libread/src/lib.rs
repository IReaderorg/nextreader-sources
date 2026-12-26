// Adapted from IReader-extensions, sources/multisrc/readnovelfull.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Also adapts sources/en/libread. IReader source IDs 1004 (multisrc) and 90 (direct).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterPage, ChapterPageContent, FilterDef, FilterValue,
        HostHttpRequest, HostHttpResponse, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_readnovelfull as family;
use nextreader_template_simple_html::factory::{
    Browse, Definition, Factory, ListingRoute, Operation, Route, Site,
};

const ORIGIN: &str = "https://libread.com";
const LISTINGS: &[ListingRoute<'static>] = &[
    ListingRoute {
        id: "popular",
        label: "Most Popular",
        route: Route { pattern: "/most-popular/{page}", next: Some(".pagination a") },
    },
    ListingRoute {
        id: "latest",
        label: "Latest Novels",
        route: Route { pattern: "/sort/latest-novels/{page}", next: Some(".pagination a") },
    },
];
const TYPES: &[&str] = &["Chinese Novel", "Korean Novel", "Japanese Novel", "English Novel"];
const GENRES: &[&str] = &[
    "Action", "Adult", "Adventure", "Comedy", "Drama", "Eastern", "Ecchi", "Fantasy", "Game",
    "Gender Bender", "Harem", "Historical", "Horror", "Josei", "Martial Arts", "Mature",
    "Mecha", "Mystery", "Psychological", "Reincarnation", "Romance", "School Life", "Sci-fi",
    "Seinen", "Shoujo", "Shounen Ai", "Shounen", "Slice of Life", "Smut", "Sports",
    "Supernatural", "Tragedy", "Wuxia", "Xianxia", "Xuanhuan", "Yaoi",
];

#[derive(Default)]
pub struct LibRead;

impl Site for LibRead {
    fn definition(&self) -> Definition<'_> {
        let manifest = SourceManifest {
            id: "org.nextreader.en.libread".into(),
            name: "LibRead".into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true,
            description: "Reads English web novels from LibRead.".into(),
        };
        family::definition(manifest, LISTINGS)
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn filters(&self) -> Vec<FilterDef> {
        let options = std::iter::once("All").chain(TYPES.iter().copied())
            .chain(GENRES.iter().copied()).map(str::to_owned).collect();
        vec![FilterDef::Select {
            id: "category".into(), label: "Novel Type/Genre".into(), options,
        }]
    }

    fn request(
        &self, def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let Operation::Catalog(browse, page, filters) = action else {
            return def.request(action);
        };
        let category = match filters {
            [] => "All",
            [choice] if choice.id == "category" => choice.value.as_str(),
            _ => return Err("factory.filter".into()),
        };
        if category != "All" && !TYPES.contains(&category) && !GENRES.contains(&category) {
            return Err("factory.filter".into());
        }
        if !(1..=100).contains(&page) {
            return Err("factory.page".into());
        }
        match browse {
            // Search is the site's independent form, without genre or page fields.
            Browse::Search(query) => {
                if page != 1 || query.trim().is_empty() || query.len() > 1024 {
                    return Err("factory.query".into());
                }
                let body = format!("searchkey={}", encode_query_component(query.trim()));
                let mut request = HostHttpRequest::post(format!("{ORIGIN}/search/"), body);
                request.headers.insert("content-type".into(), "application/x-www-form-urlencoded".into());
                request.allow_redirects = false;
                Ok(request)
            }
            Browse::Listing("popular" | "latest") if category != "All" => {
                let path = if TYPES.contains(&category) {
                    let language = category.to_ascii_lowercase().replace(' ', "-");
                    format!("/sort/latest-release/{language}/{page}")
                } else {
                    format!("/genre/{}/{page}", category.replace(' ', "+"))
                };
                Ok(HostHttpRequest::get(format!("{ORIGIN}{path}")))
            }
            Browse::Listing(_) if page > 10 => Err("factory.page".into()),
            Browse::Listing(_) => def.request(Operation::Catalog(browse, page, &[])),
        }
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn send(&self, request: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        family::send(request)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32,
        filters: &[FilterValue], response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        family::catalog(self, def, browse, page, filters, response)
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        family::details(self, def, key, response)
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        family::chapter_links(self, def, key, response, false)
    }

    fn parse_content(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let mut pages = family::prose(def, key, response)?;
        // The direct source omits the short trailing site signature.
        if matches!(pages.last(), Some(ChapterPageContent::Text { text })
            if text.len() <= 160 && text.to_ascii_lowercase().contains("libread"))
        {
            pages.pop();
        }
        if pages.is_empty() {
            return Err("source.invalid_response".into());
        }
        Ok(pages)
    }
}

export_extended_source!(Factory<LibRead>);

// Adapted from IReader-extensions, sources/multisrc/readnovelfull.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Legacy IReader AllNovel source ID 1002.

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::html::Node,
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterPage, ChapterPageContent, FilterValue, HostHttpRequest,
        HostHttpResponse, SourceManifest,
    },
};
use nextreader_template_readnovelfull as family;
use nextreader_template_simple_html::factory::{
    Browse, Definition, Factory, ListingRoute, Operation, Route, Site,
};

const ORIGIN: &str = "https://allnovel.org";
const LISTINGS: &[ListingRoute<'static>] = &[ListingRoute {
    id: "latest",
    label: "Latest",
    route: Route { pattern: "/latest-release-novel?page={page}", next: Some(".pagination a") },
}];

#[derive(Default)]
pub struct AllNovel;

impl Site for AllNovel {
    fn definition(&self) -> Definition<'_> {
        let manifest = SourceManifest {
            id: "org.nextreader.en.allnovel".into(),
            name: "AllNovel".into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true,
            description: "Reads English web novels from AllNovel.".into(),
        };
        let mut def = family::definition(manifest, LISTINGS);
        def.search = Some(Route { pattern: "/search?keyword={query}", next: None });
        def
    }

    fn page_actions(&self) -> Vec<Action> {
        // A rendered book page alone cannot establish that the AJAX archive is complete.
        vec![Action::BookDetails]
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

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let def = self.definition();
        let book = def.response(self, Operation::Chapters(key, page))?;
        if let Some(id) = archive_id(key, &book.body)? {
            let url = format!("{ORIGIN}/ajax-chapter-option?novelId={id}");
            match def.response(self, Operation::Chapters(&url, None)) {
                Ok(archive) => {
                    let result = family::chapter_links(self, &def, key, &archive, true)?;
                    if !result.chapters.is_empty() {
                        return Ok(result);
                    }
                }
                // A missing archive can occur when the catalog is inline.
                Err(error) if error == "source.removed" => {}
                Err(error) => return Err(error),
            }
        }
        self.parse_chapters(&def, key, page, &book)
    }

    fn parse_content(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        family::prose(def, key, response)
    }
}

fn archive_id(key: &str, html: &str) -> Result<Option<String>, String> {
    let doc = Node::parse(html)?;
    for (selector, attr) in [("#rating", "data-novel-id"), ("input#id_post", "value")] {
        if let Some(value) = doc.select_first(selector)?.and_then(|node| node.attr(attr)) {
            let id = value.trim();
            if !id.is_empty() {
                if id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("source.invalid_response".into());
                }
                return Ok(Some(id.to_owned()));
            }
        }
    }
    // Some editions put the numeric ID only in the public book path.
    Ok(key.split('?').next().unwrap_or_default()
        .split(|c: char| !c.is_ascii_digit())
        .find(|part| !part.is_empty() && part.len() <= 20)
        .map(str::to_owned))
}

export_extended_source!(Factory<AllNovel>);

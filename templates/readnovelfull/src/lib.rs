// Adapted from IReader-extensions, sources/multisrc/readnovelfull.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Optional operations for ReadNovelFull-style sites. Each Site can replace
//! individual parsers, transport or routes, or use these functions directly.

mod chapters;
mod metadata;

pub use chapters::{chapter_links, prose};
pub use metadata::{catalog, details};

use nextreader_source_sdk::host::http;
use nextreader_source_sdk::protocol::{HostHttpRequest, HostHttpResponse, SourceManifest};
use nextreader_template_simple_html::factory::{
    Cards, Chapters, Content, Definition, Details, ListingRoute, Media, Order, Rows,
};

const INVALID: &str = "source.invalid_response";
const LIMIT: &str = "source.limit";

/// Initial selectors may be replaced before returning the definition.
pub fn definition(
    manifest: SourceManifest,
    listings: &'static [ListingRoute<'static>],
) -> Definition<'static> {
    let mut def = Definition::custom(manifest);
    def.listings = listings;
    def.cards = Some(Cards {
        rows: Rows {
            row: ".archive .row, .col-content .row, .list-novel .row, .li-row",
            title: Some(".tit"),
            link: Some("h3.novel-title a, .novel-title a, h3 a"),
        },
        author: None,
        cover: Some("img"),
    });
    def.details = Some(Details {
        title: ".books .title, h3.title, .book-info .title, h1.tit",
        cover: Some(".books .book img, .book img, .book-info img, .pic > img"),
        summary: Some(".desc-text, .inner, .summary .content"),
        author: None,
    });
    def.chapters = Some(Chapters {
        rows: Rows {
            row: "#list-chapter li a, .list-chapter li a, ul.chapter-list li a, #idData li a",
            title: Some("span, .chapter-text"),
            link: None,
        },
        paging: None,
        order: Order::Document,
    });
    def.content = Some(Content {
        selector: "#chr-content, #chapter-content, .chapter-content, .txt",
        media: Media::Prose,
    });
    def
}

/// Public catalogs and chapters need neither stored cookies nor credentials.
pub fn send(request: &HostHttpRequest) -> Result<HostHttpResponse, String> {
    let mut anonymous = request.clone();
    anonymous.use_cookies = false;
    let response = http::request(&anonymous)?;
    match response.status {
        200 => Ok(response),
        401 => Err("source.authentication".into()),
        403 => Err("source.permission".into()),
        404 | 410 => Err("source.removed".into()),
        429 => Err("source.rate_limited".into()),
        _ => Err("source.unavailable".into()),
    }
}

fn non_blank(text: String) -> Option<String> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

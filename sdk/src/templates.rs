//! Optional building blocks for Source and ExtendedSource implementations.
//! Builders never send a request. Call Request::send after customizing it,
//! or feed a parser the response from your own transport or supplied page.
//! Declare host.utilities v1 for host parsing and host.http v2 for Request.
//! POST also requires host.http.write v1 and an explicit host grant.
#[path = "templates_api.rs"]
pub mod api;
#[path = "templates_extractor.rs"]
pub mod extractor;
#[path = "templates_feed.rs"]
pub mod feed;
#[path = "templates_html.rs"]
pub mod html;
#[path = "templates_media.rs"]
pub mod media;
#[path = "templates_variants.rs"]
mod variants;
pub use variants::{Variant, Variants, dispatch_variants};

use crate::protocol::{BookItem, BookPage, ChapterItem, ChapterPage};

const INVALID: &str = "source.invalid_response";
const LIMIT: &str = "source.limit";

/// A continuation is a source-specific cursor or link. Keep it separate
/// from stable book and chapter keys. Never follow it automatically.
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<String>,
}

impl From<Page<BookItem>> for BookPage {
    fn from(page: Page<BookItem>) -> Self {
        Self { books: page.items, has_next_page: page.next.is_some() }
    }
}

impl From<Page<ChapterItem>> for ChapterPage {
    fn from(page: Page<ChapterItem>) -> Self {
        Self { chapters: page.items, has_next_page: page.next.is_some() }
    }
}

fn nonempty(s: &str) -> Option<String> {
    let value = s.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

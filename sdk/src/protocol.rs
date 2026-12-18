use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ABI_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceManifest {
    pub id: String,
    pub name: String,
    pub lang: String,
    pub version: u32,
    #[serde(default)]
    pub nsfw: bool,
    pub base_urls: Vec<String>,
    #[serde(default)]
    pub supports_latest: bool,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub label: String,
}

impl Listing {
    pub fn popular() -> Self {
        Self {
            id: "popular".into(),
            label: "Popular".into(),
        }
    }

    pub fn latest() -> Self {
        Self {
            id: "latest".into(),
            label: "Latest".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FilterDef {
    Select {
        id: String,
        label: String,
        options: Vec<String>,
    },
    Text {
        id: String,
        label: String,
    },
    Toggle {
        id: String,
        label: String,
        default: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterValue {
    pub id: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookItem {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookPage {
    pub books: Vec<BookItem>,
    #[serde(default)]
    pub has_next_page: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookDetails {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterItem {
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub number: Option<f32>,
    #[serde(default)]
    pub date_upload: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChapterPage {
    pub chapters: Vec<ChapterItem>,
    #[serde(default)]
    pub has_next_page: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChapterPageContent {
    Text {
        text: String,
    },
    Html {
        html: String,
    },
    ImageUrl {
        url: String,
        #[serde(default)]
        alt: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SourceRequest {
    Manifest,
    Listings,
    Filters,
    BookList {
        listing_id: String,
        page: u32,
        #[serde(default)]
        filters: Vec<FilterValue>,
    },
    Search {
        query: String,
        page: u32,
        #[serde(default)]
        filters: Vec<FilterValue>,
    },
    BookDetails {
        book_key: String,
    },
    Chapters {
        book_key: String,
        #[serde(default)]
        page: Option<u32>,
    },
    ChapterContent {
        chapter_key: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceResponse {
    Manifest { manifest: SourceManifest },
    Listings { listings: Vec<Listing> },
    Filters { filters: Vec<FilterDef> },
    BookPage { page: BookPage },
    BookDetails { details: BookDetails },
    ChapterPage { page: ChapterPage },
    ChapterContent { pages: Vec<ChapterPageContent> },
    Error { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostHttpRequest {
    pub url: String,
    #[serde(default = "default_get")]
    pub method: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default = "default_true")]
    pub allow_redirects: bool,
    #[serde(default = "default_true")]
    pub use_cookies: bool,
}

fn default_get() -> String {
    "GET".into()
}

fn default_true() -> bool {
    true
}

impl HostHttpRequest {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            method: "GET".into(),
            headers: BTreeMap::new(),
            body: None,
            allow_redirects: true,
            use_cookies: true,
        }
    }

    pub fn post(url: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            method: "POST".into(),
            headers: BTreeMap::new(),
            body: Some(body.into()),
            allow_redirects: true,
            use_cookies: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostHttpResponse {
    pub status: u16,
    pub final_url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostWebViewRequest {
    pub url: String,
    #[serde(default)]
    pub wait_selector: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u32>,
}

/// Packs a `(ptr, len)` guest slice into a single `i64` for WASM ABI return values.
#[inline]
pub fn pack_ptr_len(ptr: i32, len: i32) -> i64 {
    ((ptr as u32 as u64) << 32 | (len as u32 as u64)) as i64
}

/// Unpacks a `(ptr, len)` pair encoded by `pack_ptr_len`.
#[inline]
pub fn unpack_ptr_len(packed: i64) -> (i32, i32) {
    let raw = packed as u64;
    let ptr = (raw >> 32) as u32 as i32;
    let len = (raw & 0xffff_ffff) as u32 as i32;
    (ptr, len)
}

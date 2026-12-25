//! Optional source.discovery v1. Advertise Capability::optional(ID, VERSION)
//! and implement ExtendedSource::discovery. Schema runs offline. Query runs
//! only after a user action, with the current installation's approved access.
use crate::{ExtendedSource, capabilities::Failure};
use serde::{Deserialize, Serialize};

pub const ID: &str = "source.discovery";
pub const VERSION: u32 = 1;

pub enum Request {
    Schema,
    Query(Query),
}

pub enum Response {
    Schema(Schema),
    Page(Page),
}

#[derive(Clone, Default, Deserialize)]
pub struct Query {
    pub section: String,
    /// Search/suggest text, namespace:value for externalId, or a reviewed
    /// public URL for directLink. Never receives browser credentials.
    pub query: Option<String>,
    pub book_url: Option<String>,
    pub target: Option<String>,
    /// Omit a facet from both lists to ignore it.
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    pub sort: Option<String>,
    pub variant: Option<String>,
    pub preferred_edition: Option<String>,
    pub cursor: Option<String>,
}

/// Key is a stable identifier, label is the text to show users.
#[derive(Clone, Default, Serialize)]
pub struct Choice {
    pub key: String,
    pub kind: String,
    pub label: String,
}

impl Choice {
    pub fn new(key: impl Into<String>, kind: impl Into<String>, label: impl Into<String>) -> Self {
        Self { key: key.into(), kind: kind.into(), label: label.into() }
    }
}

#[derive(Clone, Default, Serialize)]
pub struct Schema {
    /// Up to 32. Browse kinds: home, popular, latest, trending, ranking,
    /// recommendations, calendar, tags, genres, search, suggest, externalId,
    /// directLink. Book kinds: author, related, franchise, order, editions,
    /// groups, servers, schedule. Either: creator, studio, cast, collection.
    pub sections: Vec<Choice>,
    /// Up to 128 genre, tag or filter entries. Other lists allow 32 entries.
    pub facets: Vec<Choice>,
    /// Kind sort.
    pub sorts: Vec<Choice>,
    /// Kinds variant, group, language, quality or server.
    pub variants: Vec<Choice>,
    /// Kind edition, referenced from Item.edition.
    pub editions: Vec<Choice>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Relation {
    Adaptation,
    Sequel,
    Prequel,
    SpinOff,
    AlternateVersion,
    Translation,
    SideStory,
    Remake,
    Original,
    Franchise,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    Publisher,
    SourceCatalog,
}

/// Only explicit mappings to the exact chapter_url are supported. Omit
/// uncertain matches. Never infer these from position, title or episode number.
#[derive(Clone, Serialize)]
pub struct EpisodeMapping {
    pub episode_key: String,
    pub evidence: Evidence,
}

#[derive(Clone, Default, Serialize)]
pub struct Item {
    /// Stable relative identifier, no URL or access token.
    pub key: String,
    /// One source.content work kind.
    pub kind: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Public HTTPS links use the approved primary origin. Never send
    /// credentials, temporary signatures, queries or URL fragments.
    pub book_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mapping: Option<EpisodeMapping>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation: Option<Relation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Unix milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_at_ms: Option<i64>,
    /// One-based rank or sequence number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
}

/// User-reviewed navigation to another declared section. The action never
/// grants HTTP access, starts playback or installs a source.
#[derive(Clone, Default, Serialize)]
pub struct Action {
    pub section: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_url: Option<String>,
}

#[derive(Clone, Default, Serialize)]
pub struct Page {
    /// Up to 128 results. Keep unique stable item keys across pages.
    pub items: Vec<Item>,
    /// Up to 16. A suggest query returns only suggestions.
    pub suggestions: Vec<String>,
    /// Up to 32 actions.
    pub actions: Vec<Action>,
    /// Opaque relative identifier or base64url without padding. Never a URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

pub(crate) fn dispatch<S: ExtendedSource>(input: &[u8]) -> Result<Vec<u8>, Failure> {
    #[derive(Deserialize)]
    struct Input {
        version: u32,
        operation: String,
        query: Option<Query>,
    }
    #[derive(Serialize)]
    struct Output {
        kind: &'static str,
        version: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        schema: Option<Schema>,
        #[serde(skip_serializing_if = "Option::is_none")]
        page: Option<Page>,
    }
    let input: Input = serde_json::from_slice(input).map_err(|_| Failure::InvalidResponse)?;
    let source = S::default();
    if input.version != VERSION
        || !source.capabilities().iter().any(|entry| entry.id == ID && entry.version == VERSION)
    {
        return Err(Failure::Unsupported);
    }
    let request = match (input.operation.as_str(), input.query) {
        ("schema", None) => Request::Schema,
        ("query", Some(query)) => Request::Query(query),
        _ => return Err(Failure::InvalidResponse),
    };
    let (schema, page) = match (&request, source.discovery(&request)?) {
        (Request::Schema, Response::Schema(schema)) => (Some(schema), None),
        (Request::Query(_), Response::Page(page)) => (None, Some(page)),
        _ => return Err(Failure::InvalidResponse),
    };
    serde_json::to_vec(&Output { kind: "discovery", version: VERSION, schema, page })
        .map_err(|_| Failure::InvalidResponse)
}

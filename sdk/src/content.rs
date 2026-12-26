//! Content v1 is independent of the legacy chapter/manifest layouts.
//! Keep temporary fetch URLs separate from work, edition and asset keys.
//! Optional collections group volumes and seasons. Timing is in milliseconds
//! except for expires_at, which is an absolute Unix time in seconds.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ID: &str = "source.content";
pub const RESOLVE_ID: &str = "source.resolve";
pub const ILLUSTRATED_ID: &str = "source.illustrated";
pub const VERSION: u32 = 1;

/// A separately installed extension may implement content() for these opaque keys.
/// A selector cannot carry a website, cookie or signed media address.
pub const EXTRACTOR_ID: &str = "source.extractor";
/// A dedicated service has no catalog. Mixed providers omit this marker.
pub const EXTRACTOR_ONLY_ID: &str = "source.extractor_only";
pub const METADATA_ID: &str = "source.metadata";

pub fn extractor_reference(source_id: &str, reference: &str) -> Result<String, String> {
    let valid = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.');
    if !(1..=120).contains(&source_id.len()) || !source_id.bytes().all(valid)
        || !source_id.as_bytes()[0].is_ascii_alphanumeric()
        || reference.is_empty() || reference == "." || reference == ".."
        || !reference.bytes().all(valid) || source_id.len() + reference.len() > 247
    {
        return Err("source.invalid_response".into());
    }
    Ok(format!("extract/{source_id}/{reference}"))
}

pub type Metadata = BTreeMap<String, MetadataValue>;

impl Work {
    /// Offline opt-in. The reader asks before requesting chapter headers or
    /// the pages of a selected chapter through ExtendedSource::resolve.
    /// Keep a normal static content response for hosts without this feature.
    pub fn illustrated_catalog(
        key: impl Into<String>, kind: impl Into<String>, title: impl Into<String>,
    ) -> Self {
        let marker = MetadataValue {
            version: VERSION,
            values: BTreeMap::from([("catalog".into(), "online".into())]),
        };
        Self {
            key: key.into(), kind: kind.into(), title: title.into(),
            metadata: BTreeMap::from([("nextreader.illustrated".into(), marker)]),
            ..Self::default()
        }
    }
}

#[derive(Clone, Default, Deserialize)]
pub struct Request {
    pub work_key: String,
    pub cursor: Option<String>,
    pub part_key: Option<String>,
    pub asset_key: Option<String>,
}

#[derive(Default)]
pub struct Page {
    pub work: Work,
    pub next_cursor: Option<String>,
}

impl From<Work> for Page {
    fn from(work: Work) -> Self {
        Self { work, next_cursor: None }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Work {
    pub key: String,
    pub kind: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub titles: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub external_ids: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: Metadata,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<Collection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Collection {
    pub key: String,
    pub kind: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Part {
    pub key: String,
    pub kind: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collection_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scanlator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploader: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: Metadata,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<Segment>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Segment {
    pub key: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: Metadata,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transcript: Vec<Cue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Track {
    pub key: String,
    pub kind: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deferred_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic_range: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_rate_milli: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seekable: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adaptive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cast: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub download: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Marker {
    pub kind: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct MetadataValue {
    pub version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
}

impl Track {
    /// Direct transport. Seeking, offline storage and casting are opt-in.
    pub fn file(key: &str, kind: &str, label: &str, url: String) -> Self {
        Self {
            key: key.into(),
            kind: kind.into(),
            label: label.into(),
            url: Some(url),
            ..Self::default()
        }
    }

    pub fn deferred(key: &str, kind: &str, label: &str, handle: String) -> Self {
        Self {
            key: key.into(),
            kind: kind.into(),
            label: label.into(),
            deferred_key: Some(handle),
            ..Self::default()
        }
    }
}

impl Segment {
    pub fn text(key: &str, format: &str, text: String) -> Self {
        Self {
            key: key.into(),
            kind: "text".into(),
            format: Some(format.into()),
            text: Some(text),
            ..Self::default()
        }
    }
}

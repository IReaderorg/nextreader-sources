//! Optional media declarations and descriptors. ABI v1 does not require these
//! fields or dispatch this operation. The host negotiates support before use.
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advertisement {
    pub version: u32,
    pub kinds: Vec<String>,
    pub capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub work_key: String,
    pub media_kind: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Media,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Command {
    pub op: Operation,
    pub version: u32,
    #[serde(flatten)]
    pub request: Request,
}

#[derive(Serialize, Deserialize)]
pub struct Response {
    pub kind: Operation,
    pub version: u32,
    pub work_key: String,
    pub media_kind: String,
    pub items: Vec<Item>,
}

// Do not expose guest contents or temporary URLs in failure diagnostics.
impl std::fmt::Debug for Response {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Response")
            .field("version", &self.version)
            .field("item_count", &self.items.len())
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize)]
pub struct Item {
    pub key: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Ltr,
    Rtl,
    Vertical,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Part {
    Text {
        key: String,
        text: String,
    },
    Image {
        key: String,
        url: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        alt: Option<String>,
    },
    Video {
        key: String,
        choices: Vec<VideoChoice>,
    },
}

/// URLs may expire or contain temporary credentials. Never persist them as keys.
#[derive(Serialize, Deserialize)]
pub struct VideoChoice {
    pub quality: String,
    pub url: String,
    /// Unix time in seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtitles: Vec<Subtitle>,
}

#[derive(Serialize, Deserialize)]
pub struct Subtitle {
    pub language: String,
    pub url: String,
}

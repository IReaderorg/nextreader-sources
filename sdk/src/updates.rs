//! Optional source.updates v1. Implement only if the provider has a stable
//! publication cursor. Ordinary ABI 1 chapter listing remains the fallback.
use crate::{ExtendedSource, capabilities::Failure, protocol::ChapterItem};
use serde::{Deserialize, Serialize};

pub const ID: &str = "source.updates";
pub const VERSION: u32 = 1;
pub const MAX_ROWS: u32 = 256;

#[derive(Clone, Serialize, Deserialize)]
pub struct Request {
    /// Canonical public book URL from the linked library.
    pub book_key: String,
    /// None asks for a watermark before a complete chapter listing. Return
    /// Response::seed and do not send chapter rows on that call.
    pub cursor: Option<String>,
    /// Maximum number of changed or newly published rows in this page.
    pub limit: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Response {
    /// Durable opaque checkpoint after these changes. Use 1–256 ASCII
    /// letters, digits, dot, underscore, tilde or hyphen. Never use a secret,
    /// session token, signed URL or personal data as a cursor.
    pub cursor: String,
    /// Upsert by canonical public same-origin HTTPS path. No deletion,
    /// reordering or query strings. Preserve original chapter URLs on edits.
    pub chapters: Vec<ChapterItem>,
    /// A nonempty page may request continuation using its new cursor.
    pub has_more: bool,
}

impl Response {
    /// Also suitable for a poll with no changes. If a prior checkpoint is
    /// obsolete, return Failure::Expired instead to request a full refresh.
    pub fn seed(cursor: impl Into<String>) -> Self {
        Self { cursor: cursor.into(), chapters: Vec::new(), has_more: false }
    }
}

pub(crate) fn dispatch<S: ExtendedSource>(input: &[u8]) -> Result<Vec<u8>, Failure> {
    #[derive(Deserialize)]
    struct Input {
        version: u32,
        #[serde(flatten)]
        request: Request,
    }
    #[derive(Serialize)]
    struct Output {
        kind: &'static str,
        version: u32,
        #[serde(flatten)]
        response: Response,
    }
    let input: Input = serde_json::from_slice(input).map_err(|_| Failure::InvalidResponse)?;
    let source = S::default();
    if input.version != VERSION
        || !source.capabilities().iter().any(|entry| entry.id == ID && entry.version == VERSION)
    {
        return Err(Failure::Unsupported);
    }
    if !(1..=MAX_ROWS).contains(&input.request.limit)
        || input.request.book_key.len() > 4096
        || input.request.cursor.as_ref().is_some_and(|s| s.len() > 256)
    {
        return Err(Failure::InvalidResponse);
    }
    let response = source.updates(&input.request)?;
    if response.chapters.len() > input.request.limit as usize {
        return Err(Failure::InvalidResponse);
    }
    serde_json::to_vec(&Output { kind: "updates", version: VERSION, response })
        .map_err(|_| Failure::InvalidResponse)
}

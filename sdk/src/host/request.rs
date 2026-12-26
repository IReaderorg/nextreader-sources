//! Optional HTTP v2. The host chooses policy, DNS, rate limits and secrets.
//! Use Capability::required("host.http", 2) for guests depending on this path.
use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    Text { text: String },
    Json { text: String },
    Form { fields: Vec<(String, String)> },
    Multipart { parts: Vec<FormPart> },
}

#[derive(Serialize)]
pub struct FormPart {
    pub name: String,
    pub filename: Option<String>,
    pub content_type: Option<String>,
    pub data: Vec<u8>,
}

#[derive(Serialize)]
pub struct Request {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<Body>,
    pub allow_redirects: bool,
    pub use_cookies: bool,
    pub bearer: bool,
    pub timeout_ms: Option<u32>,
    pub retries: u8,
    pub bytes: bool,
}

#[derive(Deserialize)]
pub struct Response {
    pub status: u16,
    pub final_url: String,
    pub headers: BTreeMap<String, String>,
    pub body: String,
    pub bytes: Vec<u8>,
}

impl Request {
    pub fn new(method: &str, url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            method: method.to_ascii_uppercase(),
            headers: BTreeMap::new(),
            body: None,
            allow_redirects: false,
            use_cookies: false,
            bearer: false,
            timeout_ms: None,
            retries: 0,
            bytes: false,
        }
    }

    pub fn get(url: impl Into<String>) -> Self {
        Self::new("GET", url)
    }

    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.insert(name.to_ascii_lowercase(), value.into());
        self
    }

    pub fn with_body(mut self, body: Body) -> Self {
        self.body = Some(body);
        self
    }

    pub fn json(self, value: &impl Serialize) -> Result<Self, String> {
        let text = serde_json::to_string(value).map_err(|_| "source.invalid_response")?;
        Ok(self.with_body(Body::Json { text }))
    }

    pub fn range(mut self, start: u64, length: u32) -> Result<Self, String> {
        if self.method != "GET" || length == 0 || length > 256 * 1024 {
            return Err("source.limit".into());
        }
        let end = start.checked_add(u64::from(length - 1)).ok_or("source.limit")?;
        self.bytes = true;
        Ok(self.header("range", format!("bytes={start}-{end}")))
    }

    /// Stream a range-capable resource through the existing HTTP v2 import.
    /// The host checks Content-Range and enforces the request budget. A
    /// multi-chunk transfer pins a strong ETag and never follows redirects.
    /// Treat the sink as provisional until this function succeeds.
    pub fn read_chunks(
        mut self, limit: u64, mut consume: impl FnMut(&[u8]) -> Result<(), String>,
    ) -> Result<u64, String> {
        const STEP: u64 = 256 * 1024;
        const MAX_STEPS: u64 = 32;
        const INVALID: &str = "source.invalid_response";
        if limit == 0 || limit > STEP * MAX_STEPS {
            return Err("source.limit".into());
        }
        if self.method != "GET" || self.body.is_some() || self.allow_redirects
            || self.headers.keys().any(|key| {
                key.eq_ignore_ascii_case("range") || key.to_ascii_lowercase().starts_with("if-")
            })
        {
            return Err("source.unsupported".into());
        }
        let mut offset = 0;
        let mut total = None;
        for _ in 0..MAX_STEPS {
            let length = STEP.min(total.unwrap_or(limit) - offset) as u32;
            self = self.range(offset, length)?;
            let chunk = self.send()?;
            match chunk.status {
                206 => {}
                401 => return Err("source.authentication".into()),
                403 => return Err("source.permission".into()),
                404 | 410 => return Err("source.removed".into()),
                412 | 416 => return Err("source.stale".into()),
                429 => return Err("source.rate_limited".into()),
                500..=599 => return Err("source.unavailable".into()),
                _ => return Err(INVALID.into()),
            }
            // The import rejects a range that does not start at offset or
            // whose returned span differs from the number of bytes.
            let size = chunk.headers.get("content-range")
                .and_then(|value| value.rsplit_once('/'))
                .and_then(|(_, n)| n.parse::<u64>().ok()).ok_or(INVALID)?;
            if size > limit { return Err("source.limit".into()); }
            if total.is_some_and(|previous| size != previous) {
                return Err("source.stale".into());
            }
            let end = offset.checked_add(chunk.bytes.len() as u64).ok_or(INVALID)?;
            if end <= offset || end > size || (end - offset) > u64::from(length) {
                return Err(INVALID.into());
            }
            if let Some(expected) = self.headers.get("if-match") {
                if chunk.headers.get("etag") != Some(expected) {
                    return Err("source.stale".into());
                }
            } else if end != size {
                let tag = chunk.headers.get("etag").filter(|tag| {
                    (2..=1024).contains(&tag.len()) && tag.starts_with('"') && tag.ends_with('"')
                        && tag[1..tag.len() - 1].bytes().all(|b| (33..=126).contains(&b) && b != b'"')
                }).ok_or("source.unsupported")?;
                self.headers.insert("if-match".into(), tag.clone());
            }
            consume(&chunk.bytes)?;
            if end == size { return Ok(size); }
            total = Some(size);
            offset = end;
        }
        Err("source.limit".into())
    }

    /// Reuse a text request prepared for ABI 1 without implicitly transferring
    /// its ambient cookie behavior. Cookies, bearer and writes each require
    /// their own declaration, explicit request intent and reader permission.
    pub fn from_text(request: &crate::protocol::HostHttpRequest) -> Self {
        let mut next = Self::new(&request.method, request.url.clone());
        next.headers.clone_from(&request.headers);
        next.body = request.body.clone().map(|text| Body::Text { text });
        next.allow_redirects = request.allow_redirects;
        next
    }

    pub fn send_text(&self) -> Result<crate::protocol::HostHttpResponse, String> {
        if self.bytes { return Err("source.unsupported".into()); }
        let response = self.send()?;
        Ok(crate::protocol::HostHttpResponse {
            status: response.status,
            final_url: response.final_url,
            headers: response.headers,
            body: response.body,
        })
    }

    pub fn send(&self) -> Result<Response, String> {
        #[derive(Serialize)]
        struct Envelope<'a> {
            op: &'static str,
            version: u32,
            request: &'a Request,
        }
        super::exchange(&Envelope { op: "request", version: 2, request: self })
    }
}

/// A complete server-sent event. Incomplete frames at EOF are never emitted.
/// The last event ID is data only. It never schedules a reconnection.
#[derive(Deserialize)]
pub struct Event {
    pub event: String,
    pub data: String,
    pub id: Option<String>,
}

/// One anonymous HTTPS event window in a foreground source call. Declare
/// host.http v2 and host.http.sse v1. The reader separately approves the
/// specific origin. No redirects, cookies, credentials or automatic retries.
#[derive(Serialize)]
pub struct Events {
    pub url: String,
    /// 250 through 5000 ms, limited further by the host call deadline.
    pub timeout_ms: u32,
    /// 1 through 16 complete events, with a 64 KiB window limit.
    pub max_events: u8,
}

impl Events {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into(), timeout_ms: 3000, max_events: 1 }
    }

    pub fn read(&self) -> Result<Vec<Event>, String> {
        if !(250..=5000).contains(&self.timeout_ms) || !(1..=16).contains(&self.max_events) {
            return Err("source.limit".into());
        }
        #[derive(Serialize)]
        struct Envelope<'a> {
            op: &'static str,
            version: u32,
            request: &'a Events,
        }
        super::exchange(&Envelope { op: "events", version: 1, request: self })
    }
}

/// An anonymous, receive-only WebSocket window, independent of SSE.
/// Declare host.http v2 and host.http.websocket v1. The reader must grant
/// temporary access for the matching HTTPS origin in a foreground call.
/// No query, fragment, credentials, cookies, redirect, guest write or retries.
#[derive(Serialize)]
pub struct WebSocket {
    pub url: String,
    /// 250 through 5000 ms, limited further by the enclosing host call.
    pub timeout_ms: u32,
    /// 1 through 16 complete text messages, 16 KiB each, 64 KiB total.
    pub max_messages: u8,
}

impl WebSocket {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into(), timeout_ms: 3000, max_messages: 1 }
    }

    pub fn read(&self) -> Result<Vec<String>, String> {
        if !(250..=5000).contains(&self.timeout_ms) || !(1..=16).contains(&self.max_messages) {
            return Err("source.limit".into());
        }
        #[derive(Serialize)]
        struct Envelope<'a> {
            op: &'static str,
            version: u32,
            request: &'a WebSocket,
        }
        super::exchange(&Envelope { op: "websocket", version: 1, request: self })
    }
}

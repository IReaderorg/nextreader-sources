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

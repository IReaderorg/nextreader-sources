//! A declaration describes compatibility only. It never grants any access.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capability {
    pub id: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
}

impl Capability {
    pub fn optional(id: impl Into<String>, version: u32) -> Self {
        Self { id: id.into(), version, required: false }
    }

    pub fn required(id: impl Into<String>, version: u32) -> Self {
        Self { id: id.into(), version, required: true }
    }
}

/// A named operation at one exact protocol version. Keep the name and
/// version together when declaring a requirement or checking for a fallback.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Feature {
    pub id: &'static str,
    pub version: u32,
}

impl Feature {
    pub const fn new(id: &'static str, version: u32) -> Self {
        Self { id, version }
    }

    pub fn optional(self) -> Capability { Capability::optional(self.id, self.version) }

    pub fn required(self) -> Capability { Capability::required(self.id, self.version) }

    /// Does this host understand the feature? Actual permissions are checked
    /// on each operation. In particular this is never consent for a request.
    pub fn supported(self) -> bool {
        crate::host::contract(Some(self.id), Some(self.version))
    }

    pub fn matches(self, declaration: &Capability) -> bool {
        self.id == declaration.id && self.version == declaration.version
    }
}

pub const IREADER: Feature = Feature::new("source.ireader", 1);
pub const UPDATES: Feature = Feature::new(crate::updates::ID, crate::updates::VERSION);
pub const RESOLVE: Feature = Feature::new(crate::content::RESOLVE_ID, crate::content::VERSION);
pub const ILLUSTRATED: Feature = Feature::new(crate::content::ILLUSTRATED_ID, crate::content::VERSION);
pub const STORYBOARD: Feature = Feature::new("source.storyboard", 1);
pub const CONTENT: Feature = Feature::new(crate::content::ID, crate::content::VERSION);
pub const BROADCAST: Feature = Feature::new(crate::broadcast::ID, crate::broadcast::VERSION);
pub const METADATA: Feature = Feature::new(crate::content::METADATA_ID, crate::content::VERSION);
pub const EXTRACTOR: Feature = Feature::new(crate::content::EXTRACTOR_ID, crate::content::VERSION);
pub const EXTRACTOR_ONLY: Feature =
    Feature::new(crate::content::EXTRACTOR_ONLY_ID, crate::content::VERSION);
pub const DISCOVERY: Feature = Feature::new(crate::discovery::ID, crate::discovery::VERSION);
pub const PREFERENCES: Feature = Feature::new(crate::preferences::ID, crate::preferences::VERSION);
pub const UTILITIES: Feature = Feature::new("host.utilities", 1);
pub const HTML_ROWS: Feature = Feature::new("host.html_rows", 1);
pub const PAGINATION: Feature = Feature::new("host.pagination", 1);
pub const DATES: Feature = Feature::new("host.dates", 1);
pub const CHAPTER_HTML: Feature = Feature::new("host.chapter_html", 1);
pub const HTTP_V2: Feature = Feature::new("host.http", 2);
pub const ACCOUNTS: Feature = Feature::new(crate::accounts::ID, crate::accounts::VERSION);
/// Declare with .required() so older readers reject incomplete installations.
pub const DEPENDENCIES: Feature = Feature::new(crate::dependencies::ID, crate::dependencies::VERSION);
pub const EVENTS: Feature = Feature::new("host.http.sse", 1);
pub const WEBSOCKET: Feature = Feature::new("host.http.websocket", 1);
pub const WRITES: Feature = Feature::new("host.http.write", 1);
pub const COOKIES: Feature = Feature::new("host.http.cookies", 1);
pub const BEARER: Feature = Feature::new("host.http.bearer", 1);

/// Return stable codes without a URL, response body or account information.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Network,
    Authentication,
    Verification,
    RateLimited,
    Removed,
    Unavailable,
    Subscription,
    Region,
    Stale,
    InvalidResponse,
    Expired,
    Unsupported,
    Permission,
}

impl Failure {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Network => "source.network",
            Self::Authentication => "source.authentication",
            Self::Verification => "source.verification",
            Self::RateLimited => "source.rate_limited",
            Self::Removed => "source.removed",
            Self::Unavailable => "source.unavailable",
            Self::Subscription => "source.subscription",
            Self::Region => "source.region",
            Self::Stale => "source.stale",
            Self::InvalidResponse => "source.invalid_response",
            Self::Expired => "source.expired",
            Self::Unsupported => "source.unsupported",
            Self::Permission => "source.permission",
        }
    }
}

impl From<Failure> for String {
    fn from(value: Failure) -> Self {
        value.code().to_owned()
    }
}

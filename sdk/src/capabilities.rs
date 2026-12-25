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

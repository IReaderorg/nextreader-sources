//! Optional public device-authorization configuration. Declare source.accounts
//! v1 alongside host.http v2 and host.http.bearer v1. The host owns consent,
//! endpoint requests and credentials. This callback always runs offline.
use crate::{ExtendedSource, capabilities::Failure};
use serde::{Deserialize, Serialize};

pub const ID: &str = "source.accounts";
pub const VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceAccount {
    /// One exact canonical HTTPS origin from the source manifest.
    pub origin: String,
    /// Public client identifier only. Never include a client secret or token.
    pub client_id: String,
    /// Absolute same-origin HTTPS paths, without a query or fragment.
    pub device_endpoint: String,
    pub token_endpoint: String,
    /// Up to 16 distinct short scope names. Request the minimum needed.
    #[serde(default)]
    pub scopes: Vec<String>,
}

pub(crate) fn dispatch<S: ExtendedSource>(input: &[u8]) -> Result<Vec<u8>, Failure> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        op: String,
        version: u32,
    }
    #[derive(Serialize)]
    struct Reply {
        kind: &'static str,
        version: u32,
        accounts: Vec<DeviceAccount>,
    }
    let request: Request = serde_json::from_slice(input).map_err(|_| Failure::InvalidResponse)?;
    let source = S::default();
    let capabilities = source.capabilities();
    if request.op != "accounts" || request.version != VERSION
        || ![(ID, VERSION), ("host.http", 2), ("host.http.bearer", 1)].iter().all(|(id, version)| {
            capabilities.iter().any(|entry| entry.id == *id && entry.version == *version)
        })
    {
        return Err(Failure::Unsupported);
    }
    let accounts = source.accounts()?;
    if !(1..=8).contains(&accounts.len()) {
        return Err(Failure::InvalidResponse);
    }
    serde_json::to_vec(&Reply { kind: "accounts", version: VERSION, accounts })
        .map_err(|_| Failure::InvalidResponse)
}

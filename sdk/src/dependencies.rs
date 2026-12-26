//! Declare capabilities::DEPENDENCIES.required() on each dependent source.
//! The host reads this list offline before installation. It decides which
//! packages meet the constraints and reviews their permissions separately.
use crate::{
    ExtendedSource,
    capabilities::{DEPENDENCIES, Failure},
};
use serde::{Deserialize, Serialize};

pub const ID: &str = "source.dependencies";
pub const VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    /// Exact package ID. Omit the current source and any case variants.
    pub id: String,
    /// Inclusive, starting at 1.
    pub min_version: u32,
    /// Inclusive. Omit to permit any later version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_version: Option<u32>,
    /// Optional pin to a single module, in lowercase hexadecimal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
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
        requirements: Vec<Requirement>,
    }
    let request: Request = serde_json::from_slice(input).map_err(|_| Failure::InvalidResponse)?;
    let source = S::default();
    if request.op != "dependencies" || request.version != VERSION
        || !source.capabilities().iter().any(|entry| entry.required && DEPENDENCIES.matches(entry))
    {
        return Err(Failure::Unsupported);
    }
    let requirements = source.dependencies()?;
    if !(1..=16).contains(&requirements.len()) {
        return Err(Failure::InvalidResponse);
    }
    serde_json::to_vec(&Reply { kind: "dependencies", version: VERSION, requirements })
        .map_err(|_| Failure::InvalidResponse)
}

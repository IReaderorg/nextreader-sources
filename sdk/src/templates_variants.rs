//! An opt-in package with one ABI 1 entrypoint. Export with
//! export_source!(MyPackage, dispatch_variants). Each source is a regular
//! independently configured Source type, with its own immutable manifest ID.
use super::{INVALID, LIMIT};
use crate::protocol::{SourceManifest, SourceResponse};
use crate::{ExtendedSource, Source, dispatch, dispatch_extended};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub trait Variants {
    fn variants() -> Vec<Variant>;
}

pub struct Variant {
    manifest: SourceManifest,
    call: fn(&[u8]) -> Vec<u8>,
}

impl Variant {
    pub fn source<S: Source>() -> Self {
        Self { manifest: S::default().manifest(), call: dispatch::<S> }
    }

    pub fn extended<S: ExtendedSource>() -> Self {
        Self { manifest: S::default().manifest(), call: dispatch_extended::<S> }
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Variants { version: u32 },
    Variant { version: u32, source_id: String, request: Value },
}

#[derive(Serialize)]
struct Directory<'a> {
    kind: &'static str,
    version: u32,
    sources: Vec<&'a SourceManifest>,
}

fn route<B: Variants>(raw: &[u8]) -> Result<Vec<u8>, &'static str> {
    if raw.len() > 8 * 1024 * 1024 {
        return Err(LIMIT);
    }
    let command = serde_json::from_slice::<Command>(raw).map_err(|_| "source.unsupported")?;
    let mut variants = B::variants();
    if !(1..=32).contains(&variants.len()) {
        return Err(LIMIT);
    }
    let mut ids = std::collections::BTreeSet::new();
    for variant in &variants {
        let manifest = &variant.manifest;
        if manifest.id.len() > 120 || !manifest.id.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !manifest.id.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || !ids.insert(manifest.id.to_ascii_lowercase())
            || manifest.name.trim().is_empty() || manifest.lang.trim().is_empty()
            || manifest.version == 0
        {
            return Err(INVALID);
        }
    }
    match command {
        Command::Variants { version: 1 } => {
            variants.sort_unstable_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
            let directory = Directory {
                kind: "variants",
                version: 1,
                sources: variants.iter().map(|v| &v.manifest).collect(),
            };
            let encoded = serde_json::to_vec(&directory).map_err(|_| INVALID)?;
            if encoded.len() > 64 * 1024 {
                return Err(LIMIT);
            }
            Ok(encoded)
        }
        Command::Variant { version: 1, source_id, request } => {
            let variant = variants.iter().find(|row| row.manifest.id == source_id)
                .ok_or("source.removed")?;
            let op = request.get("op").and_then(Value::as_str).ok_or(INVALID)?;
            if matches!(op, "variant" | "variants") {
                return Err(INVALID);
            }
            let result = (variant.call)(&serde_json::to_vec(&request).map_err(|_| INVALID)?);
            if op == "manifest" {
                let Ok(SourceResponse::Manifest { manifest }) = serde_json::from_slice(&result) else {
                    return Err(INVALID);
                };
                if manifest != variant.manifest {
                    return Err(INVALID);
                }
            }
            Ok(result)
        }
        _ => Err("source.unsupported"),
    }
}

pub fn dispatch_variants<B: Variants>(input: &[u8]) -> Vec<u8> {
    route::<B>(input).unwrap_or_else(|code| {
        format!(r#"{{"kind":"error","message":"{code}"}}"#).into_bytes()
    })
}

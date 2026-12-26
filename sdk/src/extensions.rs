use crate::{
    Source, capabilities::{Capability, Failure}, content, dispatch, media, page,
    protocol::{BookDetails, ChapterPage, HostHttpResponse, SourceManifest, SourceResponse},
};
use serde::{Deserialize, Serialize};

/// Opt into additional operations with export_extended_source!. All v1 methods
/// remain available unchanged. Omitted declarations do not enable callbacks.
pub trait ExtendedSource: Source {
    /// An absent declaration keeps ordinary ABI 1 dispatch unchanged.
    fn capabilities(&self) -> Vec<Capability> {
        Vec::new()
    }

    /// Requires an explicit source.content declaration. The host can request
    /// a bounded page, one part, or one deferred asset in that part.
    fn content(&self, _request: &content::Request) -> Result<content::Page, Failure> {
        Err(Failure::Unsupported)
    }

    /// Called only on selection when source.resolve and source.content are
    /// negotiated. Use the same keys and descriptor types as offline content.
    fn resolve(&self, request: &content::Request) -> Result<content::Page, Failure> {
        self.content(request)
    }

    /// Optional chapter upserts, negotiated separately from ordinary listings.
    fn updates(
        &self,
        _request: &crate::updates::Request,
    ) -> Result<crate::updates::Response, Failure> {
        Err(Failure::Unsupported)
    }

    /// Optional source.discovery schema and explicit interactive requests.
    fn discovery(
        &self,
        _request: &crate::discovery::Request,
    ) -> Result<crate::discovery::Response, Failure> {
        Err(Failure::Unsupported)
    }

    /// One to sixteen distinct offline requirements, only for sources
    /// declaring capabilities::DEPENDENCIES.required().
    fn dependencies(&self) -> Result<Vec<crate::dependencies::Requirement>, Failure> {
        Err(Failure::Unsupported)
    }

    /// Optional public device clients. The host never supplies account data.
    fn accounts(&self) -> Result<Vec<crate::accounts::DeviceAccount>, Failure> {
        Err(Failure::Unsupported)
    }

    /// Optional versioned controls. Account credentials stay in the host.
    fn preferences(&self) -> Result<crate::preferences::Schema, Failure> {
        Err(Failure::Unsupported)
    }

    fn media_advertisement(&self) -> Option<media::Advertisement> {
        None
    }

    fn media(&self, _request: &media::Request) -> Result<Vec<media::Item>, String> {
        Err("media.unsupported".into())
    }

    fn page_actions(&self) -> Vec<page::Action> {
        Vec::new()
    }

    fn page_details(
        &self,
        _book_key: &str,
        _response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        Err("page.unsupported".into())
    }

    fn page_chapters(
        &self,
        _book_key: &str,
        _response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        Err("page.unsupported".into())
    }
}

fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value)
        .unwrap_or_else(|_| br#"{"kind":"error","message":"source.encode"}"#.to_vec())
}

fn error(code: &str) -> Vec<u8> {
    encode(&SourceResponse::Error {
        message: code.into(),
    })
}

fn encode_manifest(
    manifest: SourceManifest,
    media: Option<media::Advertisement>,
    actions: Vec<page::Action>,
    capabilities: Vec<Capability>,
) -> Vec<u8> {
    #[derive(Serialize)]
    struct Extensions {
        #[serde(skip_serializing_if = "Vec::is_empty")]
        capabilities: Vec<Capability>,
        #[serde(skip_serializing_if = "Option::is_none")]
        media: Option<media::Advertisement>,
        #[serde(skip_serializing_if = "Option::is_none")]
        page: Option<page::Advertisement>,
    }
    #[derive(Serialize)]
    struct Manifest {
        kind: &'static str,
        manifest: SourceManifest,
        extensions: Extensions,
    }
    if capabilities.iter().any(|entry| entry.id == crate::dependencies::ID && !entry.required) {
        return error("source.incompatible");
    }
    // Older ABI 1 readers ignore unknown manifest fields. Refuse to
    // advertise a required feature when they cannot enforce negotiation.
    // A guest with only optional features retains normal legacy dispatch.
    #[cfg(target_arch = "wasm32")]
    if capabilities.iter().any(|entry| entry.required) && !crate::host::contract(None, None) {
        return error("source.incompatible");
    }
    if media.is_none() && actions.is_empty() && capabilities.is_empty() {
        return encode(&SourceResponse::Manifest { manifest });
    }
    let page = (!actions.is_empty()).then_some(page::Advertisement {
        version: page::VERSION,
        actions,
    });
    encode(&Manifest {
        kind: "manifest",
        manifest,
        extensions: Extensions { media, page, capabilities },
    })
}

/// IReader IDs are lookup hints only. These values never identify a chapter,
/// authorize an origin or imply consent to a migration.
fn aliases(input: &[u8], ids: &[i64]) -> Option<Vec<u8>> {
    #[derive(Deserialize)]
    struct Request<'a> {
        op: &'a str,
        version: Option<u32>,
    }
    #[derive(Serialize)]
    struct Reply<'a> {
        kind: &'static str,
        version: u32,
        ids: &'a [i64],
    }
    let req: Request<'_> = serde_json::from_slice(input).ok()?;
    if req.op != "ireader" { return None; }
    Some(if req.version == Some(1) {
        encode(&Reply { kind: "ireader", version: 1, ids })
    } else {
        error("source.unsupported")
    })
}

#[doc(hidden)]
pub fn dispatch_ireader<S: Source>(input: &[u8], ids: &[i64]) -> Vec<u8> {
    if let Some(reply) = aliases(input, ids) { return reply; }
    if matches!(serde_json::from_slice(input), Ok(crate::protocol::SourceRequest::Manifest)) {
        return encode_manifest(
            S::default().manifest(), None, Vec::new(), vec![crate::capabilities::IREADER.optional()],
        );
    }
    dispatch::<S>(input)
}

#[doc(hidden)]
pub fn dispatch_extended_ireader<S: ExtendedSource>(input: &[u8], ids: &[i64]) -> Vec<u8> {
    if let Some(reply) = aliases(input, ids) { return reply; }
    dispatch_with::<S>(input, true)
}

/// Negotiated extensions share ABI 1. The host is the authority for grants,
/// input/output bounds, cancellation and validation of returned descriptors.
pub fn dispatch_extended<S: ExtendedSource>(input: &[u8]) -> Vec<u8> {
    dispatch_with::<S>(input, false)
}

fn dispatch_with<S: ExtendedSource>(input: &[u8], ireader: bool) -> Vec<u8> {
    #[derive(Deserialize)]
    struct Header<'a> {
        op: &'a str,
    }
    let Ok(header) = serde_json::from_slice::<Header<'_>>(input) else {
        return error("source.invalid");
    };
    match header.op {
        "manifest" => {
            let source = S::default();
            let mut capabilities = source.capabilities();
            if ireader { capabilities.push(crate::capabilities::IREADER.optional()); }
            encode_manifest(
                source.manifest(),
                source.media_advertisement(),
                source.page_actions(),
                capabilities,
            )
        }
        "updates" => crate::updates::dispatch::<S>(input)
            .unwrap_or_else(|issue| error(issue.code())),
        "discovery" => crate::discovery::dispatch::<S>(input)
            .unwrap_or_else(|issue| error(issue.code())),
        "dependencies" => crate::dependencies::dispatch::<S>(input)
            .unwrap_or_else(|issue| error(issue.code())),
        "accounts" => crate::accounts::dispatch::<S>(input)
            .unwrap_or_else(|issue| error(issue.code())),
        "preferences" => {
            use crate::preferences::{ID, VERSION, Schema};
            #[derive(Deserialize)]
            struct Input { version: u32 }
            #[derive(Serialize)]
            struct Output { kind: &'static str, version: u32, schema: Schema }
            let source = S::default();
            if !serde_json::from_slice::<Input>(input).is_ok_and(|c| c.version == VERSION)
                || !source.capabilities().iter().any(|entry| entry.id == ID && entry.version == VERSION)
            {
                return error(Failure::Unsupported.code());
            }
            match source.preferences() {
                Ok(schema) => encode(&Output { kind: "preferences", version: VERSION, schema }),
                Err(issue) => error(issue.code()),
            }
        }
        "content" | "resolve" => {
            #[derive(Deserialize)]
            struct Command {
                version: u32,
                #[serde(flatten)]
                request: content::Request,
            }
            #[derive(Serialize)]
            struct Reply {
                kind: &'static str,
                version: u32,
                work: content::Work,
                #[serde(skip_serializing_if = "Option::is_none")]
                next_cursor: Option<String>,
            }
            let source = S::default();
            let Ok(command) = serde_json::from_slice::<Command>(input) else {
                return error(Failure::InvalidResponse.code());
            };
            let resolving = header.op == "resolve";
            let capabilities = source.capabilities();
            let declares = |id: &str| capabilities.iter().any(|entry| {
                entry.id == id && entry.version == content::VERSION
            });
            if command.version != content::VERSION || !declares(content::ID)
                || (resolving && (!declares(content::RESOLVE_ID)
                    || (command.request.asset_key.is_none()
                        && !declares(content::EXTRACTOR_ID)
                        && !declares(content::ILLUSTRATED_ID))))
            {
                return error(Failure::Unsupported.code());
            }
            let page = if resolving {
                source.resolve(&command.request)
            } else {
                source.content(&command.request)
            };
            match page {
                Ok(page) => encode(&Reply {
                    kind: "content",
                    version: content::VERSION,
                    work: page.work,
                    next_cursor: page.next_cursor,
                }),
                Err(issue) => error(issue.code()),
            }
        }
        "media" => {
            let source = S::default();
            let Some(ad) = source.media_advertisement() else {
                return error("media.unsupported");
            };
            let Ok(command) = serde_json::from_slice::<media::Command>(input) else {
                return error("media.invalid");
            };
            if command.version != media::VERSION
                || ad.version != media::VERSION
                || !ad.kinds.contains(&command.request.media_kind)
            {
                return error("media.unsupported");
            }
            match source.media(&command.request) {
                Ok(items) => encode(&media::Response {
                    kind: media::Operation::Media,
                    version: media::VERSION,
                    work_key: command.request.work_key,
                    media_kind: command.request.media_kind,
                    items,
                }),
                Err(_) => error("media.invalid"),
            }
        }
        "page" => {
            let source = S::default();
            let actions = source.page_actions();
            if actions.is_empty() {
                return error("page.unsupported");
            }
            let Ok(command) = serde_json::from_slice::<page::Command>(input) else {
                return error("page.invalid");
            };
            if command.version != page::VERSION || !actions.contains(&command.action) {
                return error("page.unsupported");
            }
            let key = command.book_key.clone();
            let action = command.action;
            let response = command.into_response();
            let result = match action {
                page::Action::BookDetails => source
                    .page_details(&key, &response)
                    .map(|details| SourceResponse::BookDetails { details }),
                page::Action::Chapters => source
                    .page_chapters(&key, &response)
                    .map(|page| SourceResponse::ChapterPage { page }),
            };
            match result {
                Ok(reply) => encode(&reply),
                Err(_) => error("page.invalid"),
            }
        }
        _ => dispatch::<S>(input),
    }
}

#[cfg(test)]
#[path = "extensions_test.rs"]
mod tests;

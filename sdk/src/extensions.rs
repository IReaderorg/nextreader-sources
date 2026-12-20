use crate::{
    Source, dispatch, media, page,
    protocol::{BookDetails, ChapterPage, HostHttpResponse, SourceManifest, SourceResponse},
};
use serde::{Deserialize, Serialize};

/// Opt into additional operations with export_extended_source!. All v1 methods
/// remain available unchanged. Omitted declarations do not enable callbacks.
pub trait ExtendedSource: Source {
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
) -> Vec<u8> {
    #[derive(Serialize)]
    struct Extensions {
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
    if media.is_none() && actions.is_empty() {
        return encode(&SourceResponse::Manifest { manifest });
    }
    let page = (!actions.is_empty()).then_some(page::Advertisement {
        version: page::VERSION,
        actions,
    });
    encode(&Manifest {
        kind: "manifest",
        manifest,
        extensions: Extensions { media, page },
    })
}

/// Negotiated extensions share ABI 1. The host is the authority for grants,
/// input/output bounds, cancellation and validation of returned descriptors.
pub fn dispatch_extended<S: ExtendedSource>(input: &[u8]) -> Vec<u8> {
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
            encode_manifest(
                source.manifest(),
                source.media_advertisement(),
                source.page_actions(),
            )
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

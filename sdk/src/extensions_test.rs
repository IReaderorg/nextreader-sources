use super::*;
use crate::{
    page::{Action, Command, Operation},
    protocol::{ABI_VERSION, HostHttpResponse},
};
use serde_json::json;

fn actions() -> Vec<Action> {
    vec![Action::BookDetails, Action::Chapters]
}

#[test]
fn additive_fields_leave_v1_manifest_readable() {
    let manifest = SourceManifest {
        id: "org.nextreader.en.freewebnovel".into(),
        name: "FreeWebNovel".into(),
        lang: "en".into(),
        version: 1,
        base_urls: vec!["https://example.test".into()],
        nsfw: false,
        supports_latest: true,
        description: String::new(),
    };
    let original = SourceResponse::Manifest {
        manifest: manifest.clone(),
    };
    let raw = encode_manifest(manifest.clone(), None, vec![]);
    assert_eq!(raw, serde_json::to_vec(&original).expect("v1"));
    let ad = media::Advertisement {
        version: 1,
        kinds: vec!["novel".into(), "manga".into()],
        capabilities: vec!["text".into(), "images".into()],
        required: false,
    };
    let ext = encode_manifest(manifest, Some(ad), actions());
    assert_eq!(
        serde_json::from_slice::<SourceResponse>(&ext).expect("legacy reader"),
        original
    );
    let response: serde_json::Value = serde_json::from_slice(&ext).expect("new reader");
    assert_eq!(
        response["extensions"]["media"]["kinds"],
        json!(["novel", "manga"])
    );
    assert_eq!(
        response["extensions"]["page"],
        json!({"version":1,"actions":["book_details","chapters"]})
    );
    assert_eq!(ABI_VERSION, 1);
}

#[test]
fn page_input_preserves_only_the_authorized_document() {
    let raw = br#"{"op":"page","version":1,"action":"book_details","book_key":"abc","url":"https://example.test/title","html":"<article>one</article>"}"#;
    let command: Command = serde_json::from_slice(raw).expect("supplied document");
    assert_eq!(command.action, Action::BookDetails);
    let page: HostHttpResponse = command.into_response();
    assert_eq!(page.status, 200);
    assert_eq!(page.final_url, "https://example.test/title");
    assert_eq!(page.body, "<article>one</article>");
    assert!(page.headers.is_empty());
    let mut untrusted: serde_json::Value = serde_json::from_slice(raw).expect("data");
    untrusted["headers"] = json!({"secret":"not accepted"});
    assert!(serde_json::from_value::<Command>(untrusted).is_err());
    let command = Command {
        op: Operation::Page,
        version: page::VERSION,
        action: Action::Chapters,
        book_key: "abc".into(),
        url: "https://example.test/title".into(),
        html: "body".into(),
    };
    assert!(!format!("{command:?}").contains("example.test"));
    assert!(!format!("{command:?}").contains("body"));
}

#[test]
fn media_command_has_stable_wire_names_and_private_links_stay_out_of_debug() {
    let input = br#"{"op":"media","version":1,"work_key":"abc","media_kind":"movie"}"#;
    let command: media::Command = serde_json::from_slice(input).expect("media");
    let reply = media::Response {
        kind: media::Operation::Media,
        version: 1,
        work_key: command.request.work_key,
        media_kind: command.request.media_kind,
        items: vec![media::Item {
            key: "item".into(),
            title: "Private title".into(),
            episode: None,
            season: None,
            direction: None,
            parts: vec![media::Part::Video {
                key: "part".into(),
                choices: vec![media::VideoChoice {
                    quality: "720p".into(),
                    url: "https://example.test/path?private".into(),
                    expires_at: None,
                    subtitles: vec![],
                }],
            }],
        }],
    };
    let v = serde_json::to_value(&reply).expect("media");
    assert_eq!(v["kind"], "media");
    assert_eq!(v["items"][0]["parts"][0]["kind"], "video");
    assert_eq!(v["work_key"], "abc");
    assert!(!format!("{reply:?}").to_lowercase().contains("private"));
}

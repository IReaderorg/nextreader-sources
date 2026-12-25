//! Pure host helpers. No parser, image codec, archive or regex implementation
//! is linked into the source. These operations do not approve any origins.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

pub fn run<T: DeserializeOwned>(name: &str, input: &impl Serialize) -> Result<T, String> {
    #[derive(Serialize)]
    struct Envelope<'a, I> {
        op: &'static str,
        version: u32,
        name: &'a str,
        input: &'a I,
    }
    super::exchange(&Envelope { op: "utility", version: 1, name, input })
}

pub fn json_path(text: &str, path: &str) -> Result<Vec<Value>, String> {
    run("json_path", &json!({ "text": text, "path": path }))
}

pub fn xpath(text: &str, path: &str) -> Result<Vec<String>, String> {
    run("xpath", &json!({ "text": text, "path": path }))
}

pub fn captures(text: &str, pattern: &str, group: u32) -> Result<Vec<String>, String> {
    run("regex", &json!({ "text": text, "pattern": pattern, "group": group }))
}

pub fn join(base: &str, reference: &str) -> Result<String, String> {
    run("url", &json!({ "base": base, "reference": reference }))
}

pub fn query(base: &str, key: &str, value: &str) -> Result<String, String> {
    run("query", &json!({ "base": base, "key": key, "value": value }))
}

pub fn cleanup(text: &str) -> Result<String, String> {
    run("cleanup", &json!({ "text": text }))
}

pub fn entities(text: &str) -> Result<String, String> {
    run("entities", &json!({ "text": text }))
}

pub fn date(text: &str) -> Result<i64, String> {
    run("date", &json!({ "text": text }))
}

pub fn number(text: &str, decimal: char) -> Result<f64, String> {
    run("number", &json!({ "text": text, "decimal": decimal }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    pub offset: u64,
    pub has_more: bool,
}

pub fn pagination(page: u32, size: u32, total: u32) -> Result<Pagination, String> {
    run("pagination", &json!({ "page": page, "size": size, "total": total }))
}

pub fn decode(bytes: &[u8], encoding: &str) -> Result<String, String> {
    #[derive(Serialize)]
    struct Input<'a> { bytes: &'a [u8], encoding: &'a str }
    run("decode", &Input { bytes, encoding })
}

#[derive(Deserialize)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

pub fn image(bytes: &[u8], width: u32, height: u32, rotate: u16) -> Result<Image, String> {
    #[derive(Serialize)]
    struct Input<'a> { bytes: &'a [u8], width: u32, height: u32, rotate: u16 }
    run("image", &Input { bytes, width, height, rotate })
}

#[derive(Deserialize)]
pub struct ArchiveEntry {
    pub name: String,
    pub size: u64,
}

#[derive(Serialize)]
struct Archive<'a> {
    bytes: &'a [u8],
    entry: Option<&'a str>,
}

pub fn archive_list(bytes: &[u8]) -> Result<Vec<ArchiveEntry>, String> {
    run("archive_list", &Archive { bytes, entry: None })
}

pub fn archive_entry(bytes: &[u8], entry: &str) -> Result<Vec<u8>, String> {
    run("archive_entry", &Archive { bytes, entry: Some(entry) })
}

#[derive(Deserialize)]
pub struct Playlist {
    pub format: String,
    pub live: bool,
    pub entries: Vec<PlaylistEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub kind: String,
    pub url: String,
    pub title: Option<String>,
    pub bandwidth: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub mime_type: Option<String>,
    pub codecs: Option<String>,
}

pub fn playlist(text: &str, base: &str) -> Result<Playlist, String> {
    run("playlist", &json!({ "text": text, "base": base }))
}

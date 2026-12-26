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

/// Each field selects the first matching descendant (empty selects the row)
/// and reads an attribute (empty reads text). Missing fields stay None.
/// The host rejects an oversized result instead of returning a partial page.
pub fn html_rows(
    html: &str,
    rows: &str,
    fields: &[(&str, &str)],
    limit: u32,
) -> Result<Vec<Vec<Option<String>>>, String> {
    #[derive(Serialize)]
    struct Input<'a> {
        html: &'a str,
        rows: &'a str,
        fields: &'a [(&'a str, &'a str)],
        limit: u32,
    }
    run("html_rows", &Input { html, rows, fields, limit })
}

/// Chapter upload times in milliseconds. Use a response Date header as
/// the reference for relative text. Unknown or absent dates stay None.
pub fn dates(texts: &[&str], reference: Option<&str>) -> Result<Vec<Option<i64>>, String> {
    #[derive(Serialize)]
    struct Input<'a> {
        texts: &'a [&'a str],
        reference: Option<&'a str>,
    }
    run("dates", &Input { texts, reference })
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

/// Project a selected chapter fragment into reader paragraphs and inline images.
/// Declare CHAPTER_HTML.required() if the source cannot read without it.
/// Only explicitly listed image origins are retained. Pass an empty list for
/// prose only. This pure operation never requests an image or grants access.
pub fn chapter(
    html: &str,
    base_url: &str,
    skip_selector: &str,
    image_origins: &[&str],
) -> Result<Vec<crate::protocol::ChapterPageContent>, String> {
    #[derive(Serialize)]
    struct Input<'a> {
        html: &'a str,
        base_url: &'a str,
        skip_selector: &'a str,
        image_origins: &'a [&'a str],
    }
    run("chapter_html", &Input { html, base_url, skip_selector, image_origins })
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

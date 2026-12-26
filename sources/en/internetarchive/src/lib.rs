// Adapted from IReader-extensions, sources/en/internetarchive.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://archive.org";

#[derive(Default)]
pub struct InternetArchive;

impl Site for InternetArchive {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.internetarchive".into(), name: "Internet Archive".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Internet Archive.".into(),
        })
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "gutenberg".into(), label: "Project Gutenberg".into() },
            Listing { id: "scans".into(), label: "Scanned texts".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "gutenberg" | "scans") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("gutenberg", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn details(&self, key: &str) -> Result<BookDetails, String> {
        let id = book_id(key)?;
        let result = self.metadata(id)?;
        let row = &result["metadata"];
        Ok(BookDetails {
            key: key.to_owned(), title: clean(&field(&row["title"])).ok_or(INVALID)?,
            author: clean(&field(&row["creator"])), description: plain(&field(&row["description"]))?,
            cover_url: Some(format!("{ORIGIN}/services/img/{id}")),
            status: Some("Completed".into()), genres: Vec::new(),
        })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 { return Err(UNSUPPORTED.into()); }
        let mut entry = chapter(self.file(book_id(key)?)?, "Full text".into());
        entry.number = Some(1.0);
        chapters(vec![entry], false)
    }

    fn content(&self, key: &str) -> Result<Vec<Part>, String> {
        let (id, _) = key.strip_prefix("https://archive.org/download/")
            .and_then(|path| path.split_once('/')).ok_or(DENIED)?;
        if self.file(identifier(id)?)? != key { return Err(DENIED.into()); }
        let response = self.send(&request(key, None))?;
        self.definition().check_response(key, &response)?;
        let body = response.body.trim_start_matches('\u{feff}').trim();
        if response.headers.iter().any(|(k, v)| {
            k.eq_ignore_ascii_case("content-type") && v.to_ascii_lowercase().contains("html")
        }) || body.starts_with('<') || body.contains('\0') {
            return Err(INVALID.into());
        }
        let mut lines = Vec::new();
        let mut paragraph = String::new();
        for line in body.replace("\r\n", "\n").replace('\r', "\n")
            .replace('\u{c}', "\n\n").lines()
        {
            if lines.len() > 8192 { return Err(LIMIT.into()); }
            if line.trim().is_empty() {
                if !paragraph.is_empty() { lines.push(std::mem::take(&mut paragraph)); }
            } else {
                if !paragraph.is_empty() { paragraph.push('\n'); }
                paragraph.push_str(line.trim());
            }
        }
        if !paragraph.is_empty() { lines.push(paragraph); }
        paragraphs(lines)
    }
}

impl InternetArchive {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let gutenberg = "collection:gutenberg AND format:\"Text\"";
        let scans = "format:\"DjVuTXT\"";
        let filter = if query.is_empty() {
            (if id == "scans" { scans } else { gutenberg }).to_owned()
        } else {
            let escaped = query.replace('\\', "\\\\").replace('"', "\\\"");
            format!("(({gutenberg}) OR {scans}) AND title:\"{escaped}\"")
        };
        let query = encode(&format!("mediatype:texts AND -access-restricted-item:true AND {filter}"));
        let url = format!("{ORIGIN}/advancedsearch.php?q={query}&fl%5B%5D=identifier&fl%5B%5D=title&fl%5B%5D=creator&fl%5B%5D=description&rows=20&page={page}&sort%5B%5D=downloads%20desc&output=json");
        let value = data(self, &url)?;
        let result = &value["response"];
        let docs = array(&result["docs"])?;
        let mut list = Vec::new();
        for row in docs {
            if flag(&row["access-restricted-item"]) || flag(&row["is_dark"]) { continue; }
            let Some(title) = clean(&field(&row["title"])) else { continue };
            let Ok(id) = identifier(string(&row["identifier"])) else { continue };
            list.push(BookItem {
                key: format!("{ORIGIN}/details/{id}"), title, author: clean(&field(&row["creator"])),
                cover_url: Some(format!("{ORIGIN}/services/img/{id}")),
            });
        }
        let start = field(&result["start"]).parse::<usize>().unwrap_or(0);
        let count = field(&result["numFound"]).parse::<usize>().unwrap_or(0);
        books(list, start.saturating_add(docs.len()) < count && page < 100)
    }
}

fn identifier(value: &str) -> Result<&str, String> {
    if !value.starts_with(|c: char| c.is_ascii_alphanumeric()) { return Err(DENIED.into()); }
    slug(value)
}

fn book_id(key: &str) -> Result<&str, String> {
    identifier(key.strip_prefix("https://archive.org/details/").ok_or(DENIED)?)
}

fn field(value: &Value) -> String {
    match value {
        Value::Array(values) => values.iter().map(field).collect::<Vec<_>>().join(", "),
        Value::String(s) => s.trim().to_owned(),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        _ => String::new(),
    }
}

fn flag(value: &Value) -> bool {
    if let Some(items) = value.as_array() { return items.iter().any(flag); }
    matches!(field(value).to_ascii_lowercase().as_str(), "true" | "1" | "yes")
}

impl InternetArchive {
    fn metadata(&self, id: &str) -> Result<Value, String> {
        let response = data(self, &format!("{ORIGIN}/metadata/{id}"))?;
        let meta = &response["metadata"];
        if string(&meta["identifier"]) != id || string(&meta["mediatype"]) != "texts"
            || flag(&response["is_dark"]) || flag(&meta["access-restricted-item"])
        {
            return Err(DENIED.into());
        }
        Ok(response)
    }

    fn file(&self, id: &str) -> Result<String, String> {
        let data = self.metadata(id)?;
        let file = array(&data["files"])?.iter().filter_map(|file| {
            let name = string(&file["name"]);
            let size = field(&file["size"]).parse::<usize>().ok()?;
            let format = string(&file["format"]);
            let lower = name.to_ascii_lowercase();
            if flag(&file["private"]) || !matches!(format, "Text" | "DjVuTXT")
                || !lower.ends_with(".txt") || lower.ends_with("_meta.txt")
                || name.contains(['/', '\\']) || name.chars().any(char::is_control)
                || !(1..=12 * 1024 * 1024).contains(&size)
            {
                return None;
            }
            let priority = if lower.starts_with("pg") || lower.ends_with("-0.txt") { 0 }
                else if format == "DjVuTXT" { 2 } else if lower.ends_with("-8.txt") { 3 }
                else { 1 };
            Some((priority, name))
        }).min_by_key(|(priority, _)| *priority).ok_or(UNAVAILABLE)?;
        Ok(format!("{ORIGIN}/download/{id}/{}", encode(file.1)))
    }
}

export_extended_source!(Factory<InternetArchive>);

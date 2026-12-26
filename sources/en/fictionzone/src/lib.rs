// Adapted from IReader-extensions, sources/en/fictionzone.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://fictionzone.net";

#[derive(Default)]
pub struct FictionZone;

impl Site for FictionZone {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.fictionzone".into(), name: "Fiction Zone".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Fiction Zone.".into(),
        });
        def.cover_origins = &["https://cdn.fictionzone.net"];
        def
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "bookmarks".into(), label: "Bookmarks".into() },
            Listing { id: "latest".into(), label: "Latest".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "bookmarks" | "latest") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("bookmarks", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn details(&self, key: &str) -> Result<BookDetails, String> {
        let row = self.novel(key)?;
        let author = row["contributors"].as_array().into_iter().flatten()
            .find(|c| string(&c["role"]) == "author").and_then(|c| clean(string(&c["display_name"])));
        let genres = ["genres", "tags"].into_iter().flat_map(|k| row[k].as_array().into_iter().flatten())
            .filter_map(|item| clean(string(&item["name"]))).collect();
        Ok(BookDetails {
            key: key.to_owned(), title: clean(string(&row["title"])).ok_or(INVALID)?,
            author, genres, description: clean(string(&row["synopsis"])),
            cover_url: artwork(&self.definition(), &row),
            status: match row["status"].as_i64() {
                Some(1) => Some("Ongoing".into()),
                Some(0) => Some("Completed".into()),
                _ => None,
            },
        })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        Ok(BookDetails {
            key: key.into(), title: text(&doc, "h1")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, "img[src*='cdn.fictionzone']")?,
            description: text(&doc, ".synopsis, .summary")?,
            author: None, genres: Vec::new(), status: None,
        })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 { return Err(UNSUPPORTED.into()); }
        let id = identifier(&self.novel(key)?["id"])?;
        let result = self.api(&format!("/platform/chapter-lists?novel_id={id}"))?;
        let mut list = Vec::new();
        for row in array(&result["chapters"])? {
            let path = identifier(&row["chapter_id"])?;
            let title = clean(string(&row["title"])).ok_or(INVALID)?;
            let mut item = chapter(format!("{key}/{path}"), title);
            item.number = number(&row["chapter_number"]);
            list.push(item);
        }
        chapters(list, false)
    }

    fn content(&self, key: &str) -> Result<Vec<Part>, String> {
        // Resolve from the public key each time. Do not retain or execute an
        // API command appended to an imported chapter URL.
        let (book, chapter) = key.rsplit_once('/').ok_or(INVALID)?;
        let chapter = slug(chapter)?;
        let id = identifier(&self.novel(book)?["id"])?;
        let result = self.api(&format!("/platform/chapter-content?novel_id={id}&chapter_id={chapter}"))?;
        if result["locked"].as_bool() == Some(true) { return Err(PAID.into()); }
        paragraphs(string(&result["content"]).lines().filter_map(clean))
    }
}

impl FictionZone {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let sort = if id == "latest" { "created_at" } else { "bookmark_count" };
        let search = if query.is_empty() { String::new() } else { format!("search={}&", encode(query)) };
        let synopsis = if query.is_empty() { "" } else { "&search_in_synopsis=true" };
        let path = format!("/platform/browse?{search}page={page}&page_size=20{synopsis}&sort_by={sort}&sort_order=desc&include_genres=true");
        let result = self.api(&path)?;
        let entries = array(&result["novels"])?;
        let mut list = Vec::new();
        for row in entries {
            let path = slug(string(&row["slug"]))?;
            list.push(BookItem {
                key: format!("{ORIGIN}/novel/{path}"), title: string(&row["title"]).into(),
                author: None, cover_url: artwork(&self.definition(), row),
            });
        }
        books(list, page < 100 && entries.len() >= 20)
    }
}

fn identifier(value: &Value) -> Result<String, String> {
    if let Some(id) = value.as_u64() { return Ok(id.to_string()); }
    Ok(slug(string(value))?.to_owned())
}

fn artwork(def: &Definition<'_>, row: &Value) -> Option<String> {
    let image = clean(string(&row["image"]))?;
    let path = format!("https://cdn.fictionzone.net/insecure/rs:fill:165:250/{image}.webp");
    def.link(ORIGIN, &path, Use::Cover).ok()
}

impl FictionZone {
    fn novel(&self, key: &str) -> Result<Value, String> {
        let path = slug(key.strip_prefix("https://fictionzone.net/novel/").ok_or(DENIED)?)?;
        self.api(&format!("/platform/novel-details?slug={path}"))
    }

    fn api(&self, path: &str) -> Result<Value, String> {
        let body = json!({
            "path": path, "method": "GET", "headers": [["content-type", "application/json"]]
        }).to_string();
        let reply = fetch(self, &format!("{ORIGIN}/api/__api_party/fictionzone"),
            Some(("application/json", &body)))?;
        let mut value = parse(&reply)?;
        if !value["data"].is_object() { return Err(INVALID.into()); }
        Ok(value["data"].take())
    }
}

export_extended_source!(Factory<FictionZone>);

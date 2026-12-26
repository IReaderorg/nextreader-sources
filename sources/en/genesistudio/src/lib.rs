// Adapted from IReader-extensions, sources/en/genesistudio.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://genesistudio.com";

#[derive(Default)]
pub struct GenesisStudio;

impl Site for GenesisStudio {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.genesistudio".into(), name: "Genesis Studio".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Genesis Studio.".into(),
        });
        def.cover_origins = &["https://api.genesistudio.com"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "popular".into(), label: "Popular".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "popular") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("popular", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn details(&self, key: &str) -> Result<BookDetails, String> {
        let item = self.novel(key)?;
        let mut extension = "png";
        if let Ok(id) = slug(string(&item["cover"])) {
            let path = format!("{ORIGIN}/api/directus-file/{id}");
            match data(self, &path) {
                Ok(meta) => {
                    extension = match string(&meta["type"]) {
                        "image/gif" => "gif",
                        "image/jpeg" | "image/jpg" => "jpg",
                        "image/webp" => "webp",
                        _ => "png",
                    };
                }
                Err(err) if err == REMOVED => {}
                Err(err) => return Err(err),
            }
        }
        Ok(BookDetails {
            key: key.to_owned(), title: clean(string(&item["novel_title"])).ok_or(INVALID)?,
            author: clean(string(&item["author"])), description: clean(string(&item["synopsis"])),
            cover_url: artwork(&item, extension), genres: Vec::new(),
            status: status(string(&item["serialization"])),
        })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 { return Err(UNSUPPORTED.into()); }
        let id = identifier(&self.novel(key)?["id"])?;
        let result = data(self, &format!("{ORIGIN}/api/novels-chapter/{id}"))?;
        let mut list = Vec::new();
        for row in array(&result["data"]["chapters"])? {
            let id = identifier(&row["id"])?;
            let mut title = clean(string(&row["chapter_title"])).unwrap_or_else(|| "Chapter".into());
            if row["isUnlocked"].as_bool() == Some(false) { title.insert_str(0, "🔒 "); }
            let mut item = chapter(format!("{ORIGIN}/viewer/{id}"), title);
            item.number = number(&row["chapter_number"]);
            list.push(item);
        }
        chapters(list, false)
    }

    fn content(&self, key: &str) -> Result<Vec<Part>, String> {
        slug(key.strip_prefix("https://genesistudio.com/viewer/").ok_or(DENIED)?)?;
        // Only the public viewer document is eligible. A shell that requires
        // account state or script execution cannot be saved as a chapter.
        let doc = Node::parse(&get(self, key)?)?;
        if doc.select_first(".chapter-locked, .paywall, [data-locked=true]")?.is_some() {
            return Err(PAID.into());
        }
        let root = doc.select_first("div.chapter-content, article")?.ok_or(UNAVAILABLE)?;
        if root.select_first("p")?.is_none() { return Err(UNAVAILABLE.into()); }
        prose(&root.outer_html(), key, ORIGIN, ".ads, nav")
    }
}

impl GenesisStudio {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        if page != 1 { return books(Vec::new(), false); }
        let path = if query.is_empty() {
            let fields = encode("[\"cover\",\"novel_title\",\"abbreviation\"]");
            format!("/api/directus/novels?status=published&fields={fields}&limit=-1")
        } else {
            format!("/api/novels/search?title={}", encode(query))
        };
        let response = data(self, &format!("{ORIGIN}{path}"))?;
        let mut result = Vec::new();
        for row in array(&response)? {
            let abbr = slug(string(&row["abbreviation"]))?;
            result.push(BookItem {
                key: format!("{ORIGIN}/novels/{abbr}"), title: string(&row["novel_title"]).into(),
                author: None, cover_url: artwork(row, "png"),
            });
        }
        books(result, false)
    }
}

fn identifier(value: &Value) -> Result<String, String> {
    if let Some(id) = value.as_u64() { return Ok(id.to_string()); }
    Ok(slug(string(value))?.to_owned())
}

fn artwork(item: &Value, extension: &str) -> Option<String> {
    let id = slug(string(&item["cover"])).ok()?;
    Some(format!("https://api.genesistudio.com/storage/v1/object/public/directus/{id}.{extension}"))
}

impl GenesisStudio {
    fn novel(&self, key: &str) -> Result<Value, String> {
        let abbr = slug(key.strip_prefix("https://genesistudio.com/novels/").ok_or(DENIED)?)?;
        data(self, &format!("{ORIGIN}/api/directus/novels/by-abbreviation/{abbr}"))
    }
}

export_extended_source!(Factory<GenesisStudio>);

// Adapted from IReader-extensions, sources/en/divinedaolibrary.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://www.divinedaolibrary.com";
const API: &str = "https://www.divinedaolibrary.com/wp-json/wp/v2";

#[derive(Default)]
pub struct DivineDaoLibrary;

impl Site for DivineDaoLibrary {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.divinedaolibrary".into(), name: "Divine Dao Library".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Divine Dao Library.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), HTML_ROWS.optional()]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "all".into(), label: "All Novels".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "all") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("all", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn details(&self, key: &str) -> Result<BookDetails, String> {
        let key = canonical(key)?;
        let value = self.entry(&key, "pages")?;
        let title = plain(string(&value["title"]["rendered"]))?.ok_or(INVALID)?;
        let html = string(&value["content"]["rendered"]);
        let doc = Node::parse(html)?;
        let cover_url = cover(&self.definition(), &doc, &key, "img")?;
        let author = text(&doc, "h3")?.and_then(|s| clean(s.trim_start_matches("Author:")));
        let description = plain(string(&value["excerpt"]["rendered"]))?
            .and_then(|s| clean(s.split_once("Description").map_or(s.as_str(), |(_, summary)| summary)));
        Ok(BookDetails { key, title, author, cover_url, description, genres: Vec::new(), status: None })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 { return Err(UNSUPPORTED.into()); }
        let key = canonical(key)?;
        let value = self.entry(&key, "pages")?;
        let content = string(&value["content"]["rendered"]);
        let mut list = Vec::new();
        for row in rows(content, "li > span > a[href]", &[("", "href"), ("", "")], 10000)? {
            let Ok(url) = canonical(cell(&row, 0)) else { continue };
            let Some(title) = clean(cell(&row, 1)) else { continue };
            let mut item = chapter(url, title);
            item.number = Some((list.len() + 1) as f32);
            list.push(item);
        }
        let path = key.strip_prefix(ORIGIN).ok_or(DENIED)?.trim_matches('/');
        let categories = data(self, &format!("{API}/categories?slug={path}"))?;
        if let Some(id) = categories[0]["id"].as_u64() {
            let posts = data(self, &format!("{API}/posts?categories={id}&per_page=1"))?;
            let latest = string(&posts[0]["slug"]);
            if let Some(index) = list.iter().position(|row| row.key.rsplit('/').next() == Some(latest)) {
                list.truncate(index + 1);
            }
        }
        chapters(list, false)
    }

    fn content(&self, key: &str) -> Result<Vec<Part>, String> {
        let key = canonical(key)?;
        let post = self.entry(&key, "posts")?;
        if post["content"]["protected"].as_bool() == Some(true) { return Err(PAID.into()); }
        let mut parts = prose(string(&post["content"]["rendered"]), &key, ORIGIN, ".sharedaddy, .ads")?;
        if let Some(title) = plain(string(&post["title"]["rendered"]))? {
            parts.insert(0, Part::Text { text: title });
        }
        Ok(parts)
    }
}

impl DivineDaoLibrary {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        if page != 1 { return books(Vec::new(), false); }
        let index = get(self, &format!("{ORIGIN}/novels"))?;
        let needle = query.to_lowercase();
        let mut result = Vec::new();
        for row in rows(&index, ".entry-content ul a[href]", &[("", "href"), ("", "")], 1024)? {
            let title = cell(&row, 1);
            if !title.to_lowercase().contains(&needle) { continue; }
            let Ok(key) = canonical(cell(&row, 0)) else { continue };
            result.push(BookItem { key, title: title.into(), author: None, cover_url: None });
        }
        books(result, false)
    }
}

fn canonical(raw: &str) -> Result<String, String> {
    let url = public_key(ORIGIN, raw)?;
    let path = slug(url.strip_prefix(ORIGIN).ok_or(DENIED)?.trim_matches('/'))?;
    Ok(format!("{ORIGIN}/{path}"))
}

impl DivineDaoLibrary {
    fn entry(&self, key: &str, kind: &str) -> Result<Value, String> {
        let path = key.strip_prefix(ORIGIN).ok_or(DENIED)?.trim_matches('/');
        let mut result = data(self, &format!("{API}/{kind}?slug={path}"))?;
        if !result[0].is_object() { return Err(REMOVED.into()); }
        Ok(result[0].take())
    }
}

export_extended_source!(Factory<DivineDaoLibrary>);

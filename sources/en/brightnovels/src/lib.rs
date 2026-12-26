// Adapted from IReader-extensions, sources/en/brightnovels.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://brightnovels.com";

#[derive(Default)]
pub struct BrightNovels;

impl Site for BrightNovels {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.brightnovels".into(), name: "Bright Novels".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Bright Novels.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "series".into(), label: "Series".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "series") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("series", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn request(
        &self, _def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let key = match action {
            Operation::Details(key) | Operation::Content(key) => key,
            Operation::Chapters(key, None | Some(1)) => key,
            _ => return Err(UNSUPPORTED.into()),
        };
        Ok(request(&public_key(ORIGIN, key)?, None))
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let details = parse_book(def, &props(&response.body)?["series"])?;
        if details.key != key.trim_end_matches('/') { return Err(INVALID.into()); }
        Ok(details)
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 { return Err(UNSUPPORTED.into()); }
        let base = public_key(ORIGIN, key)?;
        let base = base.trim_end_matches('/');
        slug(base.strip_prefix("https://brightnovels.com/series/").ok_or(DENIED)?)?;
        let result = data(self, &format!("{base}/chapters/free"))?;
        let mut list = Vec::new();
        for row in array(&result["chapters"])? {
            if row["is_premium"].as_bool() == Some(true) { continue; }
            let path = slug(string(&row["slug"]))?;
            let title = clean(string(&row["name"])).or_else(|| clean(string(&row["title"])))
                .unwrap_or_else(|| format!("Chapter {path}"));
            let mut item = chapter(format!("{base}/{path}"), title);
            item.number = number(&row["number"]);
            list.push(item);
        }
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let page = props(&response.body)?;
        if page["isUnlocked"].as_bool() == Some(false)
            || page["chapter"]["is_premium"].as_bool() == Some(true)
        {
            return Err(PAID.into());
        }
        prose(string(&page["chapter"]["content"]), key, ORIGIN, "")
    }
}

impl BrightNovels {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let search = if query.is_empty() { String::new() } else { format!("&search={}", encode(query)) };
        let page_data = props(&get(self, &format!("{ORIGIN}/series?page={page}{search}"))?)?;
        let listing = &page_data["seriesList"];
        let mut result = Vec::new();
        for item in array(&listing["data"])? {
            if number(&item["chapters_count"]) == Some(0.0) { continue; }
            let book = parse_book(&self.definition(), item)?;
            result.push(BookItem {
                key: book.key, title: book.title, author: None, cover_url: book.cover_url,
            });
        }
        books(result, !string(&listing["next_page_url"]).is_empty())
    }
}

fn props(body: &str) -> Result<Value, String> {
    let doc = Node::parse(body)?;
    let mut value = parse(&attr(&doc, "#app[data-page]", "data-page")?.ok_or(INVALID)?)?;
    if !value["props"].is_object() { return Err(INVALID.into()); }
    Ok(value["props"].take())
}

fn parse_book(def: &Definition<'_>, item: &Value) -> Result<BookDetails, String> {
    let key = format!("{ORIGIN}/series/{}", slug(string(&item["slug"]))?);
    Ok(BookDetails {
        title: clean(string(&item["title"])).ok_or(INVALID)?,
        author: None,
        cover_url: def.link(&key, string(&item["cover"]["url"]), Use::Cover).ok(),
        description: plain(string(&item["description"]))?,
        status: status(string(&item["story_state"])),
        genres: item["genres"].as_array().into_iter().flatten()
            .filter_map(|row| clean(string(&row["name"]))).collect(),
        key,
    })
}

export_extended_source!(Factory<BrightNovels>);

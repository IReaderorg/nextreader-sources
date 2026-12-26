// Adapted from IReader-extensions, sources/en/fenrir.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://fenrirealm.com";

#[derive(Default)]
pub struct Fenrir;

impl Site for Fenrir {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.fenrir".into(), name: "Fenrir Realm".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Fenrir Realm.".into(),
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
            Listing { id: "popular".into(), label: "Popular".into() },
            Listing { id: "latest".into(), label: "Latest".into() },
            Listing { id: "updated".into(), label: "Updated".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "popular" | "latest" | "updated") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("popular", page, query.trim(), filters)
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
        let doc = Node::parse(&response.body)?;
        let cover_url = cover(def, &doc, key, "img.rounded-md")?.or_else(|| {
            let start = response.body.split_once(",cover:\"storage/")?.1;
            let path = start.split_once("\",cover_data_url")?.0;
            def.link(key, &format!("/storage/{path}"), Use::Cover).ok()
        });
        let meta = "div.flex-1 > div.mb-3 > span.rounded-md";
        Ok(BookDetails {
            key: key.to_owned(), title: text(&doc, "h1.my-2")?.ok_or(INVALID)?, cover_url,
            author: text(&doc, "div.flex-1 > div.mb-3 > a.inline-flex")?,
            genres: texts(&doc, "div.flex-1 > div.flex:not(.mb-3):not(.mt-5) > a")?,
            description: clean(&texts(&doc, "div.overflow-hidden.transition-all p")?.join("\n\n")),
            status: text(&doc, meta)?.as_deref().and_then(status),
        })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 { return Err(UNSUPPORTED.into()); }
        let base = public_key(ORIGIN, key)?;
        let base = base.trim_end_matches('/');
        let path = slug(base.strip_prefix("https://fenrirealm.com/series/").ok_or(DENIED)?)?;
        let response = data(self, &format!("{ORIGIN}/api/novels/chapter-list/{path}"))?;
        let mut list = Vec::new();
        for row in array(&response)? {
            let index = row["group"]["index"].as_u64();
            let chapter_no = row["number"].as_u64().ok_or(INVALID)?;
            let mut url = base.to_owned();
            if let Some(group) = clean(string(&row["group"]["slug"])) {
                url.push('/');
                url.push_str(slug(&group)?);
            }
            let mut title = String::new();
            if !row["locked"]["price"].is_null() { title.push_str("🔒 "); }
            if let Some(volume) = index { title.push_str(&format!("Vol {volume} ")); }
            let label = format!("Chapter {chapter_no}");
            title.push_str(&label);
            let suffix = string(&row["title"]);
            if !suffix.is_empty() && !suffix.eq_ignore_ascii_case(&label) {
                let suffix = suffix.split_once(" - ")
                    .filter(|(prefix, _)| prefix.eq_ignore_ascii_case(&label))
                    .map_or(suffix, |(_, rest)| rest);
                title.push_str(" - ");
                title.push_str(suffix);
            }
            let mut item = chapter(format!("{url}/chapter-{chapter_no}"), title);
            item.number = Some(chapter_no as f32);
            list.push(((index.unwrap_or_default(), chapter_no), item));
        }
        list.sort_by_key(|row| row.0);
        chapters(list.into_iter().map(|(_, item)| item).collect(), false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, "[id^='reader-area-']", ".ads, .advertisement")
    }
}

impl Fenrir {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let mut url = format!("{ORIGIN}/api/series/filter?page={page}&per_page=20&status=any&order={id}");
        if !query.is_empty() { url.push_str(&format!("&search={}", encode(query))); }
        let response = data(self, &url)?;
        let def = self.definition();
        let mut result = Vec::new();
        let entries = array(&response["data"])?;
        for item in entries {
            let path = slug(string(&item["slug"]))?;
            result.push(BookItem {
                key: format!("{ORIGIN}/series/{path}"),
                title: string(&item["title"]).into(), author: None,
                cover_url: def.link(ORIGIN, string(&item["cover"]), Use::Cover).ok(),
            });
        }
        books(result, entries.len() >= 20 && page < 100)
    }
}

export_extended_source!(Factory<Fenrir>);

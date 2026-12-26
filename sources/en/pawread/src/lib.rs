// Adapted from IReader-extensions, sources/en/pawread.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://m.pawread.com";

#[derive(Default)]
pub struct Pawread;

impl Site for Pawread {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.pawread".into(), name: "Pawread".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Pawread.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), HTML_ROWS.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "latest".into(), label: "Latest".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "latest") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("latest", page, query.trim(), filters)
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
        Ok(BookDetails {
            key: key.into(), title: text(&doc, "#comicName")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, "#Cover img")?, author: None,
            genres: Vec::new(), description: text(&doc, "#full-des")?, status: None,
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = Vec::new();
        for row in rows(&response.body, ".filtr-item .item-box",
            &[("span:first-child", ""), ("span:nth-child(2)", "onclick")], 10000)?
        {
            // Only the literal path is data. Never execute a handler or follow another origin.
            let Some(path) = cell(&row, 1).split('\'').nth(1) else { continue; };
            if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') {
                return Err(DENIED.into());
            }
            list.push(chapter(public_key(ORIGIN, path)?, cell(&row, 0).into()));
        }
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first(".chapter-locked, .paywall")?.is_some() { return Err(PAID.into()); }
        let html = doc.select(".content p")?.iter().map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl Pawread {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        if page > 20 || !query.is_empty() && page > 1 { return books(Vec::new(), false); }
        let (url, selector, link, name) = if query.is_empty() {
            (format!("{ORIGIN}/list_{page}/"), ".list-comic", "a.txtA", "a.txtA")
        } else {
            (format!("{ORIGIN}/search/?keywords={}", encode(query)), ".UpdateList .itemBox", "a", "a.title")
        };
        let html = get(self, &url)?;
        let list = cards(&self.definition(), &html, &url, selector, link, name, Some(("a img", "src")))?;
        books(list, query.is_empty() && page < 20)
    }
}

export_extended_source!(Factory<Pawread>);

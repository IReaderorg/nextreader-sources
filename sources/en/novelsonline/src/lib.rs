// Adapted from IReader-extensions, sources/en/novelsonline.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://novelsonline.org";

#[derive(Default)]
pub struct NovelsOnline;

impl Site for NovelsOnline {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelsonline".into(), name: "NovelsOnline".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from NovelsOnline.".into(),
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
        labeled_details(def, key, &Node::parse(&response.body)?)
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        chapters(links(ORIGIN, &response.body, "ul.chapter-chs > li > a[href]", false)?, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, "#contentall", "")
    }
}

impl NovelsOnline {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let (url, html) = if query.is_empty() {
            let url = format!("{ORIGIN}/top-novel/{page}");
            let html = get(self, &url)?;
            (url, html)
        } else {
            if page > 1 { return books(Vec::new(), false); }
            let url = format!("{ORIGIN}/detailed-search");
            let html = form(self, &url, &[("keyword", query), ("search", "1")])?;
            (url, html)
        };
        let list = cards(&self.definition(), &html, &url, ".top-novel-block", "h2 a", "h2", Some((".top-novel-cover img", "src")))?;
        books(list, query.is_empty() && page < 100)
    }
}

export_extended_source!(Factory<NovelsOnline>);

// Adapted from IReader-extensions, sources/en/novelsemperor.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://novelsemperor.com";

#[derive(Default)]
pub struct NovelsEmperor;

impl Site for NovelsEmperor {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelsemperor".into(), name: "NovelsEmperor".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from NovelsEmperor.".into(),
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
            key: key.into(),
            title: text(&doc, "div:nth-child(2) > div:nth-child(3) > h2")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, ".rounded-lg .relative img.object-cover")?,
            author: text(&doc, "p:nth-child(4) > span.capitalize")?,
            genres: texts(&doc, "p:nth-child(2) > span.capitalize")?,
            description: text(&doc, "#description")?,
            status: text(&doc, "p:nth-child(1) > span.capitalize")?.as_deref().and_then(status),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = Vec::new();
        for row in rows(&response.body, "#chapters-list a[href]", &[("", "href"), ("div.flex.gap-2 > span", ""), ("", "")], 10000)? {
            let title = clean(cell(&row, 1)).or_else(|| clean(cell(&row, 2)));
            if let Some(title) = title {
                list.push(chapter(public_key(ORIGIN, cell(&row, 0))?, title));
            }
        }
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, ".chap-content", ".chap-content > div, .ad, .ads")
    }
}

impl NovelsEmperor {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        if !query.is_empty() && page > 1 { return books(Vec::new(), false); }
        let url = if query.is_empty() {
            format!("{ORIGIN}/series?page={page}")
        } else {
            format!("{ORIGIN}/series?title={}&type=&status=", encode(query))
        };
        let html = get(self, &url)?;
        let list = cards(&self.definition(), &html, &url, ".rounded-lg a[href]", "", "h2", Some(("img", "src")))?;
        let more = query.is_empty() && page < 100
            && has_next(&self.definition(), &Node::parse(&html)?, &url, "a[href]", "page", page)?;
        books(list, more)
    }
}

export_extended_source!(Factory<NovelsEmperor>);

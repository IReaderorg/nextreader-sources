// Adapted from IReader-extensions, sources/en/leafstudio.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://leafstudio.site";

#[derive(Default)]
pub struct LeafStudio;

impl Site for LeafStudio {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.leafstudio".into(), name: "LeafStudio".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from LeafStudio.".into(),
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
        let doc = Node::parse(&response.body)?;
        Ok(BookDetails {
            key: key.to_owned(), title: text(&doc, "h1.title")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, "img#novel_cover")?, author: None,
            description: clean(&texts(&doc, "div.desc_div > p")?.join("\n\n")),
            genres: texts(&doc, "div#tags_div > a.novel_genre")?,
            status: text(&doc, "a#novel_status")?.as_deref().and_then(status),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = links(ORIGIN, &response.body, "a.free_chap.chap", false)?;
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first(".chapter-locked, .paywall")?.is_some() { return Err(PAID.into()); }
        let html = doc.select("article > p.chapter_content")?.iter()
            .map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl LeafStudio {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let mut url = format!("{ORIGIN}/novels");
        if page > 1 { url.push_str(&format!("/page/{page}")); }
        if !query.is_empty() {
            url.push_str(&format!("?search={}&type=&language=&status=&sort=", encode(query)));
        }
        let body = get(self, &url)?;
        let def = self.definition();
        let mut result = Vec::new();
        for row in rows(&body, "a.novel-item", &[
            ("", "href"), ("p.novel-item-title", ""), ("img.novel-item-Cover", "src"),
        ], 512)? {
            let Some(title) = clean(cell(&row, 1)) else { continue };
            result.push(BookItem {
                key: public_key(ORIGIN, cell(&row, 0))?, title, author: None,
                cover_url: def.link(&url, cell(&row, 2), Use::Cover).ok(),
            });
        }
        books(result, page < 100)
    }
}

export_extended_source!(Factory<LeafStudio>);

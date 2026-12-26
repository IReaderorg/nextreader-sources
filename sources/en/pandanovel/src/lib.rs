// Adapted from IReader-extensions, sources/en/pandanovel.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://www.panda-novel.com";

#[derive(Default)]
pub struct PandaNovel;

impl Site for PandaNovel {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.pandanovel".into(), name: "PandaNovel".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from PandaNovel.".into(),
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
            Listing { id: "all".into(), label: "All".into() },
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

    fn request(
        &self, _def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Details(key) | Operation::Content(key) => public_key(ORIGIN, key)?,
            Operation::Chapters(key, None | Some(1)) =>
                format!("{}/chapters", public_key(ORIGIN, key)?.trim_end_matches('/')),
            _ => return Err(UNSUPPORTED.into()),
        };
        Ok(request(&url, None))
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = document(&response.body)?;
        Ok(BookDetails {
            key: key.into(), title: text(&doc, ".novel-desc h1")?.ok_or(UNAVAILABLE)?,
            cover_url: cover(def, &doc, key, ".header-content > .novel-cover > i")?,
            author: text(&doc, ".icon-user + a")?, genres: texts(&doc, ".tags-list a")?,
            description: clean(&texts(&doc, "#detailsApp > div:nth-child(4) p")?.join("\n\n")),
            status: text(&doc, ".novel-attr li:last-child strong")?.as_deref().and_then(status),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        document(&response.body)?;
        let mut list = Vec::new();
        for row in rows(&response.body, ".chapter-list > ul:first-child li", &[("a", "href"), ("span", "")], 10000)? {
            if cell(&row, 0).is_empty() { continue; }
            list.push(chapter(public_key(ORIGIN, cell(&row, 0))?, cell(&row, 1).into()));
        }
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = document(&response.body)?;
        if doc.select_first(".chapter-locked, .paywall")?.is_some() { return Err(PAID.into()); }
        let html = doc.select("#novelArticle2 > p")?.iter().map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl PandaNovel {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let url = format!("{ORIGIN}/browsenovel/all/all/all/all/all/{page}");
        let html = get(self, &url)?;
        let doc = document(&html)?;
        let def = self.definition();
        let mut list = Vec::new();
        let query = query.to_lowercase();
        for row in rows(&html, ".novel-ul .novel-li", &[("a", "href"), ("i", "title"), ("i", "data-src")], 1024)? {
            let title = cell(&row, 1);
            if title.is_empty() || !title.to_lowercase().contains(&query) { continue; }
            let cover_url = clean(cell(&row, 2)).and_then(|v| def.link(&url, &v, Use::Cover).ok());
            list.push(BookItem { key: public_key(ORIGIN, cell(&row, 0))?, title: title.into(), author: None, cover_url });
        }
        let more = page < 100 && text(&doc, "#pagination > ul > li:nth-child(7) > span")?.as_deref() == Some("...");
        books(list, more)
    }
}

fn document(html: &str) -> Result<Node, String> {
    let doc = Node::parse(html)?;
    if doc.select_first("#challenge-form, #cf-challenge-running, iframe[src*='challenges.cloudflare.com']")?.is_some() {
        return Err("source.verification".into());
    }
    Ok(doc)
}

export_extended_source!(Factory<PandaNovel>);

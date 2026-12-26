// Adapted from IReader-extensions, sources/en/lightnovelreader.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://lightnovelreader.org";

#[derive(Default)]
pub struct LightNovelReader;

impl Site for LightNovelReader {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.lightnovelreader".into(), name: "LightNovelReader".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from LightNovelReader.".into(),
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
            Listing { id: "ranking".into(), label: "Ranking".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "ranking") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("ranking", page, query.trim(), filters)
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
        let right = ".novels-detail-right > ul > li";
        let state = text(&doc, &format!("{right}:nth-child(2) > .novels-detail-right-in-right"))?;
        Ok(BookDetails {
            key: key.into(), title: text(&doc, ".novel-title")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, ".novels-detail-left img")?,
            author: text(&doc, &format!("{right}:nth-child(6) > .novels-detail-right-in-right > a"))?,
            genres: texts(&doc, &format!("{right}:nth-child(3) > .novels-detail-right-in-right > a"))?,
            description: clean(&texts(&doc, "body > section:nth-child(4) > div > div > div.col-12.col-xl-9 > div > div:nth-child(5) > div p")?.join("\n\n")),
            status: state.as_deref().and_then(status),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = links(ORIGIN, &response.body, ".cm-tabs-content > ul > li a", false)?;
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, "#chapterText", ".ads, .ad")
    }
}

impl LightNovelReader {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let def = self.definition();
        if !query.is_empty() {
            if page > 1 { return books(Vec::new(), false); }
            let url = format!("{ORIGIN}/detailed-search-lnr");
            let data = parse(&form(self, &url, &[("keyword", query)])?)?;
            let mut list = Vec::new();
            for row in array(&data["results"])? {
                let Some(title) = clean(string(&row["original_title"])) else { continue };
                let key = public_key(ORIGIN, string(&row["link"]))?;
                let cover_url = clean(string(&row["image"])).and_then(|v| def.link(&url, &v, Use::Cover).ok());
                list.push(BookItem { key, title, cover_url, author: None });
            }
            return books(list, false);
        }
        let url = format!("{ORIGIN}/ranking/top-rated/{page}");
        let html = get(self, &url)?;
        let list = cards(&def, &html, &url, ".category-items.ranking-category.cm-list > ul > li",
            "a", ".category-name a", Some((".category-img img", "src")))?;
        let more = page < 100 && Node::parse(&html)?.select_first(".cm-pagination")?.is_some();
        books(list, more)
    }
}

export_extended_source!(Factory<LightNovelReader>);

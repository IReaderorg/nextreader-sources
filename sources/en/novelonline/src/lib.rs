// Adapted from IReader-extensions, sources/en/novelonline.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://novelsonline.net";
const SORTS: &[&str] = &["Top Rated", "Most Viewed"];
const CATEGORIES: &[&str] = &["None","Action","Adventure","Celebrity","Comedy","Drama","Ecchi","Fantasy","Gender Bender","Harem","Historical","Horror","Josei","Martial Arts","Mature","Mecha","Mystery","Psychological","Romance","School Life","Sci-fi","Seinen","Shotacon","Shoujo","Shoujo Ai","Shounen","Shounen Ai","Slice of Life","Sports","Supernatural","Tragedy","Wuxia","Xianxia","Xuanhuan","Yaoi","Yuri"];

#[derive(Default)]
pub struct NovelOnline;

impl Site for NovelOnline {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelonline".into(), name: "NovelOnline".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from NovelOnline.".into(),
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
            Listing { id: "top_rated".into(), label: "Top Rated".into() },
            Listing { id: "view".into(), label: "Most Viewed".into() },
        ]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![select("sort", "Sort by", SORTS), select("category", "Category", CATEGORIES)]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "top_rated" | "view") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("top_rated", page, query.trim(), filters)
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
        let mut list = links(ORIGIN, &response.body, "ul.chapter-chs > li a[href]", false)?;
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, "#contentall", "")
    }
}

impl NovelOnline {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let [sort, genre] = selections(filters, [
            ("sort", SORTS, usize::from(id == "view")), ("category", CATEGORIES, 0),
        ])?;
        let (url, selector, link, name, image) = if query.is_empty() {
            let order = ["top_rated", "view"][sort];
            (format!("{ORIGIN}/top-novel/{page}?change_type={order}"), ".top-novel-block", "h2 a", "h2", ".top-novel-cover img")
        } else {
            if page > 1 { return books(Vec::new(), false); }
            // The legacy endpoint has no query placeholder. Filter its response locally.
            (format!("{ORIGIN}/sResults.php"), "li", "a", "a", "img")
        };
        let html = get(self, &url)?;
        let def = self.definition();
        let query = query.to_lowercase();
        let mut list = Vec::new();
        for row in Node::parse(&html)?.select(selector)? {
            let Some(title) = text(&row, name)? else { continue; };
            if !title.to_lowercase().contains(&query) { continue; }
            if genre > 0 && !texts(&row, "a, .genre, .category")?.iter()
                .any(|tag| tag.eq_ignore_ascii_case(CATEGORIES[genre])) { continue; }
            let Some(href) = attr(&row, link, "href")? else { continue; };
            let Ok(key) = def.link(&url, &href, Use::Page) else { continue; };
            list.push(BookItem { key, title, author: None, cover_url: cover(&def, &row, &url, image)? });
        }
        books(list, query.is_empty() && page < 100)
    }
}

export_extended_source!(Factory<NovelOnline>);

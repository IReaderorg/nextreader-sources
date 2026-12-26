// Adapted from IReader-extensions, sources/en/novelight.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://novelight.net";
const SORTS: &[&str] = &["Popularity", "Latest Update", "Publication Date", "Title (A-Z)"];

#[derive(Default)]
pub struct Novelight;

impl Site for Novelight {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelight".into(), name: "Novelight".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Novelight.".into(),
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
            Listing { id: "popular".into(), label: "Popularity".into() },
            Listing { id: "latest".into(), label: "Latest Update".into() },
            Listing { id: "published".into(), label: "Publication Date".into() },
            Listing { id: "title".into(), label: "Title (A-Z)".into() },
        ]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![select("sort", "Sort By", SORTS)]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "popular" | "latest" | "published" | "title") { return Err(UNSUPPORTED.into()); }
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
        let mut details = BookDetails {
            key: key.into(), title: text(&doc, "h1")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, ".poster > img")?,
            description: text(&doc, "section.text-info.section > p")?,
            author: None, genres: Vec::new(), status: None,
        };
        for item in doc.select("div.mini-info > .item")? {
            match text(&item, ".sub-header")?.as_deref() {
                Some("Author") => details.author = text(&item, "div.info")?,
                Some("Genres") => details.genres = texts(&item, "div.info a")?,
                Some("Status") => {
                    if let Some(value) = text(&item, "div.info")? {
                        details.status = if value.eq_ignore_ascii_case("releasing") {
                            status("ongoing")
                        } else { status(&value).or(details.status) };
                    }
                }
                Some("Translation") if details.status.is_none() => {
                    if text(&item, "div.info")?.is_some_and(|s| s.eq_ignore_ascii_case("ongoing")) {
                        details.status = status("ongoing");
                    }
                }
                _ => {}
            }
        }
        Ok(details)
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = Vec::new();
        let mut locked = false;
        for row in rows(&response.body, "a[href*='/chapter/']", &[("", "href"), (".title", ""), (".cost", "")], 10000)? {
            if !cell(&row, 2).is_empty() { locked = true; continue; }
            let title = clean(cell(&row, 1)).unwrap_or_else(|| "Chapter".into());
            list.push(chapter(public_key(ORIGIN, cell(&row, 0))?, title));
        }
        if list.is_empty() && locked { return Err(PAID.into()); }
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first(".chapter-locked, .paywall, article .cost")?.is_some() { return Err(PAID.into()); }
        let html = doc.select("div.chapter-content p, article p")?.iter()
            .map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, ".advertisment")
    }
}

impl Novelight {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let initial = match id { "latest" => 1, "published" => 2, "title" => 3, _ => 0 };
        let [sort] = selections(filters, [("sort", SORTS, initial)])?;
        let url = if query.is_empty() {
            let order = ["popularity", "-time_updated", "-time_created", "title"][sort];
            format!("{ORIGIN}/catalog/?ordering={order}&page={page}")
        } else {
            let mut url = format!("{ORIGIN}/catalog/?search={}", encode(query));
            if page > 1 { url.push_str(&format!("&page={page}")); }
            url
        };
        let html = get(self, &url)?;
        let list = cards(&self.definition(), &html, &url, "a.item", "", "div.title", Some(("img", "src")))?;
        let more = page < 100 && Node::parse(&html)?.select_first("a.next, a[rel=next]")?.is_some();
        books(list, more)
    }
}

export_extended_source!(Factory<Novelight>);

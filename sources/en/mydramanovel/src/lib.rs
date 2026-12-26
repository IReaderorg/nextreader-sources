// Adapted from IReader-extensions, sources/en/mydramanovel.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://mydramanovel.com";

#[derive(Default)]
pub struct MyDramaNovel;

impl Site for MyDramaNovel {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.mydramanovel".into(), name: "MyDramanovel".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from MyDramanovel.".into(),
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
            Listing { id: "novels".into(), label: "Novels".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "novels") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("novels", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn request(
        &self, _def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Details(key) | Operation::Content(key) => public_key(ORIGIN, key)?,
            Operation::Chapters(key, page) => page_url(key, page.unwrap_or(1))?,
            _ => return Err(UNSUPPORTED.into()),
        };
        Ok(request(&url, None))
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let paragraphs = texts(&doc, ".tdb_category_description p")?;
        let author = paragraphs.iter().flat_map(|s| s.lines()).find_map(|line| {
            let (label, value) = line.split_once(':')?;
            if label.trim().eq_ignore_ascii_case("author") { clean(value) } else { None }
        });
        let cover_url = attr(&doc, ".td-module-thumb span[data-img-url]", "data-img-url")?
            .and_then(|v| def.link(key, &v, Use::Cover).ok());
        Ok(BookDetails {
            key: key.into(), title: text(&doc, ".tdb-title-text")?.ok_or(INVALID)?,
            cover_url, author, description: clean(&paragraphs.join("\n")),
            genres: Vec::new(), status: None,
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let root = page_url(key, 1)?;
        let page = page.unwrap_or(1);
        let mut list = links(ORIGIN, &response.body,
            ".td-big-grid-flex .entry-title a[href], .tdb_loop_2 .entry-title a[href]", false)?;
        list.retain(|ch| ch.key.starts_with(&root) && ch.key != root);
        let next = attr(&Node::parse(&response.body)?, ".page-nav a[aria-label=next-page]", "href")?;
        let more = if let Some(href) = next {
            let next = public_key(ORIGIN, &href)?;
            next.trim_end_matches('/') == page_url(key, page + 1)?.trim_end_matches('/')
        } else { false };
        chapters(list, more)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first(".post-password-form")?.is_some() { return Err(PAID.into()); }
        let html = doc.select(".tdb_single_content p, .td-post-content p")?.iter()
            .map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl MyDramaNovel {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        if page > 1 { return books(Vec::new(), false); }
        let url = format!("{ORIGIN}/novels/");
        let html = get(self, &url)?;
        let mut list = cards(&self.definition(), &html, &url, ".td-ct-wrap a.td-ct-item[href]", "", ".td-ct-item-name", None)?;
        if !query.is_empty() {
            let query = query.to_lowercase();
            list.retain(|book| book.title.to_lowercase().contains(&query));
        }
        books(list, false)
    }
}

fn page_url(key: &str, page: u32) -> Result<String, String> {
    if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
    let root = public_key(ORIGIN, key.split('?').next().unwrap_or_default())?;
    let root = root.trim_end_matches('/');
    Ok(if page == 1 { format!("{root}/") } else { format!("{root}/page/{page}/") })
}

export_extended_source!(Factory<MyDramaNovel>);

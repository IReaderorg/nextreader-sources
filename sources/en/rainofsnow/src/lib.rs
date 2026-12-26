// Adapted from IReader-extensions, sources/en/rainofsnow.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://rainofsnow.com";
const GENRES: &[&str] = &["All","Action","Adventure","Angst","Chinese","Comedy","Drama","Fantasy","Japanese","Korean","Mature","Mystery","Original Novel","Psychological","Romance","Sci-fi","Slice of Life","Supernatural","Tragedy"];
const SUFFIXES: &[&str] = &["","?n_orderby=16","?n_orderby=11","?n_orderby=776","?n_orderby=342","?n_orderby=13","?n_orderby=3","?n_orderby=7","?n_orderby=343","?n_orderby=341","?n_orderby=778","?n_orderby=12","?n_orderby=339","?n_orderby=769","?n_orderby=5","?n_orderby=14","?n_orderby=779","?n_orderby=780","?n_orderby=777"];

#[derive(Default)]
pub struct Rainofsnow;

impl Site for Rainofsnow {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.rainofsnow".into(), name: "Rainofsnow".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Rainofsnow.".into(),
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

    fn filters(&self) -> Vec<FilterDef> {
        vec![select("genre", "Genre", GENRES)]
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
        let mut author = None;
        let mut genres = Vec::new();
        let mut label = String::new();
        for node in doc.select("span, span + a")? {
            if node.outer_html().starts_with("<span") {
                label = node.text().to_ascii_lowercase();
            } else {
                if label.contains("author") { author = clean(&node.text()); }
                if label.contains("genre") {
                    if let Some(genre) = clean(&node.text()) { genres.push(genre); }
                }
                label.clear();
            }
        }
        Ok(BookDetails {
            key: key.into(), title: text(&doc, ".text h2")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, ".imagboca1 img")?, author,
            genres, description: text(&doc, "#synop")?, status: None,
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = Vec::new();
        for row in rows(&response.body, "#chapter .march1 li", &[("a", "href"), (".chapter", "")], 10000)? {
            if cell(&row, 0).is_empty() { continue; }
            list.push(chapter(public_key(ORIGIN, cell(&row, 0))?, cell(&row, 1).into()));
        }
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, ".content", ".content > h2, .comments-area, .sharedaddy")
    }
}

impl Rainofsnow {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let [genre] = selections(filters, [("genre", GENRES, 0)])?;
        let url = if query.is_empty() {
            format!("{ORIGIN}/novels/page/{page}/{}", SUFFIXES[genre])
        } else {
            if page > 1 { return books(Vec::new(), false); }
            let genre = SUFFIXES[genre].replace('?', "&");
            format!("{ORIGIN}/?s={}{genre}", encode(query))
        };
        let html = get(self, &url)?;
        let list = cards(&self.definition(), &html, &url, ".minbox", "h3 > a", "h3", Some(("img", "data-src")))?;
        let more = query.is_empty() && page < 100
            && Node::parse(&html)?.select_first("a.next, a[rel=next], .pagination a.nextpostslink")?.is_some();
        books(list, more)
    }
}

export_extended_source!(Factory<Rainofsnow>);

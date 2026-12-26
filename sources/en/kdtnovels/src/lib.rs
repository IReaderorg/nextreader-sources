// Adapted from IReader-extensions, sources/en/kdtnovels.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://kdtnovels.com";

#[derive(Default)]
pub struct KdtNovels;

impl Site for KdtNovels {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.kdtnovels".into(), name: "KDT Novels".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from KDT Novels.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), HTML_ROWS.optional(), DATES.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "views".into(), label: "Views".into() },
            Listing { id: "latest".into(), label: "Latest".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "views" | "latest") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("views", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn request(
        &self, _def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        match action {
            Operation::Details(key) | Operation::Content(key) => Ok(request(&public_key(ORIGIN, key)?, None)),
            Operation::Chapters(key, None | Some(1)) => {
                let url = public_key(ORIGIN, key)?;
                if url.contains('?') { return Err(DENIED.into()); }
                let mut req = request(&format!("{}/ajax/chapters/", url.trim_end_matches('/')), None);
                req.method = "POST".into();
                Ok(req)
            }
            _ => Err(UNSUPPORTED.into()),
        }
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        Ok(BookDetails {
            key: key.to_owned(), title: text(&doc, ".manga-title")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, "div.summary_image img")?, author: None,
            description: clean(&texts(&doc, "div.manga-excerpt p")?.join("\n\n")),
            genres: texts(&doc, "div.genres-content a")?,
            status: text(&doc, "div.manga-status span:nth-child(2)")?.as_deref().and_then(status),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        if Node::parse(&response.body)?.select_first(".load-more, .load-ajax")?.is_some() {
            return Err("page.incomplete".into());
        }
        let data = rows(&response.body, "li.free-chap:not(.locked):not(.premium)", &[
            ("a[href]", "href"), ("a[href]", ""), ("span.chapter-release-date", ""),
        ], 10000)?;
        let mut list = Vec::new();
        for row in &data {
            list.push(chapter(public_key(ORIGIN, cell(row, 0))?, cell(row, 1).into()));
        }
        if DATES.supported() && data.iter().any(|r| !cell(r, 2).is_empty()) {
            let dates = data.iter().map(|r| cell(r, 2)).map(|d| if d.len() <= 128 { d } else { "" })
                .collect::<Vec<_>>();
            let reference = response.headers.iter()
                .find_map(|(k, v)| k.eq_ignore_ascii_case("date").then_some(v.as_str()));
            for (item, date) in list.iter_mut().zip(utilities::dates(&dates, reference)?) {
                item.date_upload = date;
            }
        }
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, "div.reading-content", ".ads, .chapter-nav")
    }
}

impl KdtNovels {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let fields = if query.is_empty() {
            format!("s&post_type=wp-manga&m_orderby={id}")
        } else {
            format!("s={}&post_type=wp-manga", encode(query).replace("%20", "+"))
        };
        let url = format!("{ORIGIN}/page/{page}/?{fields}");
        let doc = Node::parse(&get(self, &url)?)?;
        let def = self.definition();
        let mut result = Vec::new();
        for row in doc.select("div.c-tabs-item__content")? {
            let Some(a) = row.select_first("div.post-title > h3 > a[href]")? else { continue };
            let key = public_key(ORIGIN, &a.attr("href").ok_or(INVALID)?)?;
            result.push(BookItem {
                key: key.trim_end_matches('/').into(), title: a.text().trim().into(), author: None,
                cover_url: cover(&def, &row, &url, "div.tab-thumb img")?,
            });
        }
        books(result, page < 100 && doc.select_first(".nav-previous")?.is_some())
    }
}

export_extended_source!(Factory<KdtNovels>);

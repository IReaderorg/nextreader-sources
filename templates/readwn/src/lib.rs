// Adapted from IReader-extensions, sources/multisrc/readwn/ReaderWnScraper.kt.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::capabilities::{CHAPTER_HTML, Capability};
use nextreader_source_sdk::host::{html::Node, utilities};
use nextreader_source_sdk::page::Action;
use nextreader_source_sdk::protocol::{
    BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterValue,
    HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
};
use nextreader_source_sdk::simple::{encode_query_component, extract_details};
use nextreader_template_simple_html::factory::{
    Browse, Definition, Factory, Operation, Site, Use, novel, page_window,
};
use std::collections::BTreeSet;

const INVALID: &str = "source.invalid_response";
const LIMIT: &str = "source.limit";
const LAST_LIST_PAGE: u32 = 998;
const CHAPTER_LIMIT: usize = 10_000;

/// The host installs each flavor independently. No variant shares another's
/// approved origins, cookies, settings or book keys.
pub trait Flavor: Default {
    const ID: &'static str;
    const NAME: &'static str;
    const BASE: &'static str;
}

#[derive(Default)]
pub struct Reader<F>(pub F);

pub type ReadWn<F> = Factory<Reader<F>>;

fn novel_path<'a>(base: &str, key: &'a str) -> Option<&'a str> {
    let path = key.strip_prefix(base)?.strip_prefix("/novel/")?.strip_suffix(".html")?;
    (!path.is_empty() && !path.contains(['/', '?', '#'])).then_some(path)
}

fn chapter_key(base: &str, key: &str) -> bool {
    novel_path(base, key).and_then(|path| path.rsplit_once('_')).is_some_and(|(book, n)| {
        !book.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
            && n.parse::<usize>().is_ok_and(|value| (1..=CHAPTER_LIMIT).contains(&value))
    })
}

fn public_get(url: impl Into<String>) -> HostHttpRequest {
    let mut request = HostHttpRequest::get(url);
    request.use_cookies = false;
    request.allow_redirects = false;
    request
}

impl<F: Flavor> Site for Reader<F> {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: F::ID.into(),
            name: F::NAME.into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![F::BASE.into()],
            supports_latest: false,
            description: format!("Reads English web novels from {}.", F::NAME),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![Listing { id: "popular".into(), label: "Trending".into() }]
    }

    fn request(
        &self,
        _def: &Definition<'_>,
        action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        match action {
            Operation::Catalog(Browse::Listing("popular"), page @ 1..=LAST_LIST_PAGE, []) => {
                Ok(public_get(format!("{}/list/all/all-onclick-{page}.html", F::BASE)))
            }
            Operation::Details(key) | Operation::Chapters(key, _)
                if novel_path(F::BASE, key).is_some() => Ok(public_get(key)),
            Operation::Content(key) if chapter_key(F::BASE, key) => Ok(public_get(key)),
            _ => Err(INVALID.into()),
        }
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        let query = query.trim();
        if page != 1 || query.is_empty() || query.len() > 1024 || !filters.is_empty() {
            return Err(INVALID.into());
        }
        let def = self.definition();
        let endpoint = format!("{}/e/search/index.php", F::BASE);
        let keyword = encode_query_component(query).replace("%20", "+");
        let mut request = HostHttpRequest::post(
            &endpoint,
            format!("show=title&tempid=1&tbname=news&keyboard={keyword}"),
        );
        request.use_cookies = false;
        request.allow_redirects = false;
        request.headers.insert(
            "content-type".into(),
            "application/x-www-form-urlencoded".into(),
        );

        // Some flavors serve results directly. Others redirect a title search
        // once to a relative results URL. Never replay the form at that target.
        let mut response = self.send(&request)?;
        let mut url = endpoint;
        if matches!(response.status, 302 | 303) {
            let location = response.headers.get("location").ok_or(INVALID)?;
            url = def.link(&url, location, Use::Page).map_err(|_| "source.permission")?;
            response = self.send(&public_get(&url))?;
        }
        def.check_response(&url, &response)?;
        self.parse_catalog(&def, Browse::Search(query), page, filters, &response)
    }

    fn parse_catalog(
        &self,
        def: &Definition<'_>,
        browse: Browse<'_>,
        page: u32,
        _filters: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let url = &response.final_url;
        let cover = match browse {
            Browse::Listing(_) => ".novel-cover > img",
            Browse::Search(_) => "img",
        };
        let mut seen = BTreeSet::new();
        let mut books = Vec::new();
        for row in doc.select("li.novel-item")? {
            let Some(title) = novel::text(&row, "h4")? else { continue };
            let Some(link) = row.select_first("a[href]")? else { continue };
            let href = link.attr("href").ok_or(INVALID)?;
            let Ok(key) = def.link(url, href.trim(), Use::Page) else { continue };
            if novel_path(F::BASE, &key).is_none() || !seen.insert(key.clone()) {
                continue;
            }
            books.push(BookItem {
                key,
                title,
                author: None,
                cover_url: novel::cover(def, &row, url, cover)?,
            });
        }
        let has_next_page = matches!(browse, Browse::Listing(_))
            && page < LAST_LIST_PAGE && !books.is_empty();
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        novel_path(F::BASE, key).ok_or(INVALID)?;
        let doc = Node::parse(&response.body)?;
        let mut details = extract_details(
            &doc,
            F::BASE,
            key,
            "h1.novel-title",
            Some("span[itemprop=author]"),
            Some(".summary"),
            None,
        )?;
        details.cover_url = novel::cover(def, &doc, key, "figure.cover > img")?;
        details.genres = doc.select("div.categories > ul > li")?.into_iter()
            .map(|node| node.text().trim().to_owned())
            .filter(|text| !text.is_empty())
            .collect();
        for node in doc.select("div.header-stats > spa, div.header-stats > span")? {
            let status = match node.text().trim().to_ascii_lowercase().as_str() {
                "ongoing" => "Ongoing",
                "completed" | "complete" => "Completed",
                "hiatus" | "on hiatus" => "Hiatus",
                "cancelled" | "canceled" => "Cancelled",
                _ => continue,
            };
            details.status = Some(status.into());
            break;
        }
        Ok(details)
    }

    fn parse_chapters(
        &self,
        _def: &Definition<'_>,
        key: &str,
        page: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        novel_path(F::BASE, key).ok_or(INVALID)?;
        let doc = Node::parse(&response.body)?;
        let count = novel::text(&doc, ".header-stats span > strong")?
            .and_then(|raw| raw.parse::<usize>().ok())
            .filter(|count| *count > 0)
            .ok_or(INVALID)?;
        if count > CHAPTER_LIMIT || key.len() > 4096 - 6 {
            return Err(LIMIT.into());
        }

        // Preserve the published one-based chapter path. Avoid expanding a
        // short count field into an unbounded allocation or guest response.
        let stem = key.strip_suffix(".html").ok_or(INVALID)?;
        let per_page = 1024 * 1024 / (key.len() + 128);
        let (window, has_next_page) = page_window(count, page.unwrap_or(1), per_page)?;
        let chapters = window.map(|index| {
            let number = index + 1;
            ChapterItem {
                key: format!("{stem}_{number}.html"),
                title: format!("Chapter {number}"),
                number: Some(number as f32),
                date_upload: None,
            }
        }).collect();
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self,
        _def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let body = doc.select_first(".chapter-content")?.ok_or(INVALID)?;
        let mut pages = utilities::chapter(
            &body.outer_html(),
            key,
            "script, style, noscript, button, ins, iframe, .titles",
            &[F::BASE],
        )?;
        if pages.is_empty() {
            return Err(INVALID.into());
        }
        if let Some(text) = novel::text(&doc, ".titles h2")? {
            pages.insert(0, ChapterPageContent::Text { text });
        }
        Ok(pages)
    }
}

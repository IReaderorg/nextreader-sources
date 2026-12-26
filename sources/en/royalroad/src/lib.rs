// Adapted from IReader-extensions, sources/en/royalroad (legacy source 49).
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::capabilities::{CHAPTER_HTML, Capability};
use nextreader_source_sdk::export_extended_source;
use nextreader_source_sdk::host::{html::Node, utilities};
use nextreader_source_sdk::page::Action;
use nextreader_source_sdk::protocol::{
    BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterValue,
    HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
};
use nextreader_source_sdk::simple::{encode_query_component, extract_details};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://www.royalroad.com";
const INVALID: &str = "source.invalid_response";
const LISTINGS: &[(&str, &str, &str)] = &[
    ("latest", "Last Update", "latest-updates"),
    ("trending", "Trending", "trending"),
    ("best_rated", "Best Rated", "best-rated"),
    ("popular", "Popular", "active-popular"),
    ("complete", "Complete", "complete"),
    ("weekly_popular", "Weekly Popular", "weekly-popular"),
    ("new_releases", "New Releases", "new-releases"),
    ("rising_stars", "Rising Stars", "rising-stars"),
    ("writathon", "Writathon", "writathon"),
];

#[derive(Default)]
pub struct RoyalRoad;

fn numeric(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

fn fiction(key: &str) -> Option<&str> {
    let path = key.strip_prefix(BASE)?.strip_prefix("/fiction/")?;
    let id = path.split(['/', '?']).next()?;
    numeric(id).then_some(id)
}

fn book(key: &str) -> bool {
    fiction(key).is_some()
        && key.split('?').next().is_some_and(|path| !path.contains("/chapter/"))
}

fn chapter(key: &str) -> bool {
    let Some(path) = key.strip_prefix(BASE).and_then(|path| path.split('?').next()) else {
        return false;
    };
    (fiction(key).is_some() || path.starts_with("/fiction/chapter/"))
        && path.split_once("/chapter/").is_some_and(|(_, tail)| {
            tail.split(['/', '?']).next().is_some_and(numeric)
        })
}

impl Site for RoyalRoad {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.royalroad".into(),
            name: "RoyalRoad".into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![BASE.into()],
            supports_latest: true,
            description: "Reads English web novels from RoyalRoad.".into(),
        });
        def.cover_origins = &["https://www.royalroadcdn.com"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn listings(&self) -> Vec<Listing> {
        LISTINGS.iter().map(|&(id, label, _)| Listing {
            id: id.into(),
            label: label.into(),
        }).collect()
    }

    fn request(
        &self,
        _def: &Definition<'_>,
        action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page @ 1..=2000, []) => match browse {
                Browse::Listing(id) => {
                    let &(_, _, path) = LISTINGS.iter().find(|r| r.0 == id).ok_or(INVALID)?;
                    format!("{BASE}/fictions/{path}?page={page}")
                }
                Browse::Search(title) if !title.trim().is_empty() && title.len() <= 1024 => {
                    let query = encode_query_component(title.trim());
                    format!("{BASE}/fictions/search?page={page}&title={query}")
                }
                _ => return Err(INVALID.into()),
            },
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if book(key) => {
                key.to_owned()
            }
            Operation::Content(key) if chapter(key) => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        Ok(request)
    }

    fn parse_catalog(
        &self,
        def: &Definition<'_>,
        _browse: Browse<'_>,
        page: u32,
        _filters: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let url = &response.final_url;
        let mut seen = BTreeSet::new();
        let mut books = Vec::new();
        for row in doc.select(".fiction-list-item")? {
            let Some(link) = row.select_first(".fiction-title a[href]")? else {
                continue;
            };
            let href = link.attr("href").ok_or(INVALID)?;
            let Ok(key) = def.link(url, href.trim(), Use::Page) else {
                continue;
            };
            let title = link.text().trim().to_owned();
            if !book(&key) || title.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            books.push(BookItem {
                key,
                title,
                author: None,
                cover_url: novel::cover(def, &row, url, "img")?,
            });
        }
        let has_next_page = !books.is_empty()
            && page < 2000
            && novel::has_next(
                def, &doc, url, ".pagination a[href], a[rel=next]", "page", page,
            )?;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        if !book(key) {
            return Err(INVALID.into());
        }
        let doc = Node::parse(&response.body)?;
        let mut details = extract_details(
            &doc, BASE, key, "h1.font-white", Some("h4.font-white"), None, None,
        )?;
        let description = doc.select(".description p")?.into_iter()
            .map(|p| p.text().trim().to_owned())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>().join("\n");
        details.description = (!description.is_empty()).then_some(description);
        details.genres = doc.select(".margin-bottom-10 span a.label")?.into_iter()
            .map(|a| a.text().trim().to_owned())
            .filter(|name| !name.is_empty()).collect();
        details.cover_url = novel::cover(def, &doc, key, ".thumbnail")?;
        Ok(details)
    }

    fn parse_chapters(
        &self,
        def: &Definition<'_>,
        key: &str,
        _page: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        if !book(key) {
            return Err(INVALID.into());
        }
        let doc = Node::parse(&response.body)?;
        if doc.select_first("#chapters .pagination a[href]")?.is_some() {
            return Err("page.incomplete".into());
        }
        let rows = doc.select("#chapters .chapter-row")?.len();
        let mut chapters = Vec::with_capacity(rows);
        // IReader's reverseChapterList=true keeps this site's original table order.
        for anchor in doc.select("#chapters .chapter-row td:first-child a[href]")? {
            let href = anchor.attr("href").ok_or(INVALID)?;
            let chapter_key = def.link(key, href.trim(), Use::Page)?;
            let title = anchor.text().trim().to_owned();
            if !chapter(&chapter_key) || title.is_empty()
                || fiction(&chapter_key).is_some_and(|id| Some(id) != fiction(key))
            {
                return Err(INVALID.into());
            }
            chapters.push(ChapterItem {
                key: chapter_key,
                title,
                number: None,
                date_upload: None,
            });
        }
        if rows == 0 || chapters.len() != rows {
            return Err("page.incomplete".into());
        }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self,
        _def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let body = doc.select_first(".chapter-content")?.ok_or(INVALID)?;
        let pages = utilities::chapter(
            &body.outer_html(),
            key,
            "script, style, noscript, button, ins, iframe",
            &[BASE],
        )?;
        if pages.is_empty() {
            return Err(INVALID.into());
        }
        Ok(pages)
    }
}

export_extended_source!(Factory<RoyalRoad>);

// Adapted from IReader-extensions, sources/en/scribblehub (legacy source 30).
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::capabilities::{CHAPTER_HTML, Capability};
use nextreader_source_sdk::export_extended_source;
use nextreader_source_sdk::host::{html::Node, utilities};
use nextreader_source_sdk::page::Action;
use nextreader_source_sdk::protocol::{
    BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterDef,
    FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
};
use nextreader_source_sdk::simple::{encode_query_component, extract_details};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://www.scribblehub.com";
const RELEASES: &str = "https://www.scribblehub.com/wp-admin/admin-ajax.php";
const INVALID: &str = "source.invalid_response";

#[derive(Default)]
pub struct ScribbleHub;

fn numeric(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

fn series(key: &str) -> Option<&str> {
    let path = key.strip_prefix(BASE)?.strip_prefix("/series/")?.split('?').next()?;
    let mut parts = path.trim_end_matches('/').split('/');
    let id = parts.next()?;
    (numeric(id) && parts.count() <= 1).then_some(id)
}

fn chapter_series(key: &str) -> Option<&str> {
    let path = key.strip_prefix(BASE)?.strip_prefix("/read/")?.split('?').next()?;
    let (book, chapter) = path.split_once("/chapter/")?;
    let id = book.split('-').next()?;
    let chapter = chapter.trim_end_matches('/');
    (!book.contains('/') && numeric(id) && numeric(chapter)).then_some(id)
}

impl Site for ScribbleHub {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.scribblehub".into(),
            name: "ScribbleHub".into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![BASE.into()],
            supports_latest: true,
            description: "Reads English web novels from ScribbleHub.".into(),
        });
        def.cover_origins = &["https://cdn.scribblehub.com"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn page_actions(&self) -> Vec<Action> {
        // The visible series page contains only a slice of the full release list.
        vec![Action::BookDetails]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![Listing::popular(), Listing::latest()]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(),
            label: "Sort by".into(),
            options: vec!["Popular".into(), "Latest".into()],
        }]
    }

    fn request(
        &self,
        _def: &Definition<'_>,
        action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let mut request = match action {
            Operation::Catalog(browse, page @ 1..=100, filters) => {
                let sort = match filters {
                    [] => None,
                    [field] if field.id == "sort" && field.value == "Popular" => Some("popular"),
                    [field] if field.id == "sort" && field.value == "Latest" => Some("latest"),
                    _ => return Err(INVALID.into()),
                };
                let url = match browse {
                    Browse::Listing(id @ ("popular" | "latest")) => match sort.unwrap_or(id) {
                        "latest" => format!("{BASE}/?pg={page}"),
                        _ => format!("{BASE}/series-ranking/?sort=1&order=4&pg={page}"),
                    },
                    // Title search takes precedence over the browse sort in IReader.
                    Browse::Search(title) if page == 1 && !title.trim().is_empty()
                        && title.len() <= 1024 =>
                    {
                        let query = encode_query_component(title.trim());
                        format!("{BASE}/?s={query}&post_type=fictionposts")
                    }
                    _ => return Err(INVALID.into()),
                };
                HostHttpRequest::get(url)
            }
            Operation::Details(key) if series(key).is_some() => HostHttpRequest::get(key),
            Operation::Content(key) if chapter_series(key).is_some() => HostHttpRequest::get(key),
            Operation::Chapters(key, None | Some(1)) => {
                let id = series(key).ok_or(INVALID)?;
                // This is a read-only form requesting all published chapter links.
                let mut form = HostHttpRequest::post(
                    RELEASES,
                    format!("action=wi_getreleases_pagination&pagenum=-1&mypostid={id}"),
                );
                form.headers.insert(
                    "content-type".into(),
                    "application/x-www-form-urlencoded".into(),
                );
                form.allow_redirects = false;
                form
            }
            _ => return Err(INVALID.into()),
        };
        request.use_cookies = false;
        Ok(request)
    }

    fn parse_catalog(
        &self,
        def: &Definition<'_>,
        browse: Browse<'_>,
        page: u32,
        _filters: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let url = &response.final_url;
        let latest = url.strip_prefix(BASE).is_some_and(|path| path.starts_with("/?pg="));
        let (cards, title_link, image) = if latest {
            ("tr.toc_w", "a.fp_title", "img")
        } else {
            ("div.search_main_box", "div.search_title > a", "div.search_img > img")
        };
        let doc = Node::parse(&response.body)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in doc.select(cards)? {
            let Some(link) = row.select_first(title_link)? else {
                continue;
            };
            let Some(href) = link.attr("href") else {
                continue;
            };
            let Ok(key) = def.link(url, href.trim(), Use::Page) else {
                continue;
            };
            let title = if latest {
                link.attr("title")
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| link.text())
            } else {
                link.text()
            };
            let title = title.trim().to_owned();
            if series(&key).is_none() || title.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            books.push(BookItem {
                key,
                title,
                author: None,
                cover_url: novel::cover(def, &row, url, image)?,
            });
        }
        let has_next_page = matches!(browse, Browse::Listing(_))
            && !books.is_empty()
            && page < 100
            && novel::has_next(def, &doc, url, "a[href*='pg=']", "pg", page)?;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        if series(key).is_none() {
            return Err(INVALID.into());
        }
        let doc = Node::parse(&response.body)?;
        let mut details = extract_details(
            &doc, BASE, key, "div.fic_title", Some("span.auth_name_fic"),
            Some("div.wi_fic_desc"), None,
        )?;
        details.cover_url = novel::cover(def, &doc, key, "div.fic_image > img")?;
        details.genres = doc.select("span.wi_fic_genre span")?.into_iter()
            .map(|node| node.text().trim().to_owned())
            .filter(|genre| !genre.is_empty()).collect();
        details.status = doc.select("span.rnd_stats")?.iter().find_map(|node| {
            match node.text().trim().to_ascii_lowercase().as_str() {
                "ongoing" => Some("Ongoing".into()),
                "completed" | "complete" => Some("Completed".into()),
                "hiatus" | "on hiatus" => Some("Hiatus".into()),
                _ => None,
            }
        });
        Ok(details)
    }

    fn parse_chapters(
        &self,
        def: &Definition<'_>,
        key: &str,
        _page: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let id = series(key).ok_or(INVALID)?;
        let doc = Node::parse(&response.body)?;
        let mut chapters = Vec::new();
        for anchor in doc.select("ol.toc_ol li a[href]")? {
            let href = anchor.attr("href").ok_or(INVALID)?;
            let chapter_key = def.link(key, href.trim(), Use::Page)?;
            let title = anchor.text().trim().to_owned();
            if chapter_series(&chapter_key) != Some(id) || title.is_empty() {
                return Err(INVALID.into());
            }
            chapters.push(ChapterItem {
                key: chapter_key,
                title,
                number: None,
                date_upload: None,
            });
        }
        if chapters.is_empty() {
            return Err(INVALID.into());
        }
        chapters.reverse();
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self,
        _def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let body = doc.select_first("div.chp_raw")?.ok_or(INVALID)?;
        let mut pages = utilities::chapter(
            &body.outer_html(),
            key,
            "script, style, noscript, button, ins, iframe, .chapter-title",
            &[BASE],
        )?;
        if pages.is_empty() {
            return Err(INVALID.into());
        }
        if let Some(title) = doc.select_first("div.chapter-title")? {
            let text = title.text().trim().to_owned();
            if !text.is_empty() {
                pages.insert(0, ChapterPageContent::Text { text });
            }
        }
        Ok(pages)
    }
}

export_extended_source!(Factory<ScribbleHub>);

// Adapted from IReader-extensions, sources/en/dreambigtl.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://www.dreambigtl.com";

#[derive(Default)]
pub struct DreamBigTl;

impl Site for DreamBigTl {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.dreambigtl".into(), name: "Dream Big Translations".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Dream Big Translations.".into(),
        });
        def.cover_origins = &["https://blogger.googleusercontent.com"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), HTML_ROWS.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "new".into(), label: "New Novels".into() },
            Listing { id: "ongoing".into(), label: "Ongoing Novels".into() },
            Listing { id: "completed".into(), label: "Completed Novels".into() },
            Listing { id: "all".into(), label: "All Novels".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "new" | "ongoing" | "completed" | "all") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("new", page, query.trim(), filters)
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
        let body = doc.select_first(".post-body")?.ok_or(INVALID)?;
        let mut paragraphs = Vec::new();
        for row in body.select("p")? {
            let Some(value) = clean(&row.text()) else { continue };
            if value.contains("Table of Contents") || value.contains("List of Chapters")
                || row.select_first("a[href]")?.is_some() { break; }
            paragraphs.push(value);
        }
        let status = if body.text().to_lowercase().contains("completed") { "Completed" } else { "Ongoing" };
        Ok(BookDetails {
            key: key.to_owned(), title: text(&doc, "h1.entry-title, article h1")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, ".post-body img, article img")?,
            author: None, genres: Vec::new(), status: Some(status.into()),
            description: clean(&paragraphs.join("\n\n")),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let doc = Node::parse(&response.body)?;
        let panels = doc.select(".chapter-panel")?;
        let mut list = Vec::new();
        for panel in &panels {
            let label = text(panel, "summary")?;
            if label.as_deref().is_none_or(|name| name == "Free Tier") {
                list.extend(links(ORIGIN, &panel.outer_html(), "ul li a[href]", false)?);
            }
        }
        if list.is_empty() && !panels.is_empty() { return Err(PAID.into()); }
        if list.is_empty() {
            let mut next = false;
            for node in doc.select(".post-body h2, .post-body span, .post-body h2 + ul, .post-body span + ul")? {
                let outer = node.outer_html();
                if next && outer.starts_with("<ul") {
                    list.extend(links(ORIGIN, &outer, "li a[href]", false)?);
                }
                next = node.text().contains("List of Chapters");
            }
        }
        if list.is_empty() {
            for a in doc.select("article .post-body p a[href]")? {
                let Some(url) = a.attr("href").and_then(|raw| public_key(ORIGIN, &raw).ok()) else { continue };
                let path = url.strip_prefix(ORIGIN).ok_or(INVALID)?;
                if path.get(1..5).is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
                    && path.ends_with(".html")
                {
                    list.push(chapter(url, a.text().trim().into()));
                }
            }
        }
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let mut parts = article(&response.body, key, ORIGIN, ".post-body", ".ads, .chapter-nav")?;
        if let Some(title) = text(&Node::parse(&response.body)?, "h1.entry-title")? {
            parts.insert(0, Part::Text { text: title });
        }
        Ok(parts)
    }
}

impl DreamBigTl {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        if page != 1 { return books(Vec::new(), false); }
        let path = if query.is_empty() {
            match id {
                "new" => "/search/label/New%20Novels",
                "ongoing" => "/search/label/Ongoing%20Novels",
                "completed" => "/search/label/Completed%20Novels",
                _ => "/p/novels.html",
            }.to_owned()
        } else { format!("/search?q={}", encode(query)) };
        let url = format!("{ORIGIN}{path}");
        let doc = Node::parse(&get(self, &url)?)?;
        let def = self.definition();
        let mut result = Vec::new();
        if path == "/p/novels.html" {
            for link in doc.select("article .post-body a[href*='-toc.html']")? {
                result.push(BookItem {
                    key: public_key(ORIGIN, &link.attr("href").ok_or(INVALID)?)?,
                    title: link.text().trim().into(), author: None, cover_url: None,
                });
            }
        } else {
            for row in doc.select(".blog-posts.index-post-wrap .blog-post.hentry.index-post")? {
                let Some(link) = row.select_first(".entry-title a[href]")? else { continue };
                let cover_url = attr(&row, ".entry-image", "data-image")?
                    .and_then(|value| def.link(&url, &value, Use::Cover).ok());
                result.push(BookItem {
                    key: public_key(ORIGIN, &link.attr("href").ok_or(INVALID)?)?,
                    title: link.text().trim().into(), author: None, cover_url,
                });
            }
        }
        books(result, false)
    }
}

export_extended_source!(Factory<DreamBigTl>);

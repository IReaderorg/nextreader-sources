// Adapted from IReader-extensions, sources/en/allnovelfull.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://novgo.net";

#[derive(Default)]
pub struct AllNovelFull;

impl Site for AllNovelFull {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.allnovelfull".into(), name: "AllNovelFull".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from AllNovelFull.".into(),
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
            Listing { id: "popular".into(), label: "Popular".into() },
            Listing { id: "latest".into(), label: "Latest".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "popular" | "latest") { return Err(UNSUPPORTED.into()); }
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
        let url = match action {
            Operation::Details(key) | Operation::Content(key) => canonical(key)?,
            Operation::Chapters(key, page) => {
                let number = page.unwrap_or(1);
                if !(1..=100).contains(&number) { return Err(LIMIT.into()); }
                let key = canonical(key.split('?').next().ok_or(INVALID)?)?;
                if number == 1 { key } else { format!("{key}?page={number}") }
            }
            _ => return Err(UNSUPPORTED.into()),
        };
        Ok(request(&url, None))
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let key = canonical(key)?;
        let doc = Node::parse(&response.body)?;
        let title = text(&doc, "div.m-desc h1.tit")?.ok_or(INVALID)?;
        let cover_url = cover(def, &doc, &key, "div.m-book1 div.pic img")?;
        Ok(BookDetails {
            key, title, cover_url, author: text(&doc, "div.right a.a1")?,
            genres: texts(&doc, "[title=Genre] + .right a")?,
            description: clean(&texts(&doc, "div.inner p")?.join("\n")),
            status: text(&doc, "[title=Status] + .right")?.as_deref().and_then(status),
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, _key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = Vec::new();
        for row in rows(&response.body, "div.m-newest2 ul.ul-list5 li a[href]",
            &[("", "href"), ("", "title"), ("", "")], 4096)?
        {
            let title = clean(cell(&row, 1)).or_else(|| clean(cell(&row, 2))).ok_or(INVALID)?;
            list.push(chapter(canonical(cell(&row, 0))?, title));
        }
        let doc = Node::parse(&response.body)?;
        let more = has_next(def, &doc, &response.final_url, "a[data-page-action=next][href]", "page", page.unwrap_or(1))?;
        chapters(list, more)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, _key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, &response.final_url, ORIGIN, "#chapter-content", ".ads")
    }
}

impl AllNovelFull {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let mut path = if query.is_empty() {
            (if id == "latest" { "/latest-release-novel" } else { "/most-popular" }).to_owned()
        } else {
            format!("/search?keyword={}", encode(query))
        };
        if page > 1 {
            let sep = if path.contains('?') { '&' } else { '?' };
            path.push_str(&format!("{sep}page={page}"));
        }
        let url = format!("{ORIGIN}{path}");
        let body = get(self, &url)?;
        let def = self.definition();
        let doc = Node::parse(&body)?;
        let mut result = Vec::new();
        for row in doc.select("div.ul-list1 div.li-row")? {
            let Some(link) = row.select_first("div.txt h3 a[href]")? else { continue };
            let title = link.attr("title").and_then(|s| clean(&s))
                .or_else(|| clean(&link.text())).ok_or(INVALID)?;
            result.push(BookItem {
                key: canonical(&link.attr("href").ok_or(INVALID)?)?, title, author: None,
                cover_url: cover(&def, &row, &url, "div.pic img")?,
            });
        }
        books(result, has_next(&def, &doc, &url, "a[href]", "page", page)?)
    }
}

fn canonical(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    for prefix in ["https://", "http://", "//"] {
        if let Some((host, path)) = raw.strip_prefix(prefix).and_then(|s| s.split_once('/')) {
            if !matches!(host.to_ascii_lowercase().as_str(),
                "allnovelfull.com" | "www.allnovelfull.com" | "novgo.net" | "www.novgo.net")
            {
                return Err(DENIED.into());
            }
            return public_key(ORIGIN, &format!("/{path}"));
        }
    }
    public_key(ORIGIN, raw)
}

export_extended_source!(Factory<AllNovelFull>);

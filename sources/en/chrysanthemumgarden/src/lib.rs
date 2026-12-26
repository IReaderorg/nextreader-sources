// Adapted from IReader-extensions, sources/en/chrysanthemumgarden.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://chrysanthemumgarden.com";

#[derive(Default)]
pub struct ChrysanthemumGarden;

impl Site for ChrysanthemumGarden {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.chrysanthemumgarden".into(), name: "Chrysanthemum Garden".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Chrysanthemum Garden.".into(),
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
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "popular") { return Err(UNSUPPORTED.into()); }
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
        let mut title = text(&doc, "h1.novel-title")?.ok_or(INVALID)?;
        if let Some(raw) = text(&doc, "h1.novel-title > span.novel-raw-title")? {
            title = title.replace(&raw, "").trim().to_owned();
        }
        let mut genres = texts(&doc, "div.series-genres > a")?;
        if genres.iter().any(|g| g.contains("Manhua")) { return Err(UNSUPPORTED.into()); }
        for value in texts(&doc, "a.series-tag")? {
            if let Some(tag) = value.split('(').next().and_then(clean) { genres.push(tag); }
        }
        let mut author = None;
        if let Some(info) = doc.select_first("div.novel-info")? {
            for line in info.outer_html().split("<br>") {
                if let Some(content) = plain(line)?
                    && let Some((_, rest)) = content.split_once("Author:")
                {
                    author = clean(rest);
                    break;
                }
            }
        }
        Ok(BookDetails {
            key: key.to_owned(), title, author, genres, status: None,
            description: clean(&texts(&doc, "div.entry-content > p")?.join("\n\n")),
            cover_url: artwork(def, &doc, key)?,
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut list = links(ORIGIN, &response.body, "div.chapter-item > a", false)?;
        for item in &mut list { item.key = canonical(&item.key)?; }
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, "div#novel-content", ".ads, .advertisement")
    }
}

impl ChrysanthemumGarden {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let mut result = Vec::new();
        if !query.is_empty() {
            if page != 1 { return books(result, false); }
            let entries = data(self, &format!("{ORIGIN}/wp-json/cg/novels"))?;
            let needle = query.to_lowercase();
            for row in array(&entries)? {
                let title = string(&row["name"]);
                if title.is_empty() || !title.to_lowercase().contains(&needle) { continue; }
                result.push(BookItem {
                    key: canonical(string(&row["link"]))?, title: title.into(), author: None, cover_url: None,
                });
            }
            return books(result, false);
        }
        let url = if page == 1 { format!("{ORIGIN}/books/") } else { format!("{ORIGIN}/books/page/{page}/") };
        let def = self.definition();
        let doc = Node::parse(&get(self, &url)?)?;
        for row in doc.select("article")? {
            if texts(&row, "div.series-genres > a")?.iter().any(|g| g.contains("Manhua")) { continue; }
            let Some(a) = row.select_first("h2.novel-title > a")? else { continue };
            let key = canonical(&a.attr("href").ok_or(INVALID)?)?;
            let cover_url = artwork(&def, &row, &key)?;
            result.push(BookItem { key, title: a.text().trim().into(), author: None, cover_url });
        }
        books(result, page < 100)
    }
}

fn canonical(raw: &str) -> Result<String, String> {
    let key = public_key(ORIGIN, raw)?;
    if key.contains('?') { return Err(INVALID.into()); }
    Ok(format!("{}/", key.trim_end_matches('/')))
}

fn artwork(def: &Definition<'_>, root: &Node, key: &str) -> Result<Option<String>, String> {
    Ok(attr(root, "div.novel-cover > img", "data-breeze")?
        .and_then(|url| def.link(key, &url, Use::Cover).ok()))
}

export_extended_source!(Factory<ChrysanthemumGarden>);

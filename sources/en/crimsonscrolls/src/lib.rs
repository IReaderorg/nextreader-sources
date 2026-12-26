// Adapted from IReader-extensions, sources/en/crimsonscrolls.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://crimsonscrolls.net";

#[derive(Default)]
pub struct CrimsonScrolls;

impl Site for CrimsonScrolls {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.crimsonscrolls".into(), name: "Crimson Scrolls".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Crimson Scrolls.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), HTML_ROWS.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails]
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
        let info = doc.select_first("#single-novel-content-wrapper")?.ok_or(INVALID)?;
        let mut genres = Vec::new();
        let mut author = None;
        for meta in info.select(".single-novel-meta")? {
            let html = meta.outer_html();
            for field in html.split("<strong").skip(1) {
                let Some((raw, value)) = field.split_once("</strong>") else { continue };
                let Some(value) = clean(value.split('<').next().unwrap_or_default()) else { continue };
                let label = raw.to_ascii_lowercase();
                if label.contains("author") { author = plain(&value)?; }
                if label.contains("genre") {
                    genres.extend(value.split(',').filter_map(clean));
                }
            }
        }
        Ok(BookDetails {
            key: key.to_owned(), title: text(&info, "h1.chapter-title")?.ok_or(INVALID)?,
            cover_url: cover(def, &info, key, ".single-novel-cover > img")?,
            description: text(&info, "#synopsis-full")?, genres, author, status: None,
        })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let page = page.unwrap_or(1);
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let html = get(self, &canonical(key, "/novel/")?)?;
        let doc = Node::parse(&html)?;
        let Some(id) = attr(&doc, "#chapter-list", "data-novel")? else {
            if page > 1 { return Err(INVALID.into()); }
            let mut list = links(ORIGIN, &html, "a[href*='/chapter/']", false)?;
            for item in &mut list { item.key = canonical(&item.key, "/chapter/")?; }
            return chapters(list, false);
        };
        let id = id.parse::<u64>().map_err(|_| INVALID)?;
        let path = format!("{ORIGIN}/wp-json/cs/v1/novels/{id}/chapters?per_page=75&order=asc&page={page}");
        let result = data(self, &path)?;
        let total = result["total_pages"].as_u64().unwrap_or(1);
        if result["page"].as_u64().is_some_and(|p| p != u64::from(page)) || total < u64::from(page) {
            return Err(INVALID.into());
        }
        let mut list = Vec::new();
        for row in array(&result["items"])? {
            let number = (page - 1) * 75 + list.len() as u32 + 1;
            let mut title = clean(string(&row["title"])).unwrap_or_else(|| format!("Chapter {number}"));
            if row["locked"].as_bool() == Some(true) { title.insert_str(0, "🔒 "); }
            let mut item = chapter(canonical(string(&row["url"]), "/chapter/")?, title);
            item.number = Some(number as f32);
            list.push(item);
        }
        chapters(list, u64::from(page) < total)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        article(&response.body, key, ORIGIN, "#chapter-display",
            "hr.cs-attrib-divider:last-of-type, div.cs-attrib:last-of-type, p.cs-chapter-attrib:last-of-type")
    }
}

impl CrimsonScrolls {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let endpoint = format!("{ORIGIN}/wp-admin/admin-ajax.php");
        let response = if query.is_empty() {
            form(self, &endpoint, &[("action", "load_novels"), ("page", &page.to_string())])?
        } else {
            if page > 1 { return books(Vec::new(), false); }
            form(self, &endpoint, &[("action", "live_novel_search"), ("query", query)])?
        };
        let value = parse(&response)?;
        let html = value["html"].as_str().ok_or(INVALID)?;
        let doc = Node::parse(html)?;
        let def = self.definition();
        let mut result = Vec::new();
        for item in doc.select("a.live-search-item, div.novel-list-card")? {
            let Some(title) = text(&item, "div.live-search-title, h3.novel-title")? else { continue };
            let href = item.attr("href").or(attr(&item, "a[href]", "href")?).ok_or(INVALID)?;
            result.push(BookItem {
                key: canonical(&href, "/novel/")?, title: title.split_whitespace().collect::<Vec<_>>().join(" "),
                author: None, cover_url: cover(&def, &item, ORIGIN, "img.live-search-cover, div.novel-cover img")?,
            });
        }
        books(result, query.is_empty() && page < 100)
    }
}

fn canonical(raw: &str, prefix: &str) -> Result<String, String> {
    let url = public_key(ORIGIN, raw)?;
    let path = url.strip_prefix(ORIGIN).and_then(|p| p.strip_prefix(prefix)).ok_or(DENIED)?;
    Ok(format!("{ORIGIN}{prefix}{}", slug(path.trim_end_matches('/'))?))
}

export_extended_source!(Factory<CrimsonScrolls>);

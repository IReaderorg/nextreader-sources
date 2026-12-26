// Adapted from IReader-extensions, sources/en/novelupdates.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://www.novelupdates.com";

#[derive(Default)]
pub struct NovelUpdates;

impl Site for NovelUpdates {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelupdates".into(), name: "NovelUpdates".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from NovelUpdates.".into(),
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
            Listing { id: "trending".into(), label: "Trending".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "trending") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("trending", page, query.trim(), filters)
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

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if !matches!(page, None | Some(1)) { return Err(UNSUPPORTED.into()); }
        let html = get(self, &public_key(ORIGIN, key)?)?;
        let doc = Node::parse(&html)?;
        if doc.select_first("li.sp_li_chp")?.is_none() {
            if let Some(id) = attr(&doc, "#mypostid", "value")? {
                if id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(INVALID.into());
                }
                let popup = form(self, &format!("{ORIGIN}/wp-admin/admin-ajax.php"), &[
                    ("action", "nd_getchapters"), ("mygrr", "0"), ("mypostid", &id),
                ])?;
                match releases(&Node::parse(&popup)?) {
                    Err(code) if code == "source.authentication" => {}
                    result => return result,
                }
            }
        }
        releases(&doc)
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let state = text(&doc, "#editstatus")?.map(|s| s.to_lowercase());
        Ok(BookDetails {
            key: key.into(), title: text(&doc, ".seriestitlenu")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, ".seriesimg > img")?,
            author: clean(&texts(&doc, "#showauthors #authtag")?.join(", ")),
            genres: texts(&doc, "#seriesgenre a")?,
            description: clean(&texts(&doc, "#editdescription p")?.join("\n\n")),
            status: state.as_deref().and_then(|s| status(if s.contains("complete") { "completed" } else { "ongoing" })),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        releases(&Node::parse(&response.body)?)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first("form#loginform, form#login")?.is_some() { return Err("source.authentication".into()); }
        if doc.select_first(".chapter-locked, .paywall")?.is_some() { return Err(PAID.into()); }
        let html = doc.select("p")?.iter().map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl NovelUpdates {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let url = if query.is_empty() {
            format!("{ORIGIN}/series-ranking/?rank=week&pg={page}")
        } else {
            format!("{ORIGIN}/page/{page}/?s={}&post_type=seriesplans", encode(query))
        };
        let html = get(self, &url)?;
        let list = cards(&self.definition(), &html, &url, "div.search_main_box_nu",
            ".search_title > a", ".search_title > a", Some(("img", "src")))?;
        let more = page < 100 && Node::parse(&html)?.select_first(".digg_pagination a.next_page")?.is_some();
        books(list, more)
    }
}

fn releases(doc: &Node) -> Result<ChapterPage, String> {
    let mut list = Vec::new();
    let mut blocked = false;
    let mut rows = doc.select("li.sp_li_chp")?;
    let popup = !rows.is_empty();
    if !popup { rows = doc.select("table#myTable tr")?; }
    for row in rows {
        let mut link = row.select_first("a.chp-release[href], a[href*='/extnu/']")?;
        if link.is_none() && popup {
            link = row.select("a[href]:not([href*='/group/'])")?.into_iter().last();
        }
        let Some(link) = link else { continue; };
        let Some(raw) = link.attr("href") else { continue; };
        // Most translator destinations are external. Neither the series
        // nor a redirect can add them to the host's approved origins.
        let Ok(key) = public_key(ORIGIN, &raw) else { blocked = true; continue; };
        let title = clean(&link.text()).or_else(|| link.attr("title").and_then(|s| clean(&s)))
            .or_else(|| clean(&row.text()));
        if let Some(title) = title { list.push(chapter(key, title)); }
    }
    if list.is_empty() {
        return Err(if blocked { DENIED } else { "source.authentication" }.into());
    }
    list.reverse();
    chapters(list, false)
}

export_extended_source!(Factory<NovelUpdates>);

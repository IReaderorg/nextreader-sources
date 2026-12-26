// Adapted from IReader-extensions, sources/en/ao3.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;
mod filters;

const ORIGIN: &str = "https://archiveofourown.org";

#[derive(Default)]
pub struct ArchiveOfOurOwn;

impl Site for ArchiveOfOurOwn {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.ao3".into(), name: "Archive Of Our Own".into(),
            lang: "en".into(), version: 1, nsfw: true,
            base_urls: vec![ORIGIN.into()],
            supports_latest: false, description: "Read novels from Archive Of Our Own.".into(),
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

    fn filters(&self) -> Vec<FilterDef> {
        filters::definitions()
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
        let url = match action {
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) => route(key, false)?,
            Operation::Content(key) => route(key, true)?,
            _ => return Err(UNSUPPORTED.into()),
        };
        Ok(request(&url, None))
    }

    fn parse_details(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = read_page(&response.body)?;
        let mut description = Vec::new();
        for (name, selector) in [
            ("Fandom", "dd.fandom.tags li a.tag"),
            ("Rating", "dd.rating.tags li a.tag"),
            ("Warning", "dd.warning.tags li a.tag"),
            ("Summary", "blockquote.userstuff"),
            ("Relationships", "dd.relationship.tags li a.tag"),
            ("Characters", "dd.character.tags li a.tag"),
        ] {
            let value = texts(&doc, selector)?.join(", ");
            if !value.is_empty() { description.push(format!("{name}: {value}")); }
        }
        let updated = text(&doc, "dt.status")?.is_some_and(|s| s.contains("Updated"));
        Ok(BookDetails {
            key: route(key, false)?, title: text(&doc, "h2.title")?.ok_or(UNAVAILABLE)?,
            author: clean(&texts(&doc, "a[rel=author]")?.join(", ")), cover_url: None,
            genres: texts(&doc, "dd.freeform.tags li a.tag")?,
            status: status(if updated { "Ongoing" } else { "Completed" }),
            description: clean(&description.join("\n\n")),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let book = route(key, false)?;
        let html = &response.body;
        let doc = read_page(html)?;
        let mut out = Vec::new();
        for row in rows(html, "#chapter_index select option", &[("", "value"), ("", "")], 10000)? {
            let id = cell(&row, 0);
            if id.is_empty() { continue; }
            if !numeric(id) { return Err(INVALID.into()); }
            out.push(chapter(format!("{book}/chapters/{id}"), cell(&row, 1).into()));
        }
        if out.is_empty() {
            for row in rows(html, "#chapters h3.title", &[("a", "href"), ("", "")], 10000)? {
                let Some((_, id)) = cell(&row, 0).split_once("/chapters/") else { continue; };
                let id = id.split(['?', '#', '/']).next().unwrap_or_default();
                if !numeric(id) { return Err(INVALID.into()); }
                let title = cell(&row, 1);
                let name = title.split_once(':').map_or(title, |(_, name)| name.trim());
                let name = if name.is_empty() {
                    text(&doc, ".work .title.heading, h2.title")?.ok_or(UNAVAILABLE)?
                } else {
                    name.to_owned()
                };
                out.push(chapter(format!("{book}/chapters/{id}"), name));
            }
        }
        if out.is_empty() {
            out.push(chapter(book, text(&doc, "h2.title.heading, h2.title")?.ok_or(UNAVAILABLE)?));
        }
        chapters(out, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = read_page(&response.body)?;
        let key = route(key, true)?;
        for selector in [
            "div#chapters div.userstuff.module", "div.userstuff.module",
            "div#chapters > div", "div#chapters",
        ] {
            let Some(root) = doc.select_first(selector)? else { continue; };
            let skip = "h3.title, h3.heading, .landmark.heading, div.preface, .meta, .notes, #feedback, .kudos, .secondary, #notes";
            let mut parts = prose(&root.outer_html(), &key, ORIGIN, skip)?;
            parts.retain(|part| !matches!(part,
                Part::Text { text } if text.starts_with("See the end of the chapter for more notes")
            ));
            if !parts.is_empty() { return Ok(parts); }
        }
        Err(UNAVAILABLE.into())
    }
}

impl ArchiveOfOurOwn {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let html = get(self, &filters::url(page, query, filters)?)?;
        let doc = read_page(&html)?;
        let mut list = Vec::new();
        let link = "h4.heading > a";
        for row in rows(&html, "li.work", &[(link, "href"), (link, ""), ("a[rel=author]", "")], 1024)? {
            if cell(&row, 0).is_empty() || cell(&row, 1).is_empty() { continue; }
            list.push(BookItem {
                key: route(cell(&row, 0), false)?, title: cell(&row, 1).to_owned(),
                author: clean(cell(&row, 2)), cover_url: None,
            });
        }
        books(list, doc.select_first("li.next a")?.is_some())
    }
}

fn numeric(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|c| c.is_ascii_digit())
}

fn route(raw: &str, content: bool) -> Result<String, String> {
    let path = raw.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
    let url = public_key(ORIGIN, path)?;
    let work = url.strip_prefix(ORIGIN).and_then(|p| p.strip_prefix("/works/")).ok_or(DENIED)?;
    if numeric(work) || content && work.split_once("/chapters/")
        .is_some_and(|(book, section)| numeric(book) && numeric(section))
    {
        Ok(url)
    } else {
        Err(DENIED.into())
    }
}

fn read_page(html: &str) -> Result<Node, String> {
    let doc = Node::parse(html)?;
    if doc.select_first("#main .caution.notice, #main #adult")?.is_some() {
        return Err("source.verification".into());
    }
    if doc.select_first("#main form#new_user, #main form#signin, #main .restricted.notice")?.is_some() {
        return Err("source.authentication".into());
    }
    Ok(doc)
}

export_extended_source!(Factory<ArchiveOfOurOwn>);

// Adapted from IReader-extensions, sources/en/mtlnation.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://reader-hub.com";

#[derive(Default)]
pub struct MtlArchive;

impl Site for MtlArchive {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.mtlnation".into(), name: "Mtlarchive".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Mtlarchive.".into(),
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
            Listing { id: "latest".into(), label: "Latest".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "latest") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("latest", page, query.trim(), filters)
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
        let doc = document(&response.body)?;
        let state = text(&doc, ".row.q-mx-auto.q-my-md.justify-center.text-left > div:nth-child(3) > div.text-subtitle1.text-bold.text-grey-8")?;
        Ok(BookDetails {
            key: key.into(), title: text(&doc, "h1.q-mt-xs")?.ok_or(UNAVAILABLE)?,
            cover_url: cover(def, &doc, key, ".text-center img")?,
            author: text(&doc, "div:nth-child(1) > div.text-subtitle1.text-bold.text-grey-8")?,
            genres: texts(&doc, ".q-my-xs a")?, status: state.as_deref().and_then(status),
            description: clean(&texts(&doc, ".text-synopsis p")?.join("\n\n")),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        document(&response.body)?;
        let mut list = Vec::new();
        for row in rows(&response.body, ".chapters a[href]", &[("", "href"), (".text-bold", "")], 10000)? {
            list.push(chapter(public_key(ORIGIN, cell(&row, 0))?, cell(&row, 1).into()));
        }
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = document(&response.body)?;
        if doc.select_first(".chapter-locked, .paywall")?.is_some() { return Err(PAID.into()); }
        let html = doc.select(".font-poppins p")?.iter().map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl MtlArchive {
    fn browse(
        &self, _id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let sort = if query.is_empty() { "novel_new" } else { "chapter_new" };
        let term = encode(query).replace("%20", "+");
        let url = format!("{ORIGIN}/library?query={term}&sort={sort}&page={page}");
        let html = get(self, &url)?;
        let doc = document(&html)?;
        let list = cards(&self.definition(), &html, &url, ".row .my-shadow", ".content a",
            ".content h3", Some((".content a img", "src")))?;
        if list.is_empty() && doc.select_first(".row")?.is_none() { return Err(UNAVAILABLE.into()); }
        books(list, page < 100 && doc.select_first(".block")?.is_some())
    }
}

fn document(html: &str) -> Result<Node, String> {
    let doc = Node::parse(html)?;
    if doc.select_first("#challenge-form, #cf-challenge-running, iframe[src*='challenges.cloudflare.com']")?.is_some() {
        return Err("source.verification".into());
    }
    Ok(doc)
}

export_extended_source!(Factory<MtlArchive>);

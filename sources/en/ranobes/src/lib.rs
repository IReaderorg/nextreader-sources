// Adapted from IReader-extensions, sources/en/ranobes.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;
use nextreader_source_sdk::{capabilities::{Failure, PREFERENCES}, preferences::{Choice, Field, Schema}};

const ORIGIN: &str = "https://ranobes.top";
const SORT: &[&str] = &["Latest", "Popular"];

#[derive(Default)]
pub struct Ranobes;

impl Site for Ranobes {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.ranobes".into(), name: "Ranobes".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Ranobes.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), HTML_ROWS.optional(), PREFERENCES.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "latest".into(), label: "Latest".into() },
            Listing { id: "popular".into(), label: "Popular".into() },
        ]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![select("sort", "Sort by", SORT)]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "latest" | "popular") { return Err(UNSUPPORTED.into()); }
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

    fn preference_schema(&self) -> Result<Schema, Failure> {
        Ok(Schema { version: 1, items: vec![Field {
            key: "chapters".into(), label: "Get chapters".into(), kind: "choice".into(),
            choices: vec![
                Choice { key: "all".into(), label: "All".into() },
                Choice { key: "recent".into(), label: "Last 25 chapters".into() },
            ],
            defaults: vec!["all".into()], ..Field::default()
        }] })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let page = page.unwrap_or(1);
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let book = public_key(ORIGIN, key)?;
        let id = book.strip_prefix(ORIGIN).ok_or(DENIED)?.split('/')
            .filter_map(|s| s.split(['-', '.']).next()).find_map(|s| s.parse::<u64>().ok()).ok_or(INVALID)?;
        let first = get(self, &format!("{ORIGIN}/chapters/{id}/page/1/"))?;
        let (mut entries, total, book_id) = parse_index(&first)?;
        let recent = PREFERENCES.supported() && self.setting("chapters").as_deref() == Some("recent");
        if recent {
            if page > 1 { return Err(UNSUPPORTED.into()); }
            entries.truncate(25);
        } else {
            if total > 100 { return Err(LIMIT.into()); }
            if page > total { return Err(UNSUPPORTED.into()); }
            // The website counts back from newest. The reader pages forward from oldest.
            let target = total - page + 1;
            if target != 1 {
                let id = book_id.unwrap_or(id);
                let html = get(self, &format!("{ORIGIN}/chapters/{id}/page/{target}/"))?;
                let (items, _, response_id) = parse_index(&html)?;
                if response_id.is_some_and(|other| other != id) { return Err(INVALID.into()); }
                entries = items;
            }
        }
        entries.reverse();
        chapters(entries, !recent && page < total)
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let cover_url = attr(&doc, ".r-fullstory-poster a", "href")?
            .and_then(|v| def.link(key, &v, Use::Cover).ok());
        Ok(BookDetails {
            key: key.into(), title: text(&doc, "h1.title")?.ok_or(INVALID)?, cover_url,
            author: clean(&texts(&doc, ".tag_list a")?.join(", ")),
            genres: texts(&doc, "#mc-fs-genre .links a")?,
            description: text(&doc, ".cont-in .showcont-h .moreless__full")?,
            status: text(&doc, ".r-fullstory-spec .grey")?.as_deref().and_then(status),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let (mut list, _, _) = parse_index(&response.body)?;
        if PREFERENCES.supported() && self.setting("chapters").as_deref() == Some("recent") {
            list.truncate(25);
        }
        list.reverse();
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first(".shortstory")?.or(doc.select_first("#dle-content")?).ok_or(UNAVAILABLE)?;
        if root.select_first(".paywall, .chapter-locked")?.is_some() { return Err(PAID.into()); }
        if root.select_first("p")?.is_none() { return Err(UNAVAILABLE.into()); }
        let html = root.select("h1, h3, p")?.iter().map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl Ranobes {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let [sort] = selections(filters, [("sort", SORT, usize::from(id == "popular"))])?;
        let (url, selector) = if !query.is_empty() {
            (format!("{ORIGIN}/index.php?do=search&subaction=search&search_start={}&full_search=0&result_from=1&story={}", page - 1, encode(query)), ".shortstory")
        } else if sort == 1 {
            (format!("{ORIGIN}/ranking/cstart={page}&ajax=true"), ".rank-story")
        } else {
            (format!("{ORIGIN}/novels/page/{page}/"), ".short-cont")
        };
        let html = get(self, &url)?;
        let def = self.definition();
        let mut list = Vec::new();
        for row in rows(&html, selector, &[
            (".title a", "href"), ("a", "href"), (".title", ""), ("a", ""),
            (".fit-cover img", "src"), ("figure, .cont-in .cover", "style"),
        ], 1024)? {
            let Some(href) = clean(cell(&row, 0)).or_else(|| clean(cell(&row, 1))) else { continue; };
            let Some(title) = clean(cell(&row, 2)).or_else(|| clean(cell(&row, 3))) else { continue; };
            let image = clean(cell(&row, 4)).or_else(|| {
                let style = cell(&row, 5).split_once("url(")?.1.split_once(')')?.0;
                clean(style.trim().trim_matches(['\'', '"']))
            });
            let cover_url = image.and_then(|v| def.link(&url, &v, Use::Cover).ok());
            list.push(BookItem { key: public_key(ORIGIN, &href)?, title, cover_url, author: None });
        }
        books(list, page < 100 && Node::parse(&html)?.select_first(".icon-right")?.is_some())
    }
}

fn numeric(n: &Value) -> Option<u64> {
    n.as_u64().or_else(|| string(n).parse().ok()).filter(|v| *v > 0)
}

fn parse_index(html: &str) -> Result<(Vec<ChapterItem>, u32, Option<u64>), String> {
    let doc = Node::parse(html)?;
    let mut list = Vec::new();
    for script in doc.select("script:not([src])")? {
        // Accept a single literal JSON assignment, never evaluate script.
        let markup = script.outer_html();
        let Some((_, body)) = markup.split_once('>') else { continue; };
        let Some(raw) = body.trim_end_matches("</script>").trim().strip_prefix("window.__DATA__") else { continue; };
        let raw = raw.trim_start().strip_prefix('=').ok_or(INVALID)?;
        let data = parse(raw.trim().trim_end_matches(';'))?;
        let items = array(&data["chapters"])?;
        if items.len() > 10000 { return Err(LIMIT.into()); }
        for item in items {
            let id = numeric(&item["id"]).ok_or(INVALID)?;
            list.push(chapter(format!("{ORIGIN}/read-{id}.html"), string(&item["title"]).into()));
        }
        let count = u32::try_from(numeric(&data["pages_count"]).unwrap_or(1)).map_err(|_| LIMIT)?;
        return Ok((list, count, numeric(&data["book_id"])));
    }
    let mut entries = rows(html, ".cat_line", &[("a", "href"), ("a", "title"), ("h6", ""), ("a", "")], 10000)?;
    if entries.is_empty() {
        entries = rows(html, "#dle-content a[href]", &[("", "href"), ("", "title"), ("h6", ""), ("", "")], 10000)?;
        entries.retain(|row| !cell(row, 2).is_empty());
    }
    for row in entries {
        let name = (1..=3).find_map(|i| clean(cell(&row, i)));
        if let Some(name) = name {
            list.push(chapter(public_key(ORIGIN, cell(&row, 0))?, name));
        }
    }
    Ok((list, 1, None))
}

export_extended_source!(Factory<Ranobes>);

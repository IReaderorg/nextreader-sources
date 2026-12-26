// Adapted from IReader-extensions, sources/en/lunox.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://lunoxscans.com";
const API: &str = "https://api.lunoxscans.com";
const SORTS: &[&str] = &["Latest", "Most viewed", "Newest"];

#[derive(Default)]
pub struct Lunox;

impl Site for Lunox {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.lunox".into(), name: "Lunox".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into(), "https://api.lunoxscans.com".into()],
            supports_latest: true, description: "Read novels from Lunox.".into(),
        });
        def.cover_origins = &["https://media.lunoxscans.com"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional(), DATES.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "latest".into(), label: "Latest".into() },
            Listing { id: "popular".into(), label: "Most viewed".into() },
            Listing { id: "newest".into(), label: "Newest".into() },
        ]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![select("sort", "Sort by", SORTS)]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "latest" | "popular" | "newest") { return Err(UNSUPPORTED.into()); }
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

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let page = page.unwrap_or(1);
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let book = public_key(ORIGIN, key)?;
        let series = slug(book.strip_prefix(ORIGIN).and_then(|s| s.strip_prefix("/series/novels/"))
            .ok_or(DENIED)?.split('?').next().unwrap_or_default().trim_matches('/'))?;
        let result = data(self, &catalog(1, series, 0))?;
        let id = array(&result["data"])?.iter()
            .find(|row| string(&row["series_slug"]) == series && string(&row["series_type"]) == "Novel")
            .and_then(|row| integer(&row["id"])).filter(|n| *n > 0).ok_or(UNAVAILABLE)?;
        let url = format!("{API}/chapter/query?page={page}&perPage=100&query=&order=asc&series_id={id}");
        let result = data(self, &url)?;
        let mut list = Vec::new();
        let mut timestamps = Vec::new();
        let mut paid = false;
        for row in array(&result["data"])? {
            if integer(&row["price"]) != Some(0) { paid = true; continue; }
            if !matches!(row.get("public"), None | Some(Value::Bool(true))) { continue; }
            let Ok(ch) = slug(string(&row["chapter_slug"])) else { continue; };
            let name = clean(string(&row["chapter_name"])).unwrap_or_else(|| ch.replace('-', " "));
            let title = string(&row["chapter_title"]);
            let label = if title.is_empty() || title == name { name.clone() } else { format!("{name} — {title}") };
            let mut item = chapter(format!("{ORIGIN}/series/novels/{series}/{ch}"), label);
            item.number = name.split(|c: char| !c.is_ascii_digit() && c != '.')
                .find_map(|s| s.parse::<f32>().ok()).filter(|n| n.is_finite());
            list.push(item);
            timestamps.push(string(&row["created_at"]));
        }
        if list.is_empty() && paid { return Err(PAID.into()); }
        if DATES.supported() && timestamps.iter().any(|s| !s.is_empty()) {
            for (item, date) in list.iter_mut().zip(utilities::dates(&timestamps, None)?) {
                item.date_upload = date;
            }
        }
        if page == 100 && more(&result, page) { return Err(LIMIT.into()); }
        chapters(list, more(&result, page))
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        for el in doc.select("script[type='application/ld+json']")? {
            let html = el.outer_html();
            let Some((_, body)) = html.split_once('>') else { continue; };
            let Ok(book) = parse(body.trim_end_matches("</script>")) else { continue; };
            if string(&book["@type"]) != "Book" { continue; }
            let cover_url = clean(string(&book["image"])).and_then(|s| def.link(key, &s, Use::Cover).ok());
            return Ok(BookDetails {
                key: key.into(), title: clean(string(&book["name"])).ok_or(INVALID)?, cover_url,
                author: clean(string(&book["author"]["name"])), description: clean(string(&book["description"])),
                genres: book["genre"].as_array().into_iter().flatten().filter_map(|s| clean(string(s))).collect(),
                status: texts(&doc, "span")?.iter().find_map(|s| status(s)),
            });
        }
        Err(UNAVAILABLE.into())
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first(".paywall, .chapter-locked, [data-reader-locked]")?.is_some() { return Err(PAID.into()); }
        let html = doc.select("div[data-reader-text] p")?.iter().map(Node::outer_html).collect::<String>();
        prose(&html, key, ORIGIN, "")
    }
}

impl Lunox {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        let initial = match id { "popular" => 1, "newest" => 2, _ => 0 };
        let [sort] = selections(filters, [("sort", SORTS, initial)])?;
        let data = data(self, &catalog(page, query, sort))?;
        let def = self.definition();
        let mut list = Vec::new();
        for row in array(&data["data"])? {
            if string(&row["series_type"]) != "Novel" { continue; }
            let Some(title) = clean(string(&row["title"])) else { continue; };
            let Ok(slug) = slug(string(&row["series_slug"])) else { continue; };
            let key = format!("{ORIGIN}/series/novels/{slug}");
            let cover_url = clean(string(&row["thumbnail"])).and_then(|v| def.link(&key, &v, Use::Cover).ok());
            list.push(BookItem { key, title, author: None, cover_url });
        }
        books(list, page < 100 && more(&data, page))
    }
}

fn catalog(page: u32, query: &str, sort: usize) -> String {
    let order = ["latest", "total_views", "created_at"][sort];
    format!("{API}/query?page={page}&perPage=24&series_type=Novel&adult=false&orderBy={order}&order=desc&query_string={}", encode(query))
}

fn integer(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| string(value).parse().ok())
}

fn more(result: &Value, page: u32) -> bool {
    let meta = &result["meta"];
    integer(&meta["current_page"]) == Some(u64::from(page))
        && integer(&meta["last_page"]).is_some_and(|last| u64::from(page) < last)
}

export_extended_source!(Factory<Lunox>);

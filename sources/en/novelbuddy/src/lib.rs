// Adapted from IReader-extensions. This Source Code Form is subject to
// the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was
// not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! NovelBuddy and the legacy NovelFull.me registration share one public API.
use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability, DATES, Failure},
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use};
use serde_json::Value;
use std::collections::BTreeSet;

const ORIGIN: &str = "https://novelbuddy.me";
const API: &str = "https://api.novelbuddy.me";
const INVALID: &str = "source.invalid_response";
const SORT: &[(&str, &str)] = &[
    ("Views", "views"), ("Updated", "latest"), ("Added", "newest"), ("Name", "alphabetical"),
    ("Rating", "rating"), ("Most followed", "popular"), ("Chapters", "chapters"),
];
const STATUS: &[(&str, &str)] = &[
    ("All", ""), ("Ongoing", "ongoing"), ("Completed", "completed"),
    ("Hiatus", "hiatus"), ("Cancelled", "cancelled"),
];

#[derive(Default)]
pub struct NovelBuddy;

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap_or_default().trim()
}

fn visible(raw: &str) -> Result<String, String> {
    if raw.contains(['<', '&']) {
        Ok(Node::parse(raw)?.text().trim().to_owned())
    } else {
        Ok(raw.trim().to_owned())
    }
}

fn truth(value: &Value) -> bool { value.as_bool() == Some(true) || value.as_str() == Some("true") }

fn names(row: &Value, key: &str) -> Vec<String> {
    let mut names = Vec::new();
    for item in row[key].as_array().into_iter().flatten() {
        let name = text(item, "name");
        if !name.is_empty() && !names.iter().any(|other| other == name) {
            names.push(name.to_owned());
        }
        if names.len() == 64 { break; }
    }
    names
}

fn properties(body: &str) -> Result<Value, String> {
    let data = Node::parse(body)?.select_first("script#__NEXT_DATA__")?.ok_or(INVALID)?;
    let mut doc: Value = serde_json::from_str(&data.text()).map_err(|_| INVALID)?;
    doc.pointer_mut("/props/pageProps").filter(|p| p.is_object())
        .map(Value::take).ok_or_else(|| INVALID.into())
}

fn key_parts<'a>(url: &'a str, prefix: &str) -> Option<(&'a str, Option<&'a str>)> {
    fn safe(value: &str) -> bool {
        !value.is_empty() && value.len() <= 1024 && value.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'%'))
            && !matches!(value, "." | "..")
    }
    let path = url.strip_prefix(ORIGIN).unwrap_or(url).strip_prefix(prefix)?.trim_end_matches('/');
    let mut parts = path.split('/');
    let title = parts.next()?;
    let chapter = parts.next();
    if !safe(title) || chapter.is_some_and(|s| !safe(s)) || parts.next().is_some() { return None; }
    Some((title, chapter))
}

fn book_key(row: &Value) -> Option<&str> {
    let (book, chapter) = key_parts(text(row, "url"), "/titles/")?;
    (chapter.is_none() && !truth(&row["isDeleted"])).then_some(book)
}

fn item(def: &Definition<'_>, row: &Value) -> Result<Option<BookItem>, String> {
    let Some(book) = book_key(row) else { return Ok(None) };
    let title = visible(text(row, "name"))?;
    if title.is_empty() { return Ok(None); }
    let key = def.link(ORIGIN, &format!("/titles/{book}"), Use::Page)?;
    let cover_url = def.link(&key, text(row, "cover"), Use::Cover).ok();
    let author = names(row, "authors").join(", ");
    Ok(Some(BookItem { key, title, cover_url, author: (!author.is_empty()).then_some(author) }))
}

fn request(url: String) -> HostHttpRequest {
    let mut req = HostHttpRequest::get(url);
    req.allow_redirects = false;
    req.use_cookies = false;
    req
}

impl NovelBuddy {
    fn get(&self, url: String) -> Result<HostHttpResponse, String> {
        let reply = self.send(&request(url.clone()))?;
        self.definition().check_response(&url, &reply)?;
        Ok(reply)
    }

    fn resolve_title(&self, key: &str) -> Result<String, String> {
        if let Some((slug, None)) = key_parts(key, "/titles/") {
            return Ok(slug.to_owned());
        }
        let (old, None) = key_parts(key, "/novel/").ok_or(INVALID)? else { return Err(invalid()) };
        let term = old.strip_prefix("mtl-").unwrap_or(old).replace('-', " ");
        let query = encode_query_component(&term);
        let response = self.get(format!("{ORIGIN}/search?q={query}&page=1"))?;
        let data = properties(&response.body)?;
        let mut matches = data["ssrItems"].as_array().ok_or(INVALID)?.iter()
            .filter(|item| text(item, "slug").eq_ignore_ascii_case(old)).filter_map(book_key);
        let first = matches.next().ok_or(Failure::Removed)?;
        if matches.any(|next| next != first) { return Err(invalid()); }
        Ok(first.to_owned())
    }

    fn archive(&self, title: &str) -> Result<Vec<Value>, String> {
        let id = title.split('-').next().filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric()))
            .ok_or(INVALID)?;
        let response = self.get(format!("{API}/titles/{id}/chapters"))?;
        let mut root: Value = serde_json::from_str(&response.body).map_err(|_| INVALID)?;
        match root.pointer_mut("/data/chapters").map(Value::take) {
            Some(Value::Array(rows)) if rows.len() <= 10_000 => Ok(rows),
            Some(Value::Array(_)) => Err("source.limit".into()),
            _ => Err(invalid()),
        }
    }

    fn chapter_url(&self, key: &str) -> Result<String, String> {
        if key.starts_with(ORIGIN) && matches!(key_parts(key, "/titles/"), Some((_, Some(_)))) {
            return Ok(key.into());
        }
        let (old, Some(slug)) = key_parts(key, "/novel/").ok_or(INVALID)?
            else { return Err(invalid()) };
        let title = self.resolve_title(&format!("{ORIGIN}/novel/{old}"))?;
        let rows = self.archive(&title)?;
        let mut exact = rows.iter().filter(|item| text(item, "slug") == slug);
        let row = if let Some(row) = exact.next() {
            if exact.next().is_some() { return Err(invalid()); }
            row
        } else {
            let number = slug.to_ascii_lowercase().split("chapter").nth(1)
                .and_then(|s| s.trim_start_matches('-').split('-').next())
                .and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite()).ok_or(INVALID)?;
            let mut matching = rows.iter().filter(|r| chapter_number(r) == Some(number));
            let row = matching.next().ok_or(Failure::Removed)?;
            if matching.next().is_some() { return Err(invalid()); }
            row
        };
        chapter_key(&title, row)
    }
}

fn invalid() -> String { INVALID.to_owned() }

fn chapter_key(title: &str, row: &Value) -> Result<String, String> {
    let (book, Some(chapter)) = key_parts(text(row, "url"), "/titles/").ok_or(INVALID)?
        else { return Err(invalid()) };
    if book != title { return Err(invalid()); }
    Ok(format!("{ORIGIN}/titles/{book}/{chapter}"))
}

fn chapter_number(row: &Value) -> Option<f64> {
    row["number"].as_f64().or_else(|| text(row, "number").parse().ok()).filter(|n| n.is_finite())
}

fn index(book: &str, rows: &[Value]) -> Result<ChapterPage, String> {
    if rows.len() > 10_000 { return Err("source.limit".into()); }
    let mut chapters = Vec::new();
    let mut seen = BTreeSet::new();
    let mut dates = Vec::new();
    for row in rows.iter().rev() {
        if truth(&row["isDeleted"]) || truth(&row["isLocked"]) { continue; }
        let key = chapter_key(book, row)?;
        if !seen.insert(key.clone()) { continue; }
        let number = chapter_number(row).map(|n| n as f32).filter(|n| n.is_finite());
        let mut title = visible(text(row, "name"))?;
        if title.is_empty() { title = format!("Chapter {}", number.ok_or(INVALID)?); }
        let date = text(row, "updated_at");
        dates.push(if date.is_empty() { text(row, "updatedAt") } else { date });
        chapters.push(ChapterItem { key, title, number, date_upload: None });
    }
    if chapters.is_empty() { return Err(Failure::Unavailable.into()); }
    if DATES.supported() {
        for (row, date) in chapters.iter_mut().zip(utilities::dates(&dates, None)?) {
            row.date_upload = date;
        }
    }
    Ok(ChapterPage { chapters, has_next_page: false })
}

impl Site for NovelBuddy {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.en.novelbuddy".into(), name: "NovelBuddy".into(),
            lang: "en".into(), version: 1, nsfw: false, supports_latest: true,
            base_urls: vec![ORIGIN.into(), API.into()],
            description: "Read novels from NovelBuddy.".into(),
        });
        def.cover_origins = &["https://rs.novelbuddy.me"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), DATES.optional()]
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular(), Listing::latest()] }

    fn filters(&self) -> Vec<FilterDef> {
        [("sort", "Order by", SORT), ("status", "Status", STATUS)].into_iter().map(|(id, label, rows)| {
            FilterDef::Select {
                id: id.into(), label: label.into(),
                options: rows.iter().map(|(name, _)| (*name).into()).collect(),
            }
        }).collect()
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, n, filters) if n <= 100 => {
                let page = n.max(1);
                let search = match browse {
                    Browse::Listing(id @ ("popular" | "latest")) if filters.is_empty() =>
                        return Ok(request(format!("{ORIGIN}/{id}?page={page}"))),
                    Browse::Listing("popular" | "latest") => "",
                    Browse::Search(term) if !term.trim().is_empty() && term.len() <= 512 => term.trim(),
                    _ => return Err(invalid()),
                };
                let mut url = format!("{ORIGIN}/search?q={}&page={page}", encode_query_component(search));
                let mut seen = BTreeSet::new();
                for filter in filters {
                    if !seen.insert(&filter.id) { return Err(invalid()); }
                    let entries = match filter.id.as_str() {
                        "sort" => SORT, "status" => STATUS,
                        _ => return Err(invalid()),
                    };
                    let by = entries.iter().find_map(|&(label, by)| (label == filter.value).then_some(by))
                        .ok_or(INVALID)?;
                    if !by.is_empty() { url.push_str(&format!("&{}={by}", filter.id)); }
                }
                url
            }
            Operation::Details(key) => format!("{ORIGIN}/titles/{}", self.resolve_title(key)?),
            Operation::Content(key) => self.chapter_url(key)?,
            _ => return Err(invalid()),
        };
        Ok(request(url))
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, _: Browse<'_>, _: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let props = properties(&response.body)?;
        let (items, pager) = if props.get("ssrItems").is_some() {
            ("ssrItems", "ssrPagination")
        } else {
            ("items", "pagination")
        };
        let rows = props[items].as_array().ok_or(INVALID)?;
        if rows.len() > 512 { return Err("source.limit".into()); }
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            if let Some(item) = item(def, row)? && seen.insert(item.key.clone()) { books.push(item); }
        }
        let has_next_page = !books.is_empty() && truth(&props[pager]["has_next"]);
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let props = properties(&response.body)?;
        let row = &props["initialManga"];
        let book = item(def, row)?.ok_or(Failure::Removed)?;
        if book.key != response.final_url { return Err(invalid()); }
        let description = visible(text(row, "summary"))?;
        let status = text(row, "status");
        Ok(BookDetails {
            key: key.to_owned(), title: book.title, author: book.author, cover_url: book.cover_url,
            description: (!description.is_empty()).then_some(description),
            status: (!status.is_empty()).then(|| status.to_owned()), genres: names(row, "genres"),
        })
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        if page.is_some_and(|p| p > 1) { return Err(invalid()); }
        let book = self.resolve_title(key)?;
        index(&book, &self.archive(&book)?)
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        // A rendered details page often includes only a 50-row preview.
        // Never load the API from a reader-supplied page action.
        let props = properties(&response.body)?;
        let work = &props["initialManga"];
        let title = book_key(work).ok_or(INVALID)?;
        if key != format!("{ORIGIN}/titles/{title}") { return Err(invalid()); }
        let rows = work["chapters"].as_array().ok_or("page.incomplete")?;
        let stats = &work["stats"];
        let total = stats["chaptersCount"].as_u64().or_else(|| text(stats, "chaptersCount").parse().ok());
        if total != Some(rows.len() as u64) { return Err("page.incomplete".into()); }
        index(title, rows)
    }

    fn parse_content(
        &self, _: &Definition<'_>, _: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let props = properties(&response.body)?;
        let row = &props["initialChapter"];
        if truth(&row["isLocked"]) { return Err(Failure::Subscription.into()); }
        if truth(&row["isDeleted"]) { return Err(Failure::Removed.into()); }
        let reported = text(row, "url");
        if !reported.is_empty() && key_parts(reported, "/titles/") != key_parts(&response.final_url, "/titles/") {
            return Err(invalid());
        }
        let content = text(row, "content");
        if content.is_empty() { return Err(Failure::Unavailable.into()); }
        if !content.contains('<') && !content.contains('&') {
            return Ok(content.lines().map(str::trim).filter(|s| !s.is_empty())
                .map(|s| ChapterPageContent::Text { text: s.to_owned() }).collect());
        }
        utilities::chapter(content, &response.final_url, ".ad-slot, .adsbygoogle", &[ORIGIN])
    }
}

nextreader_source_sdk::export_extended_source!(Factory<NovelBuddy>);

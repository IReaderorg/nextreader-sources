// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/ru/renovels (Renovels.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::{utilities},
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use};
use std::collections::BTreeSet;
use serde_json::Value;

const BASE: &str = "https://renovels.org";
const INVALID: &str = "source.invalid_response";
const ORDER: &[(&str, &str)] = &[
    ("Рейтинг", "rating"),
    ("Просмотры", "views"),
    ("Отметки", "votes"),
    ("Дата добавления", "id"),
    ("Дата обновления", "chapter_date"),
    ("Главы", "count_chapters"),
];

#[derive(Default)]
pub struct Renovels;

impl Site for Renovels {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.ru.renovels".into(), name: "Renovels".into(),
            lang: "ru".into(), version: 1, nsfw: true,
            base_urls: vec![BASE.into()], supports_latest: true,
            description: "Renovels".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular(), Listing::latest()] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Сортировка".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let def = self.definition();
        let action = Operation::Chapters(key, page);
        let info = json(&def.response(self, action)?)?;
        let title = book(&info, key)?;
        let branch = title.pointer("/branches/0").unwrap_or(title);
        let id = identifier(&branch["id"])?;
        let count = branch["count_chapters"].as_u64().or_else(|| title["count_chapters"].as_u64());
        let page = page.unwrap_or(1);
        if count.is_some_and(|n| n <= u64::from(page - 1) * 100) {
            return Err("source.unavailable".into());
        }
        let url = format!("{BASE}/api/titles/chapters/?branch_id={id}&ordering=index&user_data=1&count=100&page={page}");
        let mut request = HostHttpRequest::get(url.clone());
        request.allow_redirects = false;
        request.use_cookies = false;
        self.headers(action, &mut request.headers)?;
        self.authorize(action, &mut request)?;
        if request.url != url { return Err("source.permission".into()); }
        let response = self.send(&request)?;
        def.check_response(&url, &response)?;
        let mut result = self.parse_chapters(&def, key, Some(page), &response)?;
        if count.is_some_and(|n| n <= u64::from(page) * 100) { result.has_next_page = false; }
        if result.has_next_page && page >= 100 { return Err("source.limit".into()); }
        Ok(result)
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), page @ 1..=100, _) if !s.trim().is_empty() && s.len() <= 1024 => {
                let query = encode_query_component(s.trim()).replace("%20", "+");
                format!("{BASE}/api/v2/search/?query={query}&count=100&field=titles&page={page}")
            }
            Operation::Catalog(Browse::Listing(id @ ("popular" | "latest")), page @ 1..=100, filters) => {
                let sort = if id == "latest" && filters.is_empty() { "chapter_date" } else { order(filters)? };
                format!("{BASE}/api/v2/search/catalog/?count=30&ordering=-{sort}&page={page}")
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1..=100)) if slug(key).is_some() =>
                key.to_owned(),
            Operation::Content(key) => {
                let (parent, id) = key.rsplit_once('/').ok_or(INVALID)?;
                if slug(parent).is_none() || !segment(id) { return Err(INVALID.into()); }
                format!("{BASE}/api/v2/titles/chapters/{id}")
            }
            _ => return Err(INVALID.into()),
        };
        let mut req = HostHttpRequest::get(url);
        req.use_cookies = false;
        req.allow_redirects = false;
        Ok(req)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let data = json(response)?;
        let rows = data["results"].as_array().ok_or(INVALID)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let Some(dir) = text(row, "dir").filter(|s| segment(s)) else { continue };
            let Some(title) = title(row) else { continue };
            if !seen.insert(dir) { continue; }
            let key = format!("{BASE}/api/titles/{dir}");
            let cover_url = cover(def, row, BASE);
            books.push(BookItem { key, title: title.into(), author: None, cover_url });
        }
        let size = if matches!(browse, Browse::Search(_)) { 100 } else { 30 };
        let more = data.get("next").map_or(rows.len() >= size, |next| {
            next.as_str().is_some_and(|s| !s.is_empty()) || next.as_bool() == Some(true)
        });
        let has_next_page = !books.is_empty() && more && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let data = json(response)?;
        let row = book(&data, key)?;
        let genres = ["genres", "categories"].into_iter().filter_map(|f| row[f].as_array()).flatten()
            .filter_map(|v| text(v, "name")).map(str::to_owned).collect();
        let status = match text(&row["status"], "name") {
            Some("Продолжается") => Some("Ongoing".into()),
            Some("Завершён" | "Завершено" | "Завершен") => Some("Completed".into()),
            _ => None,
        };
        Ok(BookDetails {
            key: key.into(), title: title(row).ok_or(INVALID)?.into(),
            cover_url: cover(def, row, "https://renovels.org/media/"),
            description: text(row, "description").map(str::to_owned),
            author: None, genres, status,
        })
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let data = json(response)?;
        let rows = data["content"].as_array().ok_or(INVALID)?;
        if rows.len() > 100 { return Err("source.limit".into()); }
        let offset = (page.unwrap_or(1) - 1) * 100;
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut has_next_page = rows.len() == 100;
        for row in rows {
            // Keep the original stop-at-first-paid behavior. Public sessions
            // never infer access from a purchase on a different account.
            if row["is_paid"] == true || row["locked"] == true {
                has_next_page = false;
                break;
            }
            let id = identifier(&row["id"])?;
            if !seen.insert(id.clone()) { continue; }
            let tome = row["tome"].as_u64().unwrap_or_default();
            let index = row["index"].as_u64().unwrap_or(u64::from(offset) + chapters.len() as u64);
            let number = text(row, "chapter").map(str::to_owned)
                .or_else(|| row["chapter"].as_f64().map(|n| n.to_string())).unwrap_or_default();
            let name = text(row, "name").unwrap_or_default();
            let title = format!("Том {tome} Глава {number} {name}").trim().to_owned();
            chapters.push(ChapterItem {
                key: format!("{key}/{id}"), title, number: Some(index as f32), date_upload: None,
            });
        }
        if rows.is_empty() { return Err("source.unavailable".into()); }
        if chapters.is_empty() && page.unwrap_or(1) == 1 { return Err("source.subscription".into()); }
        Ok(ChapterPage { chapters, has_next_page })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let data = json(response)?;
        if data["is_paid"] == true || data["locked"] == true { return Err("source.subscription".into()); }
        let body = text(&data, "content").ok_or("source.unavailable")?;
        if body.contains('<') && body.contains('>') {
            let pages = utilities::chapter(body, key, "nav, .ads", &[BASE])?;
            if pages.is_empty() { return Err("source.unavailable".into()); }
            return Ok(pages);
        }
        Ok(body.lines().map(str::trim).filter(|s| !s.is_empty())
            .map(|s| ChapterPageContent::Text { text: s.into() }).collect())
    }
}

fn order(filters: &[FilterValue]) -> Result<&'static str, String> {
    match filters {
        [] => Ok(ORDER[0].1),
        [field] if field.id == "sort" => ORDER.iter()
            .find(|(name, _)| *name == field.value.as_str()).map(|(_, code)| *code)
            .ok_or_else(|| INVALID.into()),
        _ => Err(INVALID.into()),
    }
}

fn json(response: &HostHttpResponse) -> Result<Value, String> {
    if response.body.len() > 2 * 1024 * 1024 { return Err("source.limit".into()); }
    serde_json::from_str(&response.body).map_err(|_| INVALID.into())
}

fn text<'a>(item: &'a Value, field: &str) -> Option<&'a str> {
    item[field].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn segment(s: &str) -> bool {
    !s.is_empty() && s.len() <= 384 && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn identifier(value: &Value) -> Result<String, String> {
    if let Some(id) = value.as_str().filter(|s| segment(s)) { return Ok(id.into()); }
    value.as_u64().map(|n| n.to_string()).ok_or_else(|| INVALID.into())
}

fn slug(key: &str) -> Option<&str> {
    key.strip_prefix("https://renovels.org/api/titles/").filter(|s| segment(s))
}

fn book<'a>(data: &'a Value, key: &str) -> Result<&'a Value, String> {
    let row = &data["content"];
    if !row.is_object() || text(row, "dir").is_some_and(|dir| slug(key) != Some(dir)) {
        return Err(INVALID.into());
    }
    Ok(row)
}

fn title(row: &Value) -> Option<&str> {
    ["main_name", "secondary_name", "another_name"].into_iter().find_map(|k| text(row, k))
}

fn cover(def: &Definition<'_>, row: &Value, base: &str) -> Option<String> {
    ["high", "mid", "low"].into_iter().filter_map(|k| text(&row["cover"], k))
        .find_map(|url| def.link(base, url, Use::Cover).ok())
}

export_extended_source!(Factory<Renovels>);

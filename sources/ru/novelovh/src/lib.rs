// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/ru/novelovh (NovelOvh.kt).

use nextreader_source_sdk::{
    capabilities::{Capability},
    export_extended_source,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;
use serde_json::Value;

mod prose;

const BASE: &str = "https://novel.ovh";
const INVALID: &str = "source.invalid_response";
const API: &str = "https://api.novel.ovh/v2";
const ORDER: &[(&str, &str)] = &[
    ("Рейтинг", "averageRating"),
    ("Просмотры", "viewsCount"),
    ("Отметки", "likesCount"),
    ("Главы", "chaptersCount"),
    ("Закладки", "bookmarksCount"),
    ("Дата создания", "createdAt"),
    ("Дата обновления", "updatedAt"),
];

#[derive(Default)]
pub struct NovelOvh;

impl Site for NovelOvh {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.ru.novelovh".into(), name: "НовелОВХ".into(),
            lang: "ru".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into(), "https://api.novel.ovh".into()], supports_latest: true,
            description: "НовелОВХ".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular(), Listing::latest()] }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "sort".into(), label: "Сортировка".into(),
            options: ORDER.iter().map(|(name, _)| (*name).into()).collect(),
        }]
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), 1, _) if !s.trim().is_empty() && s.len() <= 1024 => {
                let query = encode_query_component(s.trim()).replace("%20", "+");
                format!("{API}/books?type=NOVEL&search={query}")
            }
            Operation::Catalog(Browse::Listing(id @ ("popular" | "latest")), page @ 1..=100, filters) => {
                let sort = if id == "latest" && filters.is_empty() { "updatedAt" } else { order(filters)? };
                format!("{API}/books?page={}&sort={sort},desc", page - 1)
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if slug(key).is_some() =>
                format!("{key}?_data=routes/reader/book/$slug/index"),
            Operation::Content(key) => {
                let (parent, id) = key.rsplit_once('/').ok_or(INVALID)?;
                if slug(parent).is_none() || !segment(id) { return Err(INVALID.into()); }
                format!("{API}/chapters/{id}")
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
        let root = json(response)?;
        let rows = root.as_array().ok_or(INVALID)?;
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            if text(row, "type").is_some_and(|s| !s.eq_ignore_ascii_case("novel")) { continue; }
            let Some(slug) = text(row, "slug").filter(|s| segment(s)) else { continue };
            let Some(title) = text(&row["name"], "ru") else { continue };
            if !seen.insert(slug) { continue; }
            let key = format!("{BASE}/content/{slug}");
            let cover_url = text(row, "poster").and_then(|v| def.link(BASE, v, Use::Cover).ok());
            books.push(BookItem { key, title: title.into(), author: None, cover_url });
        }
        let has_next_page = matches!(browse, Browse::Listing(_)) && rows.len() >= 20 && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let data = json(response)?;
        let row = &data["book"];
        if let Some(actual) = text(row, "slug") && Some(actual) != slug(key) { return Err(INVALID.into()); }
        let author = row["relations"].as_array().into_iter().flatten()
            .find(|r| r["type"] == "AUTHOR")
            .and_then(|r| text(&r["publisher"], "name")).map(str::to_owned);
        let genres = row["labels"].as_array().into_iter().flatten()
            .filter_map(|v| text(v, "name")).map(str::to_owned).collect();
        let status = match text(row, "status") {
            Some("ONGOING") => Some("Ongoing".into()),
            Some("COMPLETED" | "FINISHED") => Some("Completed".into()),
            _ => None,
        };
        Ok(BookDetails {
            key: key.into(), title: text(&row["name"], "ru").ok_or(INVALID)?.into(),
            cover_url: text(row, "poster").and_then(|v| def.link(BASE, v, Use::Cover).ok()),
            description: text(row, "description").map(str::to_owned),
            author, genres, status,
        })
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let data = json(response)?;
        if let Some(actual) = text(&data["book"], "slug") && Some(actual) != slug(key) { return Err(INVALID.into()); }
        let rows = data["chapters"].as_array().ok_or(INVALID)?;
        if rows.len() > 10_000 { return Err("source.limit".into()); }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for (i, row) in rows.iter().rev().enumerate() {
            if restricted(row) { continue; }
            let id = identifier(&row["id"])?;
            if !seen.insert(id.clone()) { continue; }
            let title = text(row, "title").map(str::to_owned).unwrap_or_else(|| {
                let volume = row["volume"].as_u64().unwrap_or_default();
                let number = row["number"].as_u64().unwrap_or((i + 1) as u64);
                let name = text(row, "name").map(str::to_owned).unwrap_or_else(|| format!("Глава {number}"));
                format!("Том {volume} {name}")
            });
            chapters.push(ChapterItem {
                key: format!("{key}/{id}"), title, number: Some((i + 1) as f32), date_upload: None,
            });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let data = json(response)?;
        if restricted(&data) { return Err("source.subscription".into()); }
        if !data["id"].is_null() && identifier(&data["id"])? != key.rsplit('/').next().ok_or(INVALID)? {
            return Err(INVALID.into());
        }
        prose::pages(def, &data)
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
    key.strip_prefix("https://novel.ovh/content/").filter(|s| segment(s))
}

fn restricted(row: &Value) -> bool {
    row["isPaid"] == true || row["locked"] == true || row["isFree"] == false
}

export_extended_source!(Factory<NovelOvh>);

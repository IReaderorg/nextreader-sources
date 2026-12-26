// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/jp/kakuyomu (Kakuyomu.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    host::{html::Node},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{article, texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;
use serde_json::Value;

const BASE: &str = "https://kakuyomu.jp";
const INVALID: &str = "source.invalid_response";
const GENRE: &[(&str, &str)] = &[
    ("総合", "all"),
    ("異世界ファンタジー", "fantasy"),
    ("現代ファンタジー", "action"),
    ("SF", "sf"),
    ("恋愛", "love_story"),
    ("ラブコメ", "romance"),
    ("現代ドラマ", "drama"),
    ("ホラー", "horror"),
    ("ミステリー", "mystery"),
    ("エッセイ・ノンフィクション", "nonfiction"),
    ("歴史・時代・伝奇", "history"),
    ("創作論・評論", "criticism"),
    ("詩・童話・その他", "others"),
];
const PERIOD: &[(&str, &str)] = &[
    ("累計", "entire"),
    ("日間", "daily"),
    ("週間", "weekly"),
    ("月間", "monthly"),
    ("年間", "yearly"),
];

#[derive(Default)]
pub struct Kakuyomu;

impl Site for Kakuyomu {
    fn definition(&self) -> Definition<'_> {
        let mut def = Definition::custom(SourceManifest {
            id: "org.nextreader.ja.kakuyomu".into(), name: "Kakuyomu".into(),
            lang: "ja".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: false,
            description: "Kakuyomu".into(),
        });
        def.cover_origins = &["https://cdn-static.kakuyomu.jp"];
        def
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular()] }

    fn filters(&self) -> Vec<FilterDef> {
        [("genre", "ジャンル", GENRE), ("period", "集計期間", PERIOD)]
            .into_iter().map(|(id, label, rows)| FilterDef::Select {
                id: id.into(), label: label.into(),
                options: rows.iter().map(|(s, _)| (*s).into()).collect(),
            }).collect()
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), page @ 1..=100, _)
                if !s.trim().is_empty() && s.len() <= 1024 =>
                format!("{BASE}/search?q={}&page={page}", encode_query_component(s.trim())),
            Operation::Catalog(Browse::Listing("popular"), page @ 1..=100, filters) => {
                let genre = selected(filters, "genre", GENRE, "all")?;
                let period = selected(filters, "period", PERIOD, "entire")?;
                format!("{BASE}/rankings/{genre}/{period}?work_variation=all&page={page}")
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1)) if work_id(key).is_some() =>
                key.to_owned(),
            Operation::Content(key) if key.split_once("/episodes/")
                .is_some_and(|(work, episode)| work_id(work).is_some() && digits(episode)) => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, page: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let doc = Node::parse(&response.body)?;
        let state = state(&doc)?;
        let connection = match browse { Browse::Search(_) => "searchWorks(", _ => "rankedWorks(" };
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        // Other cached works can be promotions. Retain the requested connection's order.
        let more = if let Some((_, entry)) = state["ROOT_QUERY"].as_object()
            .and_then(|root| root.iter().find(|(k, _)| k.starts_with(connection)))
        {
            for node in entry["nodes"].as_array().ok_or(INVALID)? {
                let row = resolve(&state, node).ok_or(INVALID)?;
                let id = string(row, "id").filter(|s| digits(s)).ok_or(INVALID)?;
                if seen.insert(id.to_owned()) {
                    let key = format!("{BASE}/works/{id}");
                    let BookDetails { key, title, author, cover_url, .. } = details(def, &state, row, &key)?;
                    books.push(BookItem { key, title, author, cover_url });
                }
            }
            let flag = &entry["pageInfo"]["hasNextPage"];
            flag.as_bool() == Some(true) || flag.as_str() == Some("true")
        } else {
            for link in doc.select("h3 a[href^='/works/'], a.widget-workCard-titleLabel")? {
                let Some(href) = link.attr("href") else { continue };
                let Ok(key) = def.link(BASE, href.trim(), Use::Page) else { continue };
                let Some(id) = work_id(&key) else { continue };
                let title = link.text().trim().to_owned();
                if title.is_empty() || !seen.insert(id.to_owned()) { continue; }
                books.push(BookItem { key, title, author: None, cover_url: None });
            }
            novel::has_next(def, &doc, &response.final_url, "a[href*='page=']", "page", page)?
        };
        let has_next_page = !books.is_empty() && more && page < 100;
        Ok(BookPage { books, has_next_page })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let state = state(&Node::parse(&response.body)?)?;
        details(def, &state, work(&state, key)?, key)
    }

    fn parse_chapters(
        &self, _: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let state = state(&Node::parse(&response.body)?)?;
        let work = work(&state, key)?;
        let groups = work["tableOfContentsV2"].as_array().ok_or("source.unavailable")?;
        let mut seen = BTreeSet::new();
        let mut chapters = Vec::new();
        for group in groups {
            let section = resolve(&state, group).ok_or(INVALID)?;
            let heading = resolve(&state, &section["chapter"]).and_then(|v| string(v, "title"));
            for node in section["episodeUnions"].as_array().ok_or(INVALID)? {
                let episode = resolve(&state, node).ok_or(INVALID)?;
                if episode["__typename"] != "Episode" || episode["isLocked"] == true
                    || episode["isPaid"] == true || episode["isFree"] == false
                {
                    continue;
                }
                let id = string(episode, "id").filter(|s| digits(s)).ok_or(INVALID)?;
                if !seen.insert(id) { continue; }
                if chapters.len() >= 10_000 { return Err("source.limit".into()); }
                let label = string(episode, "title").ok_or(INVALID)?;
                let title = heading.map_or_else(|| label.into(), |h| format!("{h} - {label}"));
                chapters.push(ChapterItem {
                    key: format!("{key}/episodes/{id}"), title,
                    number: Some((chapters.len() + 1) as f32), date_upload: None,
                });
            }
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let body = doc.select_first(".widget-episodeBody")?.ok_or("source.unavailable")?;
        let mut headings = texts(&doc, ".chapterTitle, .widget-episodeTitle")?.into_iter()
            .map(|text| ChapterPageContent::Text { text }).collect::<Vec<_>>();
        headings.extend(article(&body, key, "rt, rp, nav, .ads", &[BASE])?);
        Ok(headings)
    }
}

fn selected(
    filters: &[FilterValue], key: &str, values: &[(&str, &'static str)], default: &'static str,
) -> Result<&'static str, String> {
    let Some(field) = filters.iter().find(|f| f.id == key) else { return Ok(default) };
    values.iter().find(|(name, _)| *name == field.value.as_str())
        .map(|(_, code)| *code).ok_or_else(|| INVALID.into())
}

fn digits(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|c| c.is_ascii_digit())
}

fn work_id(key: &str) -> Option<&str> {
    key.strip_prefix("https://kakuyomu.jp/works/").filter(|id| digits(id))
}

fn state(doc: &Node) -> Result<Value, String> {
    let Some(node) = doc.select_first("script#__NEXT_DATA__")? else { return Ok(Value::Null) };
    let html = node.outer_html();
    let raw = html.split_once('>').and_then(|(_, data)| data.rsplit_once("</script>"))
        .map(|(data, _)| data).ok_or(INVALID)?;
    if raw.len() > 2 * 1024 * 1024 { return Err("source.limit".into()); }
    let mut root: Value = serde_json::from_str(raw).map_err(|_| INVALID)?;
    Ok(root.pointer_mut("/props/pageProps/__APOLLO_STATE__").map(Value::take).unwrap_or_default())
}

fn string<'a>(object: &'a Value, field: &str) -> Option<&'a str> {
    object[field].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn resolve<'a>(state: &'a Value, node: &'a Value) -> Option<&'a Value> {
    if !node.is_object() { return None; }
    match string(node, "__ref") {
        Some(id) => state.get(id).filter(|v| v.is_object()),
        None => Some(node),
    }
}

fn work<'a>(state: &'a Value, key: &str) -> Result<&'a Value, String> {
    let id = work_id(key).ok_or(INVALID)?;
    let value = state.get(format!("Work:{id}")).ok_or(INVALID)?;
    if string(value, "id") != Some(id) { return Err(INVALID.into()); }
    Ok(value)
}

fn details(def: &Definition<'_>, state: &Value, row: &Value, key: &str) -> Result<BookDetails, String> {
    let author = string(row, "alternateAuthorName").or_else(|| {
        let user = resolve(state, &row["author"])?;
        string(user, "activityName").or_else(|| string(user, "name"))
    }).map(str::to_owned);
    let id = work_id(key).ok_or(INVALID)?;
    let fallback = format!("https://cdn-static.kakuyomu.jp/works/{id}/ogimage.png");
    let cover_url = [string(row, "adminCoverImageUrl"), string(row, "ogImageUrl"), Some(fallback.as_str())]
        .into_iter().flatten().find_map(|s| def.link(key, s, Use::Cover).ok());
    let genres = row["tagLabels"].as_array().into_iter().flatten()
        .filter_map(Value::as_str).map(str::to_owned).collect();
    let status = match string(row, "serialStatus") {
        Some("COMPLETED") => Some("Completed".into()),
        Some("RUNNING") => Some("Ongoing".into()),
        _ => None,
    };
    Ok(BookDetails {
        key: key.into(), title: string(row, "title").ok_or(INVALID)?.into(),
        author, genres, status, cover_url, description: string(row, "introduction").map(str::to_owned),
    })
}

export_extended_source!(Factory<Kakuyomu>);

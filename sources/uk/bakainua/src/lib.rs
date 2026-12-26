// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/uk/bakainua (BakaInUA.kt).

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, HTML_ROWS, Capability},
    export_extended_source,
    host::{html::Node, utilities},
    page::Action,
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
        FilterDef, FilterValue, HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_serial_fiction::{Grid, article, document, texts};
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site, Use, novel};
use std::collections::BTreeSet;

const BASE: &str = "https://baka.in.ua";
const INVALID: &str = "source.invalid_response";
const GENRE: &[(&str, &str)] = &[
    ("Всі жанри", ", "),
    ("BL", ", "),
    ("GL", ", "),
    ("Авторське", ", "),
    ("Бойовик", ", "),
    ("Вуся", ", "),
    ("Гарем", ", "),
    ("Детектив", ", "),
    ("Драма", ", "),
    ("Жахи", ", "),
    ("Ісекай", ", "),
    ("Історичне", ", "),
    ("Комедія", ", "),
    ("ЛГБТ", ", "),
    ("Містика", ", "),
    ("Омегаверс", ", "),
    ("Повсякденність", ", "),
    ("Пригоди", ", "),
    ("Психологія", ", "),
    ("Романтика", ", "),
    ("Спорт", ", "),
    ("Сюаньхвань", ", "),
    ("Сянься", ", "),
    ("Трагедія", ", "),
    ("Трилер", ", "),
    ("Фантастика", ", "),
    ("Фанфік", ", "),
    ("Фентезі", ", "),
    ("Школа", "undefined"),
];

#[derive(Default)]
pub struct BakaInUA;

impl Site for BakaInUA {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.uk.bakainua".into(), name: "BakaInUA".into(),
            lang: "uk".into(), version: 1, nsfw: false,
            base_urls: vec![BASE.into()], supports_latest: false,
            description: "BakaInUA".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.required(), HTML_ROWS.required()]
    }

    fn listings(&self) -> Vec<Listing> { vec![Listing::popular()] }

    fn filters(&self) -> Vec<FilterDef> {
        [("genre", "Жанр", GENRE)]
            .into_iter().map(|(id, label, rows)| FilterDef::Select {
                id: id.into(), label: label.into(),
                options: rows.iter().map(|(s, _)| (*s).into()).collect(),
            }).collect()
    }

    fn page_actions(&self) -> Vec<Action> { vec![Action::BookDetails, Action::Chapters] }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err("factory.page".into()); }
        let def = self.definition();
        let browse = Browse::Listing(id);
        // The picker grid supplies IDs only. Use its first page as the stride
        // and resolve two cards at a time, never an unbounded page of requests.
        let first = def.response(self, Operation::Catalog(browse, 1, filters))?;
        let initial = pickers(&first.body)?;
        let stride = initial.len().div_ceil(2).max(1);
        let source_page = 1 + (page as usize - 1) / stride;
        let offset = ((page as usize - 1) % stride) * 2;
        let grid = if source_page == 1 { initial } else {
            let response = def.response(self, Operation::Catalog(browse, source_page as u32, filters))?;
            let current = pickers(&response.body)?;
            if current.len() > initial.len() { return Err(INVALID.into()); }
            current
        };
        let mut books = Vec::new();
        let mut seen = BTreeSet::new();
        let action = Operation::Catalog(browse, source_page as u32, filters);
        for id in grid.iter().skip(offset).take(2) {
            let url = format!("{BASE}/fictions/{id}/details");
            let mut request = HostHttpRequest::get(url.clone());
            request.headers.insert("Accept".into(), "text/vnd.turbo-stream.html".into());
            request.allow_redirects = false;
            request.use_cookies = false;
            self.headers(action, &mut request.headers)?;
            self.authorize(action, &mut request)?;
            if request.url != url { return Err("source.permission".into()); }
            let response = self.send(&request)?;
            def.check_response(&url, &response)?;
            let doc = Node::parse(&response.body)?;
            let anchor = doc.select_first("a[href]")?.ok_or(INVALID)?;
            let href = anchor.attr("href").ok_or(INVALID)?;
            let key = def.link(BASE, href.trim(), Use::Page)?;
            if !document(BASE, &key) || !seen.insert(key.clone()) { continue; }
            let title = novel::text(&doc, "h3")?.ok_or(INVALID)?;
            let cover_url = novel::cover(&def, &anchor, BASE, "img")?;
            books.push(BookItem { key, title, author: None, cover_url });
        }
        let has_next_page = !books.is_empty() && page < 100
            && (offset + 2 < grid.len() || grid.len().div_ceil(2) == stride);
        Ok(BookPage { books, has_next_page })
    }

    fn request(&self, _: &Definition<'_>, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(Browse::Search(s), 1, _) if !s.trim().is_empty() && s.len() <= 1024 =>
                format!("{BASE}/search?search%5B%5D={}&only_fictions=true", encode_query_component(s.trim())),
            Operation::Catalog(Browse::Listing("popular"), page @ 1..=100, filters) => {
                let genre = selected(filters, "genre", GENRE, "")?;
                let mut url = format!("{BASE}/fictions/alphabetical?page={page}");
                if !genre.is_empty() { url.push_str(&format!("&genre={genre}")); }
                url
            }
            Operation::Details(key) | Operation::Chapters(key, None | Some(1))
            | Operation::Content(key) if document(BASE, key) => key.to_owned(),
            _ => return Err(INVALID.into()),
        };
        let mut request = HostHttpRequest::get(url);
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, _: u32, _: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        if !matches!(browse, Browse::Search(_)) { return Err(INVALID.into()); }
        let grid = Grid {
            row: "ul > section", anchor: "a", title: "a > h2", use_title_attr: false, cover: "img",
        };
        let books = grid.books(def, &Node::parse(&response.body)?, &response.final_url)?;
        Ok(BookPage { books, has_next_page: false })
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let status = texts(&doc, "main div + div")?.into_iter().find_map(|s| match s.as_str() {
            "Видаєт." => Some("Ongoing".into()),
            "Заверш." => Some("Completed".into()),
            "Покину." => Some("Hiatus".into()),
            _ => None,
        });
        let genres = if texts(&doc, "main h4")?.iter().any(|s| s.contains("Жанри")) {
            texts(&doc, "main h4 + div span")?
        } else { Vec::new() };
        Ok(BookDetails {
            key: key.into(), title: novel::text(&doc, "main div > h1")?.ok_or(INVALID)?,
            cover_url: novel::cover(def, &doc, key, "main div > img")?,
            description: novel::text(&doc, "main div > h3 + div")?,
            author: novel::text(&doc, "button#fictions-author-search")?, genres, status,
        })
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let fields = [("", "href"), ("span:nth-of-type(1)", ""), ("span:nth-of-type(2)", "")];
        for row in utilities::html_rows(&response.body, "li.group a[href]", &fields, 10_000)? {
            let [Some(href), number, title] = row.as_slice() else { return Err(INVALID.into()) };
            let url = def.link(BASE, href.trim(), Use::Page)?;
            if !document(BASE, &url) || !seen.insert(url.clone()) { continue; }
            let number = number.as_deref().and_then(|v| v.trim().parse::<u32>().ok()).map(|v| v as f32);
            let name = title.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Розділ");
            chapters.push(ChapterItem { key: url, title: name.into(), number, date_upload: None });
        }
        if chapters.is_empty() { return Err("source.unavailable".into()); }
        chapters.reverse();
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    fn parse_content(
        &self, _: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let doc = Node::parse(&response.body)?;
        let root = doc.select_first("#user-content")?.ok_or("source.unavailable")?;
        article(&root, key, ".ads, nav", &[BASE])
    }
}

fn selected(
    filters: &[FilterValue], key: &str, values: &[(&str, &'static str)], default: &'static str,
) -> Result<&'static str, String> {
    let Some(field) = filters.iter().find(|f| f.id == key) else { return Ok(default) };
    values.iter().find(|(name, _)| *name == field.value.as_str())
        .map(|(_, code)| *code).ok_or_else(|| INVALID.into())
}

fn pickers(html: &str) -> Result<Vec<String>, String> {
    let rows = utilities::html_rows(
        html, "div#fiction-list-page img[data-fiction-picker-id-param]",
        &[("", "data-fiction-picker-id-param")], 256,
    )?;
    let mut ids = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        let [Some(value)] = row.as_slice() else { return Err(INVALID.into()) };
        let id = value.trim();
        if id.is_empty() || id.len() > 64 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return Err(INVALID.into());
        }
        if seen.insert(id.to_owned()) { ids.push(id.to_owned()); }
    }
    Ok(ids)
}

export_extended_source!(Factory<BakaInUA>);

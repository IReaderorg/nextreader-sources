// Adapted from IReader-extensions, sources/ar/mtlarabic.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.mtlarabic";
    const NAME: &'static str = "MtlArabic";
    const BASE: &'static str = "https://mtlarabic.com";
    const DESCRIPTION: &'static str = "مكتبة الخيال";
    const ROWS: bool = false;
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("popular", "روايات المعجبين"), ("completed", "الروايات المكتملة"),
        ("latest", "أحدث القصص"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        let hits = if let Some(q) = query {
            let term = q.split_whitespace().collect::<Vec<_>>().join("+");
            Some(Self::json(&format!("/api/search?q={}", encode(&term)))?)
        } else {
            None
        };
        let data = Self::json("/api/novels")?;
        let rows = array(&data)?;
        let valid = |v: &&Value| !string(v, "name").is_empty() && segment(string(v, "slug")).is_ok();
        let mut list = Vec::new();
        if let Some(hits) = &hits {
            let mut ids = std::collections::BTreeMap::new();
            for row in rows.iter().filter(valid) {
                let id = scalar(&row["id"]);
                if digits(&id) { ids.insert(id, row); }
            }
            for hit in array(hits)? {
                if let Some(item) = ids.remove(&scalar(&hit["id"])) { list.push(item); }
            }
        } else {
            list.extend(rows.iter().filter(valid).filter(|row| {
                feed != "completed" || string(row, "status") == "مكتملة"
            }));
            if feed == "popular" {
                list.sort_by_cached_key(|v| std::cmp::Reverse(
                    scalar(&v["views"]).parse::<u64>().unwrap_or_default(),
                ));
            } else {
                list.sort_by(|x, y| string(y, "lastUpdate").cmp(string(x, "lastUpdate")));
            }
        }
        let (window, more) = page_window(list.len(), n, 24)?;
        let mut books = Vec::new();
        for row in &list[window] {
            books.push(BookItem {
                key: Self::key(&format!("/{}", string(row, "slug")))?,
                title: string(row, "name").to_owned(), author: None, cover_url: cover(row),
            });
        }
        Ok(book_page(books, more))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let doc = Node::parse(html)?;
        let row = novel(&doc)?.unwrap_or(Value::Null);
        let title = optional(string(&row, "name")).or(text(&doc, ".novel-details-title")?)
            .ok_or(INVALID)?;
        let state = string(&row, "status");
        Ok(BookDetails {
            key: key.to_owned(), title, author: None,
            description: optional(string(&row, "description"))
                .or(text(&doc, ".novel-details-description")?),
            cover_url: cover(&row).or(artwork::<Self>(&doc, ".novel-details-image img")?),
            genres: values(&doc, ".tag-genre")?,
            status: if state.contains("متجد") { Some("Ongoing".into()) } else { status(state) },
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let slug = segment(path(key, Self::BASE, "/")?)?;
        let info = novel(&Node::parse(&Self::get(key)?.body)?)?.ok_or(OFFLINE)?;
        let id = scalar(&info["id"]);
        if !digits(&id) { return Err(INVALID.into()); }
        let slug = segment(string(&info, "slug")).unwrap_or(slug);
        let data = Self::json(&format!("/api/novels/{id}/chapters?page={n}&limit=500"))?;
        let mut chapters = Vec::new();
        for row in array(&data["chapters"])? {
            let value = scalar(&row["number"]);
            if !digits(&value) { return Err(INVALID.into()); }
            let mut title = format!("الفصل {value}");
            if let Some(s) = optional(string(row, "title")) { title.push_str(&format!(": {s}")); }
            chapters.push(ChapterItem {
                key: Self::key(&format!("/{slug}/{value}"))?, title,
                number: number(&value), date_upload: None,
            });
        }
        ordered(&mut chapters);
        let total = data["pagination"]["totalPages"].as_u64().unwrap_or(1);
        chapter_page(chapters, u64::from(n) < total)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (slug, id) = path(key, Self::BASE, "/")?.split_once('/').ok_or(INVALID)?;
        segment(slug)?;
        if !digits(id) { return Err(INVALID.into()); }
        let html = Self::get(key)?.body;
        match body::<Self>(key, &html, &["#chapterText", ".chapter-text-content"], ".reader-chapter-title", "") {
            Err(e) if e == OFFLINE => {
                let doc = Node::parse(&html)?;
                let mut pages = selected::<Self>(key, &doc, ".chapter-paragraph", "")?;
                if !pages.is_empty() && let Some(text) = text(&doc, ".reader-chapter-title")? {
                    pages.insert(0, Part::Text { text });
                }
                Ok(pages)
            }
            result => result,
        }
    }
}

fn novel(doc: &Node) -> R<Option<Value>> {
    let Some(tag) = doc.select_first("script#__NOVEL__")? else { return Ok(None) };
    let html = tag.outer_html();
    let data = html.split_once('>').and_then(|(_, s)| s.rsplit_once("</script>"))
        .map(|(json, _)| json).ok_or(INVALID)?;
    parse(data).map(Some)
}

fn cover(row: &Value) -> Option<String> {
    let file = segment(string(row, "image")).ok()?;
    Novel::cover(&format!("/images/novels/{file}"))
}

export_extended_source!(Source<Novel>);

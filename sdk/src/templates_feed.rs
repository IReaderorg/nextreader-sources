//! RSS, Atom and OPDS. XML fields are selected together per entry, so a
//! missing optional field never shifts the next entry's author or link.
use super::{INVALID, LIMIT, Page, api, nonempty};
use crate::host::utilities;
use crate::protocol::BookItem;
use serde::Serialize;
use serde_json::Value;

pub struct Entry {
    pub item: BookItem,
    pub page_url: Option<String>,
    pub description: Option<String>,
    pub published: Option<String>,
    pub attachment: Option<String>,
    pub mime_type: Option<String>,
}

#[derive(Clone, Copy)]
pub struct Feed<'a> {
    pub entries: &'a str,
    pub title: &'a str,
    pub id: Option<&'a str>,
    pub author: Option<&'a str>,
    pub link: Option<&'a str>,
    pub cover: Option<&'a str>,
    pub description: Option<&'a str>,
    pub published: Option<&'a str>,
    pub attachment: Option<&'a str>,
    pub mime_type: Option<&'a str>,
    pub next: Option<&'a str>,
}

impl Feed<'_> {
    pub fn rss() -> Self {
        Self {
            entries: "/rss/channel/item", title: "title", id: Some("guid"),
            author: Some("author"), link: Some("link"), cover: None,
            description: Some("description"), published: Some("pubDate"),
            attachment: Some("enclosure/@url"), mime_type: Some("enclosure/@type"),
            next: Some("/rss/channel/link[@rel='next']/@href"),
        }
    }

    pub fn atom() -> Self {
        Self {
            entries: "/feed/entry", title: "title", id: Some("id"),
            author: Some("author/name"), link: Some("link[@rel='alternate']/@href"),
            cover: None, description: Some("summary"), published: Some("updated"),
            attachment: Some("link[@rel='enclosure']/@href"),
            mime_type: Some("link[@rel='enclosure']/@type"),
            next: Some("/feed/link[@rel='next']/@href"),
        }
    }

    pub fn opds() -> Self {
        Self {
            attachment: Some("link[@rel='http://opds-spec.org/acquisition']/@href"),
            mime_type: Some("link[@rel='http://opds-spec.org/acquisition']/@type"),
            cover: Some("link[@rel='http://opds-spec.org/image']/@href"),
            ..Self::atom()
        }
    }

    pub fn parse(&self, text: &str, base: &str) -> Result<Page<Entry>, String> {
        #[derive(Serialize)]
        struct Rows<'a> {
            text: &'a str,
            path: &'a str,
            fields: Vec<&'a str>,
        }
        let fields = [Some(self.title), self.id, self.author, self.link, self.cover,
            self.description, self.published, self.attachment, self.mime_type]
            .into_iter().flatten().collect();
        let selection = Rows { text, path: self.entries, fields };
        let rows: Vec<Vec<Option<String>>> = utilities::run("xml_rows", &selection)?;
        if rows.len() > 256 {
            return Err(LIMIT.into());
        }
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            if row.len() != selection.fields.len() {
                return Err(INVALID.into());
            }
            let mut cells = row.into_iter();
            let mut field = |path: Option<&str>| {
                path.and_then(|_| cells.next().flatten()).and_then(|s| nonempty(&s))
            };
            let title = field(Some(self.title)).ok_or(INVALID)?;
            let id = field(self.id);
            let author = field(self.author);
            let page_url = resolve(base, field(self.link))?;
            let key = id.or_else(|| page_url.clone()).ok_or(INVALID)?;
            let cover_url = resolve(base, field(self.cover))?;
            items.push(Entry {
                item: BookItem { key, title, author, cover_url },
                page_url, description: field(self.description), published: field(self.published),
                attachment: resolve(base, field(self.attachment))?, mime_type: field(self.mime_type),
            });
        }
        let next = if let Some(path) = self.next {
            let links = utilities::xpath(text, path)?;
            if links.len() > 1 { return Err(INVALID.into()); }
            resolve(base, links.first().and_then(|s| nonempty(s)))?
        } else {
            None
        };
        finish(items, next, base)
    }
}

fn resolve(base: &str, link: Option<String>) -> Result<Option<String>, String> {
    link.map(|s| utilities::join(base, &s)).transpose()
}

fn finish(items: Vec<Entry>, next: Option<String>, base: &str) -> Result<Page<Entry>, String> {
    if next.as_ref().is_some_and(|s| s == base || items.is_empty()) {
        return Err(INVALID.into());
    }
    Ok(Page { items, next })
}

fn relation<'a>(value: &'a Value, wanted: &str) -> Option<&'a Value> {
    value.get("links")?.as_array()?.iter().find(|link| {
        let rel = &link["rel"];
        rel.as_str() == Some(wanted)
            || rel.as_array().is_some_and(|v| v.iter().any(|r| r.as_str() == Some(wanted)))
    })
}

fn href(base: &str, link: Option<&Value>) -> Result<Option<String>, String> {
    resolve(base, link.and_then(|v| v["href"].as_str()).and_then(nonempty))
}

pub fn opds_json(text: &str, base: &str) -> Result<Page<Entry>, String> {
    let catalog = api::Catalog::opds();
    let fields = api::Fields::opds();
    let root = catalog.parse(text)?;
    let page = catalog.map(&root, |row| {
        let acquisition = relation(row, "http://opds-spec.org/acquisition")
            .or_else(|| relation(row, "http://opds-spec.org/acquisition/open-access"));
        let metadata = &row["metadata"];
        let mut item = fields.book(row, base)?;
        if item.author.is_none() {
            item.author = metadata["author"]["name"].as_str().or_else(|| metadata["author"].as_str())
                .and_then(nonempty);
        }
        Ok(Entry {
            item,
            page_url: href(base, relation(row, "alternate"))?,
            description: metadata["description"].as_str().and_then(nonempty),
            published: metadata["published"].as_str().and_then(nonempty),
            attachment: href(base, acquisition)?,
            mime_type: acquisition.and_then(|v| v["type"].as_str()).and_then(nonempty),
        })
    })?;
    finish(page.items, href(base, relation(&root, "next"))?, base)
}

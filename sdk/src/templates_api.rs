//! Build requests, choose records, and map individual fields independently.
//! The selector runs once in the host. Relative field names use JSON Pointer.
use super::{INVALID, LIMIT, Page, nonempty};
use crate::host::{request::Request, utilities};
use crate::protocol::{BookDetails, BookItem, ChapterItem};
use serde::Serialize;
use serde_json::Value;

pub fn rest(endpoint: &str, parameters: &[(&str, &str)]) -> Result<Request, String> {
    if parameters.len() > 32 {
        return Err(LIMIT.into());
    }
    let mut url = endpoint.to_owned();
    for (name, value) in parameters {
        url = utilities::query(&url, name, value)?;
    }
    Ok(Request::get(url).header("accept", "application/json"))
}

pub fn graphql(endpoint: &str, query: &str, variables: &impl Serialize) -> Result<Request, String> {
    #[derive(Serialize)]
    struct Payload<'a, T> {
        query: &'a str,
        variables: &'a T,
    }
    Request::new("POST", endpoint)
        .header("accept", "application/graphql-response+json, application/json")
        .json(&Payload { query, variables })
}

#[derive(Clone, Copy)]
pub struct Catalog<'a> {
    /// JSONPath selecting exactly one page object or array.
    pub root: &'a str,
    pub rows: &'a str,
    pub next: Option<&'a str>,
    pub has_more: Option<&'a str>,
    pub errors: Option<&'a str>,
}

impl Catalog<'_> {
    pub fn rest() -> Self {
        Self { root: "$", rows: "/items", next: Some("/next"), has_more: None, errors: None }
    }

    pub fn graphql() -> Self {
        Self {
            root: "$",
            rows: "/data/items/nodes",
            next: Some("/data/items/pageInfo/endCursor"),
            has_more: Some("/data/items/pageInfo/hasNextPage"),
            errors: Some("/errors"),
        }
    }

    pub fn opds() -> Self {
        Self { rows: "/publications", next: None, ..Self::rest() }
    }

    pub fn parse(&self, text: &str) -> Result<Value, String> {
        let mut roots = utilities::json_path(text, self.root)?;
        if roots.len() != 1 {
            return Err(INVALID.into());
        }
        roots.pop().ok_or_else(|| INVALID.into())
    }

    /// Supply your own mapper or delegate to Fields::book, then adjust the result.
    pub fn map<T>(
        &self,
        root: &Value,
        item: impl FnMut(&Value) -> Result<T, String>,
    ) -> Result<Page<T>, String> {
        if let Some(errors) = self.errors.and_then(|path| root.pointer(path))
            && !errors.is_null() && !errors.as_array().is_some_and(Vec::is_empty)
        {
            return Err(INVALID.into());
        }
        let rows = root.pointer(self.rows).and_then(Value::as_array).ok_or(INVALID)?;
        if rows.len() > 256 {
            return Err(LIMIT.into());
        }
        let more = self.has_more.map(|path| {
            root.pointer(path).and_then(Value::as_bool).ok_or(INVALID)
        }).transpose()?;
        let next = if more == Some(false) { None } else { field(root, self.next) };
        if (more == Some(true) && next.is_none())
            || next.as_ref().is_some_and(|s| rows.is_empty() || s.len() > 4096)
        {
            return Err(INVALID.into());
        }
        Ok(Page { items: rows.iter().map(item).collect::<Result<_, _>>()?, next })
    }
}

fn field(row: &Value, path: Option<&str>) -> Option<String> {
    match row.pointer(path?)? {
        Value::String(s) => nonempty(s),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub struct Fields<'a> {
    pub key: &'a str,
    pub title: &'a str,
    pub author: Option<&'a str>,
    pub cover: Option<&'a str>,
    pub description: Option<&'a str>,
    pub number: Option<&'a str>,
    pub date: Option<&'a str>,
}

impl Default for Fields<'_> {
    fn default() -> Self {
        Self {
            key: "/id", title: "/title", author: Some("/author"), cover: Some("/cover"),
            description: Some("/description"), number: None, date: None,
        }
    }
}

impl Fields<'_> {
    pub fn opds() -> Self {
        Self {
            key: "/metadata/identifier",
            title: "/metadata/title",
            author: Some("/metadata/author/0/name"),
            description: Some("/metadata/description"),
            cover: Some("/images/0/href"),
            ..Self::default()
        }
    }

    pub fn book(&self, row: &Value, base: &str) -> Result<BookItem, String> {
        Ok(BookItem {
            key: field(row, Some(self.key)).ok_or(INVALID)?,
            title: field(row, Some(self.title)).ok_or(INVALID)?,
            author: field(row, self.author),
            cover_url: field(row, self.cover).map(|s| utilities::join(base, &s)).transpose()?,
        })
    }

    pub fn details(&self, row: &Value, base: &str) -> Result<BookDetails, String> {
        let book = self.book(row, base)?;
        Ok(BookDetails {
            key: book.key, title: book.title, author: book.author, cover_url: book.cover_url,
            description: field(row, self.description), status: None, genres: Vec::new(),
        })
    }

    pub fn chapter(&self, row: &Value) -> Result<ChapterItem, String> {
        let number = field(row, self.number).map(|s| utilities::number(&s, '.')).transpose()?;
        if number.is_some_and(|n| !n.is_finite() || n.abs() > f32::MAX as f64) {
            return Err(INVALID.into());
        }
        let date_upload = field(row, self.date).map(|s| {
            s.parse::<i64>().map_or_else(|_| utilities::date(&s), Ok)
        }).transpose()?;
        Ok(ChapterItem {
            key: field(row, Some(self.key)).ok_or(INVALID)?,
            title: field(row, Some(self.title)).ok_or(INVALID)?,
            number: number.map(|n| n as f32), date_upload,
        })
    }
}

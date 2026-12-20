use super::{Browse, Definition, Media, Order, Page, Rows, Site, UNSUPPORTED, Use};
use nextreader_source_sdk::host::html::Node;
use nextreader_source_sdk::protocol::{
    BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, HostHttpResponse,
};
use std::collections::BTreeSet;

const FIELD: &str = "factory.field";
const LIMIT: &str = "factory.limit";
pub(super) const MAX_ROWS: usize = 1024;
// Leave space for escaping and the v1 envelope within the host message limit.
const MAX_BYTES: usize = 1024 * 1024;

#[derive(Default)]
struct Budget(usize);

impl Budget {
    fn add(&mut self, value: &str) -> Result<(), String> {
        self.0 = self.0.checked_add(value.len()).ok_or(LIMIT)?;
        if self.0 > MAX_BYTES {
            return Err(LIMIT.into());
        }
        Ok(())
    }
}

impl Order {
    /// Read one source-scoped preference. Unset or unknown values use the
    /// definition's explicit order. The factory never writes settings.
    pub fn from_setting(site: &impl Site, key: &str, fallback: Self) -> Self {
        Self::from_value(site.setting(key).as_deref(), fallback)
    }

    fn from_value(value: Option<&str>, fallback: Self) -> Self {
        match value {
            Some("reverse_within_page") => Self::ReverseWithinPage,
            Some("document") => Self::Document,
            _ => fallback,
        }
    }

    pub fn apply<T>(self, values: &mut [T]) {
        if self == Self::ReverseWithinPage {
            values.reverse();
        }
    }
}

pub(super) fn unique<'a>(keys: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    if keys
        .into_iter()
        .any(|key| key.is_empty() || !seen.insert(key))
    {
        return Err("factory.key".into());
    }
    Ok(())
}

fn select(doc: &Node, css: &str) -> Result<Vec<Node>, String> {
    let items = doc.select(css)?;
    if items.len() > MAX_ROWS {
        return Err(LIMIT.into());
    }
    Ok(items)
}

fn one(doc: &Node, css: &str) -> Result<Option<Node>, String> {
    let mut items = select(doc, css)?;
    if items.len() > 1 {
        return Err(FIELD.into());
    }
    Ok(items.pop())
}

fn text(doc: &Node, css: Option<&str>, budget: &mut Budget) -> Result<Option<String>, String> {
    let Some(css) = css else {
        return Ok(None);
    };
    let Some(node) = one(doc, css)? else {
        return Ok(None);
    };
    let value = node.text();
    budget.add(&value)?;
    Ok((!value.trim().is_empty()).then(|| value.trim().to_owned()))
}

fn image_source(lazy: Option<String>, src: Option<String>) -> Option<String> {
    lazy.filter(|s| !s.trim().is_empty()).or(src)
}

fn image(node: &Node) -> Option<String> {
    image_source(node.attr("data-src"), node.attr("src"))
}

enum Part {
    Text(String),
    Image {
        reference: Option<String>,
        alt: Option<String>,
    },
}

fn part(node: Node) -> Result<Part, String> {
    let text = node.text();
    // The host selects the fragment root too. An inline image inside a text
    // block cannot be placed reliably from flattened v1 text, so fail closed.
    if node.select_first("img")?.is_none() {
        Ok(Part::Text(text))
    } else if text.trim().is_empty() {
        Ok(Part::Image {
            reference: image(&node),
            alt: node.attr("alt"),
        })
    } else {
        Err("factory.inline_image".into())
    }
}

impl Page<'_> {
    pub fn continuation(
        &self,
        site: &impl Site,
        count: usize,
        link: Option<&str>,
    ) -> Result<bool, String> {
        let more = site.has_next(self, count, link)?;
        if more && (count == 0 || self.expected.is_none()) {
            return Err(super::PAGE.into());
        }
        Ok(more)
    }

    fn continues(&self, site: &impl Site, doc: &Node, count: usize) -> Result<bool, String> {
        let next = match self.next_selector() {
            Some(css) => one(doc, css)?
                .map(|node| node.attr("href").ok_or(FIELD))
                .transpose()?,
            None => None,
        };
        self.continuation(site, count, next.as_deref())
    }
}

impl Definition<'_> {
    fn document(&self, requested: &str, response: &HostHttpResponse) -> Result<Node, String> {
        self.check_response(requested, response)?;
        Node::parse(&response.body)
    }

    fn row(
        &self,
        doc: &str,
        row: &Node,
        rows: &Rows<'_>,
        budget: &mut Budget,
    ) -> Result<(String, String), String> {
        let href = match rows.link {
            Some(css) => one(row, css)?.ok_or(FIELD)?.attr("href"),
            None => row.attr("href"),
        }
        .ok_or(FIELD)?;
        let key = self.link(doc, &href, Use::Page)?;
        budget.add(&key)?;
        let title = if rows.title.is_some() {
            text(row, rows.title, budget)?.ok_or(FIELD)?
        } else {
            let value = row.text();
            budget.add(&value)?;
            if value.trim().is_empty() {
                return Err(FIELD.into());
            }
            value.trim().to_owned()
        };
        Ok((key, title))
    }

    fn image_url(
        &self,
        site: &impl Site,
        doc: &str,
        reference: &str,
        purpose: Use,
    ) -> Result<String, String> {
        let url = site.image(self, doc, reference, purpose)?;
        self.permitted(&url, purpose)?;
        Ok(url)
    }

    fn cover(
        &self,
        site: &impl Site,
        doc: &str,
        root: &Node,
        selector: Option<&str>,
        budget: &mut Budget,
    ) -> Result<Option<String>, String> {
        let Some(css) = selector else {
            return Ok(None);
        };
        let Some(node) = one(root, css)? else {
            return Ok(None);
        };
        let Some(source) = image(&node) else {
            return Ok(None);
        };
        let url = self.image_url(site, doc, &source, Use::Cover)?;
        budget.add(&url)?;
        Ok(Some(url))
    }

    /// Parse an already authorized host response without another network call.
    pub fn parse_catalog(
        &self,
        site: &impl Site,
        browse: Browse<'_>,
        number: u32,
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        let cards = self.cards.as_ref().ok_or(UNSUPPORTED)?;
        let page = self.catalog_page(browse, number)?;
        let doc = self.document(page.url(), response)?;
        let mut budget = Budget::default();
        let mut books = Vec::new();
        for item in select(&doc, cards.rows.row)? {
            let (key, title) = self.row(page.url(), &item, &cards.rows, &mut budget)?;
            books.push(BookItem {
                key,
                title,
                author: text(&item, cards.author, &mut budget)?,
                cover_url: self.cover(site, page.url(), &item, cards.cover, &mut budget)?,
            });
        }
        unique(books.iter().map(|b| b.key.as_str()))?;
        Ok(BookPage {
            has_next_page: page.continues(site, &doc, books.len())?,
            books,
        })
    }

    pub fn parse_details(
        &self,
        site: &impl Site,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        self.validate()?;
        let doc = self.document(key, response)?;
        let mut budget = Budget::default();
        budget.add(key)?;
        let d = self.details.as_ref().ok_or(UNSUPPORTED)?;
        Ok(BookDetails {
            key: key.to_owned(),
            title: text(&doc, Some(d.title), &mut budget)?.ok_or(FIELD)?,
            author: text(&doc, d.author, &mut budget)?,
            description: text(&doc, d.summary, &mut budget)?,
            cover_url: self.cover(site, key, &doc, d.cover, &mut budget)?,
            status: None,
            genres: Vec::new(),
        })
    }

    pub fn parse_chapters(
        &self,
        site: &impl Site,
        key: &str,
        number: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let config = self.chapters.as_ref().ok_or(UNSUPPORTED)?;
        let page = self.chapter_page(key, number)?;
        let doc = self.document(page.url(), response)?;
        let mut budget = Budget::default();
        let mut chapters = Vec::new();
        for item in select(&doc, config.rows.row)? {
            let (key, title) = self.row(page.url(), &item, &config.rows, &mut budget)?;
            chapters.push(ChapterItem {
                key,
                title,
                number: None,
                date_upload: None,
            });
        }
        if chapters.is_empty() {
            return Err(FIELD.into());
        }
        unique(chapters.iter().map(|c| c.key.as_str()))?;
        site.order(config.order).apply(&mut chapters);
        Ok(ChapterPage {
            has_next_page: page.continues(site, &doc, chapters.len())?,
            chapters,
        })
    }

    pub fn parse_content(
        &self,
        site: &impl Site,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        self.validate()?;
        let doc = self.document(key, response)?;
        self.assemble(
            site,
            key,
            select(&doc, self.content.as_ref().ok_or(UNSUPPORTED)?.selector)?
                .into_iter()
                .map(part),
        )
    }

    fn assemble(
        &self,
        site: &impl Site,
        key: &str,
        parts: impl IntoIterator<Item = Result<Part, String>>,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let media = self.content.as_ref().ok_or(UNSUPPORTED)?.media;
        let mut output = Vec::new();
        let mut budget = Budget::default();
        for (index, entry) in parts.into_iter().enumerate() {
            if index >= MAX_ROWS {
                return Err(LIMIT.into());
            }
            output.push(match entry? {
                Part::Text(value) if value.trim().is_empty() => continue,
                Part::Text(value) if media != Media::Images => {
                    budget.add(&value)?;
                    ChapterPageContent::Text {
                        text: value.trim().to_owned(),
                    }
                }
                Part::Image { reference, alt } if media != Media::Prose => {
                    let url = self.image_url(site, key, &reference.ok_or(FIELD)?, Use::Image)?;
                    budget.add(&url)?;
                    if let Some(label) = &alt {
                        budget.add(label)?;
                    }
                    ChapterPageContent::ImageUrl { url, alt }
                }
                _ => return Err(FIELD.into()),
            });
        }
        if output.is_empty() {
            return Err(FIELD.into());
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests;

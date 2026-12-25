//! Structural presets. Replace individual fields with a struct update or
//! use page_with and delegate just the rows that follow a familiar layout.
use super::{INVALID, LIMIT, Page, nonempty};
use crate::host::{html::Node, request::Request, utilities};
use crate::protocol::{BookDetails, BookItem, ChapterItem, ChapterPageContent};
use crate::simple;

#[derive(Clone, Copy)]
pub enum Layout {
    Prose,
    Images,
    Mixed,
}

#[derive(Clone, Copy)]
pub struct Html<'a> {
    pub page_parameter: &'a str,
    pub search_parameter: &'a str,
    pub parameters: &'a [(&'a str, &'a str)],
    pub cards: &'a str,
    pub card_title: &'a str,
    /// None selects the card itself.
    pub card_link: Option<&'a str>,
    pub card_author: Option<&'a str>,
    pub card_cover: Option<&'a str>,
    pub next: Option<&'a str>,
    pub title: &'a str,
    pub author: Option<&'a str>,
    pub summary: Option<&'a str>,
    pub cover: Option<&'a str>,
    pub chapters: &'a str,
    pub chapter_next: Option<&'a str>,
    pub reverse_chapters: bool,
    pub blocks: &'a str,
    pub layout: Layout,
    pub image_attributes: &'a [&'a str],
}

impl Html<'_> {
    pub fn wordpress() -> Self {
        Self {
            page_parameter: "paged", search_parameter: "s", parameters: &[],
            cards: "article", card_title: ".entry-title", card_link: Some(".entry-title a"),
            card_author: Some(".author"), card_cover: Some(".wp-post-image"),
            next: Some("a.next"), title: "h1.entry-title", author: Some(".author"),
            summary: Some(".entry-summary"), cover: Some(".wp-post-image"),
            chapters: ".entry-content li a", chapter_next: None, reverse_chapters: false,
            blocks: ".entry-content p", layout: Layout::Prose,
            image_attributes: &["data-src", "data-lazy-src", "src"],
        }
    }

    pub fn madara() -> Self {
        Self {
            parameters: &[("post_type", "wp-manga")],
            cards: ".page-item-detail", card_title: ".post-title", card_link: Some(".post-title a"),
            card_author: Some(".author-content"), card_cover: Some("img"),
            title: ".post-title h1", author: Some(".author-content"),
            summary: Some(".summary__content"), cover: Some(".summary_image img"),
            chapters: ".wp-manga-chapter a", reverse_chapters: true,
            blocks: ".reading-content img", layout: Layout::Images,
            ..Self::wordpress()
        }
    }

    pub fn manga_reader() -> Self {
        Self {
            cards: ".bsx", card_title: ".tt", card_link: Some("a"), card_author: None,
            card_cover: Some("img"), summary: Some(".entry-content"), cover: Some(".thumb img"),
            chapters: "#chapterlist li a", reverse_chapters: true,
            blocks: "#readerarea img", layout: Layout::Images,
            ..Self::wordpress()
        }
    }

    pub fn novel_cms() -> Self {
        Self {
            page_parameter: "page", search_parameter: "q",
            cards: ".novel-item", card_title: ".novel-title", card_link: Some(".novel-title a"),
            card_cover: Some("img"), title: "h1", summary: Some(".description"), cover: Some(".cover img"),
            chapters: ".chapter-list a", blocks: "#chapter-content p",
            ..Self::wordpress()
        }
    }

    pub fn browse(&self, base: &str, page: u32, search: Option<&str>) -> Result<Request, String> {
        if !(1..=100).contains(&page) || self.parameters.len() > 16 {
            return Err(LIMIT.into());
        }
        let mut url = base.to_owned();
        for (name, value) in self.parameters {
            url = utilities::query(&url, name, value)?;
        }
        if let Some(query) = search {
            url = utilities::query(&url, self.search_parameter, query)?;
        }
        if page > 1 {
            url = utilities::query(&url, self.page_parameter, &page.to_string())?;
        }
        Ok(Request::get(url).header("accept", "text/html"))
    }

    pub fn image(&self, node: &Node, base: &str) -> Result<Option<String>, String> {
        let url = self.image_attributes.iter().filter_map(|attr| node.attr(attr))
            .find_map(|s| nonempty(&s).filter(|v| !v.starts_with("data:")));
        url.map(|s| utilities::join(base, &s)).transpose()
    }

    fn cover(&self, doc: &Node, base: &str, selector: Option<&str>) -> Result<Option<String>, String> {
        let Some(css) = selector else { return Ok(None) };
        let Some(image) = doc.select_first(css)? else { return Ok(None) };
        self.image(&image, base)
    }

    pub fn card(&self, node: &Node, base: &str) -> Result<BookItem, String> {
        let key = if let Some(css) = self.card_link {
            link(&node.select_first(css)?.ok_or(INVALID)?, base)?
        } else {
            link(node, base)?
        };
        let title = node.select_first(self.card_title)?.and_then(|n| nonempty(&n.text())).ok_or(INVALID)?;
        let author = match self.card_author {
            Some(css) => node.select_first(css)?.and_then(|n| nonempty(&n.text())),
            None => None,
        };
        Ok(BookItem { key, title, author, cover_url: self.cover(node, base, self.card_cover)? })
    }

    pub fn books(&self, doc: &Node, base: &str) -> Result<Page<BookItem>, String> {
        page_with(doc, base, self.cards, self.next, |row| self.card(row, base))
    }

    pub fn details(&self, doc: &Node, base: &str, key: &str) -> Result<BookDetails, String> {
        let mut details = simple::extract_details(doc, base, key, self.title, self.author, self.summary, None)?;
        details.cover_url = self.cover(doc, base, self.cover)?;
        Ok(details)
    }

    pub fn chapters(&self, doc: &Node, base: &str) -> Result<Page<ChapterItem>, String> {
        let mut page = page_with(doc, base, self.chapters, self.chapter_next, |node| {
            Ok(ChapterItem {
                key: link(node, base)?, title: nonempty(&node.text()).ok_or(INVALID)?,
                number: None, date_upload: None,
            })
        })?;
        if self.reverse_chapters {
            page.items.reverse();
        }
        Ok(page)
    }

    /// For mixed content choose disjoint image and paragraph selectors.
    pub fn content(&self, doc: &Node, base: &str) -> Result<Vec<ChapterPageContent>, String> {
        let items = if matches!(self.layout, Layout::Prose) {
            simple::extract_paragraphs(doc, self.blocks)?
        } else {
            let mut items = Vec::new();
            for node in doc.select(self.blocks)? {
                if let Some(url) = self.image(&node, base)? {
                    items.push(ChapterPageContent::ImageUrl { url, alt: node.attr("alt") });
                } else if matches!(self.layout, Layout::Images) {
                    return Err(INVALID.into());
                } else if let Some(text) = nonempty(&node.text()) {
                    items.push(ChapterPageContent::Text { text });
                }
            }
            items
        };
        if items.is_empty() { return Err(INVALID.into()); }
        if items.len() > 2048 { return Err(LIMIT.into()); }
        Ok(items)
    }
}

fn link(node: &Node, base: &str) -> Result<String, String> {
    let href = node.attr("href").and_then(|s| nonempty(&s)).ok_or(INVALID)?;
    utilities::join(base, &href)
}

pub fn page_with<T>(
    doc: &Node,
    base: &str,
    rows: &str,
    next: Option<&str>,
    mut map: impl FnMut(&Node) -> Result<T, String>,
) -> Result<Page<T>, String> {
    let nodes = doc.select(rows)?;
    if nodes.len() > 512 {
        return Err(LIMIT.into());
    }
    let items = nodes.iter().map(&mut map).collect::<Result<Vec<_>, _>>()?;
    let next = match next {
        Some(css) => doc.select_first(css)?.map(|node| link(&node, base)).transpose()?,
        None => None,
    };
    if next.as_ref().is_some_and(|url| url == base || items.is_empty()) {
        return Err(INVALID.into());
    }
    Ok(Page { items, next })
}

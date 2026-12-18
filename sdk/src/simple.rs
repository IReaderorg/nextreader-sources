use crate::host::{html::Node, http};
use crate::protocol::{
    BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent,
};

/// Concise CSS-selector helper for standard server-rendered HTML novel sites.
/// Complex sites (APIs, `__NEXT_DATA__`, encryption, WebView) can use `host::http`,
/// `host::html`, and `host::webview` directly in their `Source` trait impl.
pub struct SimpleHtmlSite<'a> {
    pub base_url: &'a str,
    pub item_selector: &'a str,
    pub title_selector: &'a str,
    pub link_selector: &'a str,
    pub author_selector: Option<&'a str>,
    pub cover_selector: Option<&'a str>,
    pub next_page_selector: Option<&'a str>,
}

impl SimpleHtmlSite<'_> {
    pub fn fetch_book_page(&self, url: &str) -> Result<BookPage, String> {
        let resp = http::get(url)?;
        let doc = Node::parse(&resp.body)?;
        let mut books = Vec::new();
        for item in doc.select(self.item_selector)? {
            let title = item
                .select_first(self.title_selector)?
                .map(|n| n.text().trim().to_string())
                .unwrap_or_default();
            let href = item
                .select_first(self.link_selector)?
                .and_then(|n| n.attr("href"))
                .unwrap_or_default();
            if title.is_empty() || href.is_empty() {
                continue;
            }
            let author = match self.author_selector {
                Some(sel) => item
                    .select_first(sel)?
                    .map(|n| n.text().trim().to_string())
                    .filter(|s| !s.is_empty()),
                None => None,
            };
            let cover_url = match self.cover_selector {
                Some(sel) => item
                    .select_first(sel)?
                    .and_then(|n| n.attr("src").or_else(|| n.attr("data-src")))
                    .map(|u| resolve_relative(self.base_url, &u)),
                None => None,
            };
            books.push(BookItem {
                key: resolve_relative(self.base_url, &href),
                title,
                author,
                cover_url,
            });
        }
        let has_next_page = match self.next_page_selector {
            Some(sel) => doc.select_first(sel)?.is_some(),
            None => false,
        };
        Ok(BookPage {
            books,
            has_next_page,
        })
    }
}

pub fn extract_details(
    doc: &Node,
    base_url: &str,
    book_key: &str,
    title_sel: &str,
    author_sel: Option<&str>,
    desc_sel: Option<&str>,
    cover_sel: Option<&str>,
) -> Result<BookDetails, String> {
    let title = doc
        .select_first(title_sel)?
        .map(|n| n.text().trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing book title".to_string())?;
    let author = match author_sel {
        Some(sel) => doc
            .select_first(sel)?
            .map(|n| n.text().trim().to_string())
            .filter(|s| !s.is_empty()),
        None => None,
    };
    let description = match desc_sel {
        Some(sel) => doc
            .select_first(sel)?
            .map(|n| n.text().trim().to_string())
            .filter(|s| !s.is_empty()),
        None => None,
    };
    let cover_url = match cover_sel {
        Some(sel) => doc
            .select_first(sel)?
            .and_then(|n| n.attr("src").or_else(|| n.attr("data-src")))
            .map(|u| resolve_relative(base_url, &u)),
        None => None,
    };
    Ok(BookDetails {
        key: book_key.to_string(),
        title,
        author,
        description,
        cover_url,
        status: None,
        genres: Vec::new(),
    })
}

pub fn extract_chapters(
    doc: &Node,
    base_url: &str,
    item_sel: &str,
    next_page_sel: Option<&str>,
    reverse: bool,
) -> Result<ChapterPage, String> {
    let mut chapters = Vec::new();
    for item in doc.select(item_sel)? {
        let title = item.text().trim().to_string();
        let href = item.attr("href").unwrap_or_default();
        if title.is_empty() || href.is_empty() {
            continue;
        }
        chapters.push(ChapterItem {
            key: resolve_relative(base_url, &href),
            title,
            number: None,
            date_upload: None,
        });
    }
    if reverse {
        chapters.reverse();
    }
    let has_next_page = match next_page_sel {
        Some(sel) => doc.select_first(sel)?.is_some(),
        None => false,
    };
    Ok(ChapterPage {
        chapters,
        has_next_page,
    })
}

pub fn extract_paragraphs(
    doc: &Node,
    paragraph_sel: &str,
) -> Result<Vec<ChapterPageContent>, String> {
    let mut pages = Vec::new();
    for node in doc.select(paragraph_sel)? {
        let text = node.text().trim().to_string();
        if !text.is_empty() {
            pages.push(ChapterPageContent::Text { text });
        }
    }
    Ok(pages)
}

pub fn resolve_relative(base_url: &str, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    let base = base_url.trim_end_matches('/');
    if trimmed.starts_with('/') {
        format!("{base}{trimmed}")
    } else {
        format!("{base}/{trimmed}")
    }
}

pub fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str("%20"),
            other => {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "%{other:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_and_absolute_urls() {
        assert_eq!(
            resolve_relative("https://example.org/", "/book/1"),
            "https://example.org/book/1"
        );
        assert_eq!(
            resolve_relative("https://example.org", "book/1"),
            "https://example.org/book/1"
        );
        assert_eq!(
            resolve_relative("https://example.org", "https://cdn.example.org/a.jpg"),
            "https://cdn.example.org/a.jpg"
        );
    }

    #[test]
    fn encodes_query_strings() {
        assert_eq!(encode_query_component("star & sky"), "star%20%26%20sky");
    }
}

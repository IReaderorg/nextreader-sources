use nextreader_source_sdk::host::{html::Node, http};
use nextreader_source_sdk::protocol::{BookDetails, BookPage, ChapterPage, ChapterPageContent};
use nextreader_source_sdk::simple::{
    SimpleHtmlSite, encode_query_component, extract_chapters, extract_details, extract_paragraphs,
    resolve_relative,
};

pub mod address;
pub mod factory;

#[cfg(test)]
mod tests;

/// Shared declarative-style Rust template for standard HTML novel sites.
/// Individual sources supply site-specific selectors and URL patterns in ~25 lines
/// while keeping full Rust flexibility to override any method when a site diverges.
pub struct HtmlSiteTemplate<'a> {
    pub base_url: &'a str,
    pub popular_path: &'a str,
    pub latest_path: &'a str,
    pub search_path: &'a str,
    pub item_selector: &'a str,
    pub title_selector: &'a str,
    pub link_selector: &'a str,
    pub author_selector: Option<&'a str>,
    pub cover_selector: Option<&'a str>,
    pub next_page_selector: Option<&'a str>,
    pub detail_title_selector: &'a str,
    pub detail_author_selector: Option<&'a str>,
    pub detail_summary_selector: Option<&'a str>,
    pub detail_cover_selector: Option<&'a str>,
    pub chapter_selector: &'a str,
    pub chapter_next_selector: Option<&'a str>,
    pub reverse_chapters: bool,
    pub paragraph_selector: &'a str,
}

impl HtmlSiteTemplate<'_> {
    fn site(&self) -> SimpleHtmlSite<'_> {
        SimpleHtmlSite {
            base_url: self.base_url,
            item_selector: self.item_selector,
            title_selector: self.title_selector,
            link_selector: self.link_selector,
            author_selector: self.author_selector,
            cover_selector: self.cover_selector,
            next_page_selector: self.next_page_selector,
        }
    }

    pub fn list(&self, listing_id: &str, page: u32) -> Result<BookPage, String> {
        let pattern = if listing_id == "latest" {
            self.latest_path
        } else {
            self.popular_path
        };
        let path = pattern.replace("{page}", &page.to_string());
        let url = resolve_relative(self.base_url, &path);
        self.site().fetch_book_page(&url)
    }

    pub fn search(&self, query: &str, page: u32) -> Result<BookPage, String> {
        let encoded = encode_query_component(query.trim());
        let path = self
            .search_path
            .replace("{query}", &encoded)
            .replace("{page}", &page.to_string());
        let url = resolve_relative(self.base_url, &path);
        self.site().fetch_book_page(&url)
    }

    pub fn details(&self, book_key: &str) -> Result<BookDetails, String> {
        let url = resolve_relative(self.base_url, book_key);
        let resp = http::get(&url)?;
        let doc = Node::parse(&resp.body)?;
        extract_details(
            &doc,
            self.base_url,
            &url,
            self.detail_title_selector,
            self.detail_author_selector,
            self.detail_summary_selector,
            self.detail_cover_selector,
        )
    }

    pub fn chapters(&self, book_key: &str) -> Result<ChapterPage, String> {
        let url = resolve_relative(self.base_url, book_key);
        let resp = http::get(&url)?;
        let doc = Node::parse(&resp.body)?;
        extract_chapters(
            &doc,
            self.base_url,
            self.chapter_selector,
            self.chapter_next_selector,
            self.reverse_chapters,
        )
    }

    pub fn content(&self, chapter_key: &str) -> Result<Vec<ChapterPageContent>, String> {
        let url = resolve_relative(self.base_url, chapter_key);
        let resp = http::get(&url)?;
        let doc = Node::parse(&resp.body)?;
        let pages = extract_paragraphs(&doc, self.paragraph_selector)?;
        if pages.is_empty() {
            return Err("no readable paragraphs found".into());
        }
        Ok(pages)
    }
}

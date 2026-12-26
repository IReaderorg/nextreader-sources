use super::parse::{MAX_ROWS, unique};
use super::{Browse, Definition, Order, Page, UNSUPPORTED, Use};
use nextreader_source_sdk::host::{http, settings};
use nextreader_source_sdk::protocol::{
    BookDetails, BookPage, ChapterPage, ChapterPageContent, FilterDef, FilterValue,
    HostHttpRequest, HostHttpResponse, Listing, SourceManifest,
};
use nextreader_source_sdk::{
    ExtendedSource, Source, capabilities::{Capability, Failure}, content, discovery, media, page,
    preferences,
};
use std::collections::BTreeMap;

/// Borrowed local context for the existing v1 actions. Never serialized.
#[derive(Clone, Copy)]
pub enum Operation<'a> {
    Catalog(Browse<'a>, u32, &'a [FilterValue]),
    Details(&'a str),
    Chapters(&'a str, Option<u32>),
    Content(&'a str),
}

impl Definition<'_> {
    pub fn listings(&self) -> Vec<Listing> {
        self.listings
            .iter()
            .map(|l| Listing {
                id: l.id.into(),
                label: l.label.into(),
            })
            .collect()
    }

    /// Build a standard request without sending it. A site may instead supply
    /// its own request and use only the common validation and transport.
    pub fn request(&self, action: Operation<'_>) -> Result<HostHttpRequest, String> {
        let url = match action {
            Operation::Catalog(browse, page, filters) => {
                if !filters.is_empty() {
                    return Err("factory.filter".into());
                }
                self.cards.as_ref().ok_or(UNSUPPORTED)?;
                self.catalog_page(browse, page)?.url
            }
            Operation::Chapters(key, page) => self.chapter_page(key, page)?.url,
            Operation::Details(key) | Operation::Content(key) => {
                if (matches!(action, Operation::Details(_)) && self.details.is_none())
                    || (matches!(action, Operation::Content(_)) && self.content.is_none())
                {
                    return Err(UNSUPPORTED.into());
                }
                self.check_key(key)?;
                key.to_owned()
            }
        };
        Ok(HostHttpRequest::get(url))
    }

    pub fn response(
        &self,
        site: &impl Site,
        action: Operation<'_>,
    ) -> Result<HostHttpResponse, String> {
        self.validate()?;
        let mut request = site.request(self, action)?;
        self.check_key(&request.url)?;
        let destination = request.url.clone();
        site.headers(action, &mut request.headers)?;
        site.authorize(action, &mut request)?;
        if request.url != destination {
            return Err("factory.origin".into());
        }
        let response = site.send(&request)?;
        self.check_response(&destination, &response)?;
        Ok(response)
    }

    pub fn fetch_catalog(
        &self,
        site: &impl Site,
        browse: Browse<'_>,
        page: u32,
        filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        let response = self.response(site, Operation::Catalog(browse, page, filters))?;
        site.parse_catalog(self, browse, page, filters, &response)
    }
    pub fn fetch_details(&self, site: &impl Site, key: &str) -> Result<BookDetails, String> {
        let response = self.response(site, Operation::Details(key))?;
        site.parse_details(self, key, &response)
    }
    pub fn fetch_chapters(
        &self,
        site: &impl Site,
        key: &str,
        page: Option<u32>,
    ) -> Result<ChapterPage, String> {
        let response = self.response(site, Operation::Chapters(key, page))?;
        site.parse_chapters(self, key, page, &response)
    }
    pub fn fetch_content(
        &self,
        site: &impl Site,
        key: &str,
    ) -> Result<Vec<ChapterPageContent>, String> {
        let response = self.response(site, Operation::Content(key))?;
        site.parse_content(self, key, &response)
    }
}

/// Supply a definition alone, or override only the desired operations.
/// Delegate explicitly through Definition methods, never back into the same hook.
/// All HTTP, header, authentication and setting policy still belongs to the host.
pub trait Site: Sized {
    fn definition(&self) -> Definition<'_>;

    fn manifest(&self) -> SourceManifest {
        self.definition().manifest
    }
    fn listings(&self) -> Vec<Listing> {
        self.definition().listings()
    }
    fn filters(&self) -> Vec<FilterDef> {
        Vec::new()
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        self.definition()
            .fetch_catalog(self, Browse::Listing(id), page, filters)
    }
    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        self.definition()
            .fetch_catalog(self, Browse::Search(query), page, filters)
    }
    fn details(&self, key: &str) -> Result<BookDetails, String> {
        self.definition().fetch_details(self, key)
    }
    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        self.definition().fetch_chapters(self, key, page)
    }
    fn content(&self, key: &str) -> Result<Vec<ChapterPageContent>, String> {
        self.definition().fetch_content(self, key)
    }

    fn setting(&self, key: &str) -> Option<String> {
        settings::get(key)
    }
    fn order(&self, configured: Order) -> Order {
        configured
    }
    fn has_next(&self, page: &Page<'_>, count: usize, link: Option<&str>) -> Result<bool, String> {
        page.has_next(count, link)
    }
    fn image(
        &self,
        def: &Definition<'_>,
        document: &str,
        reference: &str,
        purpose: Use,
    ) -> Result<String, String> {
        def.link(document, reference, purpose)
    }
    fn request(
        &self,
        def: &Definition<'_>,
        action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        def.request(action)
    }
    fn headers(
        &self,
        _action: Operation<'_>,
        _headers: &mut BTreeMap<String, String>,
    ) -> Result<(), String> {
        Ok(())
    }
    fn authorize(
        &self,
        _action: Operation<'_>,
        _request: &mut HostHttpRequest,
    ) -> Result<(), String> {
        Ok(())
    }
    fn send(&self, request: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        use nextreader_source_sdk::capabilities::HTTP_V2;
        let capabilities = self.capabilities();
        if let Some(transport) = capabilities.iter().find(|c| HTTP_V2.matches(c)) {
            if transport.required || HTTP_V2.supported() {
                return self.scoped_request(request)?.send_text();
            }
            // An optional v2 fallback may issue only an anonymous read.
            if !matches!(request.method.as_str(), "GET" | "HEAD") || request.body.is_some() {
                return Err("source.unsupported".into());
            }
            let mut plain = request.clone();
            plain.use_cookies = false;
            return http::request(&plain);
        }
        http::request(request)
    }

    /// Keep the built-in parsers while customizing one approved v2 request.
    fn scoped_request(
        &self, request: &HostHttpRequest,
    ) -> Result<nextreader_source_sdk::host::request::Request, String> {
        Ok(nextreader_source_sdk::host::request::Request::from_text(request))
    }

    /// Parse only the supplied response. A JSON or hybrid site can replace
    /// any parser and still share the normal request path.
    fn parse_catalog(
        &self,
        def: &Definition<'_>,
        browse: Browse<'_>,
        page: u32,
        _filters: &[FilterValue],
        response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        def.parse_catalog(self, browse, page, response)
    }
    fn parse_details(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        def.parse_details(self, key, response)
    }
    fn parse_chapters(
        &self,
        def: &Definition<'_>,
        key: &str,
        page: Option<u32>,
        response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        def.parse_chapters(self, key, page, response)
    }
    fn parse_content(
        &self,
        def: &Definition<'_>,
        key: &str,
        response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        def.parse_content(self, key, response)
    }
    /// Optional contracts are independent of HTML parsing and of each other.
    /// Use export_extended_source!(Factory<YourSite>) to expose these hooks.
    fn capabilities(&self) -> Vec<Capability> {
        Vec::new()
    }
    fn updates(
        &self, _request: &nextreader_source_sdk::updates::Request,
    ) -> Result<nextreader_source_sdk::updates::Response, Failure> {
        Err(Failure::Unsupported)
    }
    fn work_page(&self, _request: &content::Request) -> Result<content::Page, Failure> {
        Err(Failure::Unsupported)
    }
    fn resolve(&self, request: &content::Request) -> Result<content::Page, Failure> {
        self.work_page(request)
    }
    fn discover(&self, _request: &discovery::Request) -> Result<discovery::Response, Failure> {
        Err(Failure::Unsupported)
    }
    fn dependencies(&self) -> Result<Vec<nextreader_source_sdk::dependencies::Requirement>, Failure> {
        Err(Failure::Unsupported)
    }
    fn accounts(&self) -> Result<Vec<nextreader_source_sdk::accounts::DeviceAccount>, Failure> {
        Err(Failure::Unsupported)
    }
    fn preference_schema(&self) -> Result<preferences::Schema, Failure> {
        Err(Failure::Unsupported)
    }

    /// No extension is advertised until the source explicitly opts in.
    fn media_advertisement(&self) -> Option<media::Advertisement> {
        None
    }
    fn media(&self, _request: &media::Request) -> Result<Vec<media::Item>, String> {
        Err("media.unsupported".into())
    }
    fn page_actions(&self) -> Vec<page::Action> {
        Vec::new()
    }

    /// Parse only the host-authorized page, never an ordinary fetch operation.
    fn page_details(&self, key: &str, response: &HostHttpResponse) -> Result<BookDetails, String> {
        let def = self.definition();
        def.validate()?;
        def.check_response(key, response)?;
        self.parse_details(&def, key, response)
    }
    fn page_chapters(&self, key: &str, response: &HostHttpResponse) -> Result<ChapterPage, String> {
        let def = self.definition();
        def.validate()?;
        def.check_response(key, response)?;
        let result = self.parse_chapters(&def, key, None, response)?;
        if result.has_next_page {
            return Err("page.incomplete".into());
        }
        Ok(result)
    }

    fn map_error(&self, _action: Operation<'_>, error: String) -> String {
        error
    }
}

/// Optional adapter for the existing v1 export macro. No new imports or wire types.
#[derive(Default)]
pub struct Factory<S>(pub S);

impl<S: Site> Factory<S> {
    fn run<T>(
        &self,
        action: Operation<'_>,
        invoke: impl FnOnce(&S) -> Result<T, String>,
    ) -> Result<T, String> {
        invoke(&self.0).map_err(|error| self.0.map_error(action, error))
    }
}

impl<S: Site + Default> Source for Factory<S> {
    fn manifest(&self) -> SourceManifest {
        self.0.manifest()
    }
    fn listings(&self) -> Vec<Listing> {
        self.0.listings()
    }
    fn filters(&self) -> Vec<FilterDef> {
        self.0.filters()
    }

    fn get_book_list(
        &self,
        id: &str,
        page: u32,
        filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        self.run(
            Operation::Catalog(Browse::Listing(id), page, filters),
            |s| s.list(id, page, filters),
        )
    }
    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        self.run(
            Operation::Catalog(Browse::Search(query), page, filters),
            |s| s.search(query, page, filters),
        )
    }
    fn get_book_details(&self, key: &str) -> Result<BookDetails, String> {
        self.run(Operation::Details(key), |s| s.details(key))
    }
    fn get_chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        self.run(Operation::Chapters(key, page), |s| s.chapters(key, page))
    }
    fn get_chapter_content(&self, key: &str) -> Result<Vec<ChapterPageContent>, String> {
        self.run(Operation::Content(key), |s| s.content(key))
    }
}

fn selected_book(key: &str, book: BookDetails) -> Result<BookDetails, String> {
    if book.key != key || book.title.trim().is_empty() {
        return Err("page.invalid".into());
    }
    Ok(book)
}

fn complete_chapters(result: ChapterPage) -> Result<ChapterPage, String> {
    if result.has_next_page
        || result.chapters.is_empty()
        || result.chapters.len() > MAX_ROWS
        || result
            .chapters
            .iter()
            .any(|c| c.title.trim().is_empty() || c.key.trim().is_empty())
    {
        return Err("page.incomplete".into());
    }
    unique(result.chapters.iter().map(|c| c.key.as_str()))?;
    Ok(result)
}

// Only the optional extended dispatch exposes these callbacks. Its SDK gate
// checks advertisements and version. The host checks approval and disables IO.
impl<S: Site + Default> ExtendedSource for Factory<S> {
    fn capabilities(&self) -> Vec<Capability> {
        self.0.capabilities()
    }
    fn updates(
        &self, request: &nextreader_source_sdk::updates::Request,
    ) -> Result<nextreader_source_sdk::updates::Response, Failure> {
        self.0.updates(request)
    }
    fn content(&self, request: &content::Request) -> Result<content::Page, Failure> {
        self.0.work_page(request)
    }
    fn resolve(&self, request: &content::Request) -> Result<content::Page, Failure> {
        self.0.resolve(request)
    }
    fn discovery(&self, request: &discovery::Request) -> Result<discovery::Response, Failure> {
        self.0.discover(request)
    }
    fn dependencies(&self) -> Result<Vec<nextreader_source_sdk::dependencies::Requirement>, Failure> {
        self.0.dependencies()
    }
    fn accounts(&self) -> Result<Vec<nextreader_source_sdk::accounts::DeviceAccount>, Failure> {
        self.0.accounts()
    }
    fn preferences(&self) -> Result<preferences::Schema, Failure> {
        self.0.preference_schema()
    }
    fn media_advertisement(&self) -> Option<media::Advertisement> {
        self.0.media_advertisement()
    }
    fn media(&self, request: &media::Request) -> Result<Vec<media::Item>, String> {
        self.0.media(request)
    }
    fn page_actions(&self) -> Vec<page::Action> {
        self.0.page_actions()
    }
    fn page_details(&self, key: &str, response: &HostHttpResponse) -> Result<BookDetails, String> {
        selected_book(key, self.0.page_details(key, response)?)
    }
    fn page_chapters(&self, key: &str, response: &HostHttpResponse) -> Result<ChapterPage, String> {
        complete_chapters(self.0.page_chapters(key, response)?)
    }
}

#[cfg(test)]
mod tests;

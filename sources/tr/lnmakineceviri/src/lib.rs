// Adapted from IReader-extensions, sources/multisrc/blogger.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    protocol::{
        BookDetails, BookPage, ChapterPage, ChapterPageContent, FilterValue, HostHttpRequest,
        HostHttpResponse, Listing, SourceManifest,
    },
};
use nextreader_template_blogger::{Blog, definition};
use nextreader_template_simple_html::factory::{Definition, Factory, Operation, Site};

const BLOG: Blog = Blog {
    id: "1120180805788899618",
    origin: "https://lnmakineceviri.blogspot.com",
};

#[derive(Default)]
pub struct LnMakineCeviri;

impl Site for LnMakineCeviri {
    fn definition(&self) -> Definition<'_> {
        definition(SourceManifest {
            id: "org.nextreader.tr.lnmakineceviri".into(),
            name: "Türkçe Novel Oku Makine Çeviri".into(),
            lang: "tr".into(),
            version: 1,
            nsfw: true,
            base_urls: vec![BLOG.origin.into(), "https://www.blogger.com".into()],
            supports_latest: false,
            description: "Makine çevirisi Türkçe roman serileri.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![Listing { id: "series".into(), label: "Seriler".into() }]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if id != "series" || !filters.is_empty() {
            return Err("source.unsupported".into());
        }
        BLOG.catalog(self, page, "")
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !filters.is_empty() {
            return Err("source.unsupported".into());
        }
        BLOG.catalog(self, page, query)
    }

    fn details(&self, key: &str) -> Result<BookDetails, String> {
        BLOG.details(self, key)
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        BLOG.chapters(self, key, page)
    }

    fn request(
        &self, def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        // Only a public post can be used as chapter content. The separate
        // blogger.com grant is restricted to fixed feed URLs in the template.
        let mut request = def.request(action)?;
        if !request.url.strip_prefix(BLOG.origin).is_some_and(|p| p.starts_with('/')) {
            return Err("source.permission".into());
        }
        request.use_cookies = false;
        request.allow_redirects = false;
        Ok(request)
    }

    fn parse_content(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        BLOG.content(self, def, key, response)
    }
}

export_extended_source!(Factory<LnMakineCeviri>);

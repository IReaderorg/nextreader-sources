// Adapted from IReader-extensions, sources/multisrc/mtlnovel.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::{
    capabilities::{CHAPTER_HTML, Capability},
    export_extended_source,
    page::Action,
    protocol::{
        BookDetails, BookPage, ChapterPage, ChapterPageContent, FilterValue, HostHttpRequest,
        HostHttpResponse, SourceManifest,
    },
};
use nextreader_template_mtlnovel as mtl;
use nextreader_template_simple_html::factory::{Browse, Definition, Factory, Operation, Site};

#[derive(Default)]
pub struct MtlNovelId;

impl Site for MtlNovelId {
    fn definition(&self) -> Definition<'_> {
        mtl::definition(SourceManifest {
            id: "org.nextreader.id.mtlnovelin".into(),
            name: "MTLNovel Indonesia".into(),
            lang: "id".into(),
            version: 1,
            nsfw: false,
            base_urls: vec!["https://id.mtlnovel.com".into()],
            supports_latest: true,
            description: "Novel terjemahan mesin dalam bahasa Indonesia dari MTLNovel.".into(),
        })
    }

    fn request(
        &self, def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let mut request = def.request(action)?;
        request.use_cookies = false;
        Ok(request)
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        // Chapter links are on the separate chapter-list document.
        vec![Action::BookDetails]
    }

    fn parse_catalog(
        &self, def: &Definition<'_>, browse: Browse<'_>, number: u32,
        _filters: &[FilterValue], response: &HostHttpResponse,
    ) -> Result<BookPage, String> {
        mtl::catalog(self, def, browse, number, response)
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        mtl::details(self, def, key, response)
    }

    fn chapters(&self, key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        mtl::chapter_list(self, &self.definition(), key, page)
    }

    fn parse_chapters(
        &self, def: &Definition<'_>, key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        mtl::chapters(self, def, key, response)
    }

    fn parse_content(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<ChapterPageContent>, String> {
        mtl::content(self, def, key, response)
    }
}

export_extended_source!(Factory<MtlNovelId>);

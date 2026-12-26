//! Dedicated extractors still implement the public Source and ExtendedSource
//! traits. Use these two helpers independently or supply both pieces directly.
use crate::capabilities::{CONTENT, Capability, EXTRACTOR, EXTRACTOR_ONLY};

/// Start an ExtendedSource::capabilities declaration for a dedicated service.
/// Extend it with RESOLVE and the specific host operations the service uses.
pub fn required() -> Vec<Capability> {
    vec![CONTENT.required(), EXTRACTOR.required(), EXTRACTOR_ONLY.required()]
}

/// Invoke inside impl Source next to manifest(). Dedicated extractors never
/// return listing data. The host enforces this independently of guest code.
#[macro_export]
macro_rules! extractor_catalog {
    () => {
        fn listings(&self) -> Vec<$crate::protocol::Listing> { Vec::new() }

        fn get_book_list(
            &self, _: &str, _: u32, _: &[$crate::protocol::FilterValue],
        ) -> Result<$crate::protocol::BookPage, String> {
            Err($crate::capabilities::Failure::Unsupported.into())
        }

        fn search(
            &self, _: &str, _: u32, _: &[$crate::protocol::FilterValue],
        ) -> Result<$crate::protocol::BookPage, String> {
            Err($crate::capabilities::Failure::Unsupported.into())
        }

        fn get_book_details(&self, _: &str) -> Result<$crate::protocol::BookDetails, String> {
            Err($crate::capabilities::Failure::Unsupported.into())
        }

        fn get_chapters(
            &self, _: &str, _: Option<u32>,
        ) -> Result<$crate::protocol::ChapterPage, String> {
            Err($crate::capabilities::Failure::Unsupported.into())
        }

        fn get_chapter_content(
            &self, _: &str,
        ) -> Result<Vec<$crate::protocol::ChapterPageContent>, String> {
            Err($crate::capabilities::Failure::Unsupported.into())
        }
    };
}

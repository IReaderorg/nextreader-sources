pub mod broadcast;
pub mod capabilities;
pub mod content;
pub mod accounts;
pub mod dependencies;
pub mod discovery;
pub mod updates;
mod extensions;
pub mod host;
pub mod media;
pub mod page;
pub mod protocol;
pub mod simple;
pub mod storyboard;

pub use extensions::{ExtendedSource, dispatch_extended};
#[doc(hidden)]
pub use extensions::{dispatch_extended_ireader, dispatch_ireader};

use protocol::{
    BookDetails, BookPage, ChapterPage, ChapterPageContent, FilterDef, FilterValue, Listing,
    SourceManifest, SourceRequest, SourceResponse,
};

pub trait Source: Default {
    fn manifest(&self) -> SourceManifest;

    fn listings(&self) -> Vec<Listing> {
        vec![Listing::popular(), Listing::latest()]
    }

    fn filters(&self) -> Vec<FilterDef> {
        Vec::new()
    }

    fn get_book_list(
        &self,
        listing_id: &str,
        page: u32,
        filters: &[FilterValue],
    ) -> Result<BookPage, String>;

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String>;

    fn get_book_details(&self, book_key: &str) -> Result<BookDetails, String>;

    fn get_chapters(&self, book_key: &str, page: Option<u32>) -> Result<ChapterPage, String>;

    fn get_chapter_content(&self, chapter_key: &str) -> Result<Vec<ChapterPageContent>, String>;
}

pub fn dispatch<S: Source>(input: &[u8]) -> Vec<u8> {
    let source = S::default();
    let response = match serde_json::from_slice::<SourceRequest>(input) {
        Ok(SourceRequest::Manifest) => SourceResponse::Manifest {
            manifest: source.manifest(),
        },
        Ok(SourceRequest::Listings) => SourceResponse::Listings {
            listings: source.listings(),
        },
        Ok(SourceRequest::Filters) => SourceResponse::Filters {
            filters: source.filters(),
        },
        Ok(SourceRequest::BookList {
            listing_id,
            page,
            filters,
        }) => match source.get_book_list(&listing_id, page, &filters) {
            Ok(page) => SourceResponse::BookPage { page },
            Err(message) => SourceResponse::Error { message },
        },
        Ok(SourceRequest::Search {
            query,
            page,
            filters,
        }) => match source.search(&query, page, &filters) {
            Ok(page) => SourceResponse::BookPage { page },
            Err(message) => SourceResponse::Error { message },
        },
        Ok(SourceRequest::BookDetails { book_key }) => match source.get_book_details(&book_key) {
            Ok(details) => SourceResponse::BookDetails { details },
            Err(message) => SourceResponse::Error { message },
        },
        Ok(SourceRequest::Chapters { book_key, page }) => {
            match source.get_chapters(&book_key, page) {
                Ok(page) => SourceResponse::ChapterPage { page },
                Err(message) => SourceResponse::Error { message },
            }
        }
        Ok(SourceRequest::ChapterContent { chapter_key }) => {
            match source.get_chapter_content(&chapter_key) {
                Ok(pages) => SourceResponse::ChapterContent { pages },
                Err(message) => SourceResponse::Error { message },
            }
        }
        Err(err) => SourceResponse::Error {
            message: format!("invalid source request: {err}"),
        },
    };
    serde_json::to_vec(&response).unwrap_or_else(|_| {
        br#"{"kind":"error","message":"failed to encode source response"}"#.to_vec()
    })
}

/// Exports the ABI v1 WASM entrypoint symbols for a `Source` implementation.
#[macro_export]
macro_rules! export_source {
    ($source_ty:ty) => {
        $crate::export_source!($source_ty, dispatch);
    };
    ($source_ty:ty, ireader_ids = [$($id:literal),+ $(,)?]) => {
        $crate::export_source!($source_ty, dispatch_ireader, &[$($id),+]);
    };
    ($source_ty:ty, $dispatch:ident $(, $arg:expr)*) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn nextreader_abi_version() -> u32 {
            $crate::protocol::ABI_VERSION
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn nextreader_alloc(len: i32) -> i32 {
            if len <= 0 {
                return 0;
            }
            let mut buf = Vec::<u8>::with_capacity(len as usize);
            let ptr = buf.as_mut_ptr();
            std::mem::forget(buf);
            ptr as i32
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn nextreader_dealloc(ptr: i32, len: i32) {
            if ptr == 0 || len <= 0 {
                return;
            }
            unsafe {
                let _ = Vec::from_raw_parts(ptr as *mut u8, 0, len as usize);
            }
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn nextreader_call(ptr: i32, len: i32) -> i64 {
            let input = if ptr == 0 || len <= 0 {
                &[][..]
            } else {
                unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
            };
            let mut output = $crate::$dispatch::<$source_ty>(input $(, $arg)*);
            output.shrink_to_fit();
            let out_ptr = output.as_mut_ptr() as i32;
            let out_len = output.len() as i32;
            std::mem::forget(output);
            $crate::protocol::pack_ptr_len(out_ptr, out_len)
        }
    };
}

/// Exports the same ABI for a source opting into media or supplied pages.
#[macro_export]
macro_rules! export_extended_source {
    ($source_ty:ty, ireader_ids = [$($id:literal),+ $(,)?]) => {
        $crate::export_source!($source_ty, dispatch_extended_ireader, &[$($id),+]);
    };
    ($source_ty:ty) => {
        $crate::export_source!($source_ty, dispatch_extended);
    };
}

pub mod preferences;
pub mod templates;
pub use templates::dispatch_variants;

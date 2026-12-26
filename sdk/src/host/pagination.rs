//! Optional continuation hints for the page-number based ABI 1 interface.
//! This store is volatile and scoped to the current source, not a settings
//! store. Use an operation-specific path with all search/filter parameters.
use serde::Serialize;

#[derive(Serialize)]
struct Request<'a> {
    op: &'static str,
    version: u8,
    path: &'a str,
    page: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    cursor: Option<&'a str>,
}

/// Page 1 invalidates the previous chain. A later page may miss after
/// eviction or a session change. Never guess a token or claim an end page.
pub fn resume(path: &str, page: u32) -> Result<Option<String>, String> {
    super::exchange(&Request { op: "pagination", version: 1, path, page, cursor: None })
}

/// Store only the continuation returned by the public page just read.
pub fn remember(path: &str, next_page: u32, cursor: &str) -> Result<(), String> {
    super::exchange(&Request {
        op: "pagination", version: 1, path, page: next_page, cursor: Some(cursor),
    })
}

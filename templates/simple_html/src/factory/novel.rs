//! Small, independent parsers for common novel site conventions. Each one
//! accepts a caller-selected node so sites can still control page structure.
use super::{Definition, Use};
use nextreader_source_sdk::host::html::Node;

/// Missing or unapproved artwork does not invalidate a readable book.
pub fn cover(
    def: &Definition<'_>,
    root: &Node,
    url: &str,
    selector: &str,
) -> Result<Option<String>, String> {
    let Some(image) = root.select_first(selector)? else { return Ok(None) };
    Ok(["data-src", "data-lazy-src", "data-original", "src"]
        .iter()
        .filter_map(|attr| image.attr(attr))
        .filter(|value| !value.trim().is_empty())
        .find_map(|value| def.link(url, value.trim(), Use::Cover).ok()))
}

/// A next anchor is a hint, never a request URL. Rebuild the next request
/// from the original search and filters. Reject cross-catalog and ambiguous
/// links even when another document origin is approved for the same source.
pub fn has_next(
    def: &Definition<'_>,
    doc: &Node,
    url: &str,
    selector: &str,
    parameter: &str,
    page: u32,
) -> Result<bool, String> {
    let next = page.max(1).checked_add(1).ok_or("factory.page")?.to_string();
    let path = url.split('?').next().unwrap_or(url).trim_end_matches('/');
    for node in doc.select(selector)? {
        let Some(href) = node.attr("href") else { continue };
        let raw = href.trim().split('#').next().unwrap_or_default();
        let Ok(link) = def.link(url, raw, Use::Page) else { continue };
        let Some((base, query)) = link.split_once('?') else { continue };
        if base.trim_end_matches('/') != path { continue; }
        let mut values = query.split('&').filter_map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (key == parameter).then_some(value)
        });
        if values.next() == Some(next.as_str()) && values.next().is_none() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Keep text from one element, including nested formatting.
pub fn text(root: &Node, selector: &str) -> Result<Option<String>, String> {
    Ok(root.select_first(selector)?
        .map(|node| node.text().trim().to_owned())
        .filter(|text| !text.is_empty()))
}

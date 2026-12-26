// Adapted from IReader-extensions. This Source Code Form is subject to
// the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was
// not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nextreader_source_sdk::{host::html::Node, protocol::BookItem, simple::encode_query_component};
use nextreader_template_simple_html::factory::novel::{cover, text};
use std::collections::BTreeSet;

pub(super) fn route<P: Profile>(
    browse: Browse<'_>, page: u32, filters: &[FilterValue],
) -> Result<String, String> {
    let n = page.max(1);
    if n > 100 { return Err("source.limit".into()); }
    let base = P::ORIGIN;
    let path = if n == 1 { String::new() } else { format!("page/{n}/") };
    let sort = match filters {
        [] => "latest",
        [filter] if filter.id == "sort" && sorts::<P>() => SORTS.iter()
            .find_map(|&(label, by)| (label == filter.value).then_some(by))
            .ok_or("factory.filter")?,
        _ => return Err("factory.filter".into()),
    };
    match browse {
        Browse::Listing("popular") if P::POPULAR && filters.is_empty() =>
            Ok(format!("{base}/{}/page/{n}/?m_orderby=views", P::ARCHIVE)),
        Browse::Listing("popular") | Browse::Listing("latest") if P::POPULAR && filters.is_empty() =>
            Ok(format!("{base}/{}/page/{n}/", P::ARCHIVE)),
        Browse::Listing("popular") | Browse::Listing("latest") if P::POPULAR =>
            Ok(format!("{base}/{}/page/{n}/?m_orderby={sort}", P::ARCHIVE)),
        Browse::Listing("latest") => {
            let url = format!("{base}/{}/{path}", P::ARCHIVE);
            Ok(if sorts::<P>() { format!("{url}?m_orderby={sort}") } else { url })
        }
        Browse::Search(query) => {
            let query = query.trim();
            if query.is_empty() || query.len() > 512 || query.chars().any(char::is_control) {
                return Err("factory.query".into());
            }
            let query = encode_query_component(query);
            let mut url = format!("{base}/{path}?s={query}&post_type=wp-manga");
            if P::INDEX == Index::WordPress {
                url.push_str("&op=&author=&artist=&release=&adult=");
            }
            if sort != "latest" { url.push_str(&format!("&m_orderby={sort}")); }
            Ok(url)
        }
        _ => Err("factory.unsupported".into()),
    }
}

pub fn catalog<P: Profile>(
    def: &Definition<'_>, browse: Browse<'_>, page: u32,
    filters: &[FilterValue], response: &HostHttpResponse,
) -> Result<BookPage, String> {
    let url = &response.final_url;
    let doc = Node::parse(&response.body)?;
    let rows = doc.select(".page-item-detail, .c-tabs-item__content")?;
    if rows.len() > 512 { return Err("source.limit".into()); }
    let mut books = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        let Some(link) = row.select_first(".post-title a[href], h3.h5 a[href]")? else { continue };
        let title = link.text().trim().to_owned();
        let href = link.attr("href").unwrap_or_default();
        let path = href.trim().split(['?', '#']).next().unwrap_or_default();
        let Ok(key) = def.link(url, path, Use::Page) else { continue };
        if !book::<P>(&key) || title.is_empty() || !seen.insert(key.clone()) { continue; }
        books.push(BookItem {
            key, title,
            author: text(&row, ".author-content a")?,
            cover_url: cover(def, &row, url, "img")?,
        });
    }
    if books.is_empty() && doc.select_first(".no-results, .no-posts, .no-result, .nothing-found")?.is_none() {
        return Err(invalid());
    }
    let mut has_next_page = false;
    if !books.is_empty() {
        let next = doc.select(".nav-previous a, link[rel=next], a.next.page-numbers, .navigation-ajax a.load-ajax")?;
        if !next.is_empty() {
            let target = route::<P>(browse, page.max(1) + 1, filters)?;
            let expected = target.split('?').next().unwrap_or_default();
            has_next_page = next.iter().any(|el| {
                el.attr("href").and_then(|href| def.link(url, href.trim(), Use::Page).ok())
                    .is_some_and(|href| href.split('?').next().unwrap_or_default().trim_end_matches('/')
                        == expected.trim_end_matches('/'))
            });
        }
    }
    Ok(BookPage { books, has_next_page })
}

pub fn details<P: Profile>(
    def: &Definition<'_>, key: &str, response: &HostHttpResponse,
) -> Result<BookDetails, String> {
    if !book::<P>(key) { return Err(invalid()); }
    let doc = Node::parse(&response.body)?;
    let title = text(&doc, ".post-title h1")?.ok_or_else(invalid)?;
    let author = doc.select_first(".author-content a")?.and_then(|el| {
        el.attr("title").filter(|s| !s.trim().is_empty()).or_else(|| Some(el.text()))
            .map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
    });
    let summary = ".description-summary .summary__content";
    let parts: Vec<_> = doc.select(".description-summary .summary__content p")?.into_iter()
        .map(|n| n.text().trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let description = if parts.is_empty() { text(&doc, summary)? } else { Some(parts.join("\n\n")) };
    let genres = doc.select(".genres-content a")?.into_iter()
        .map(|n| n.text().trim().to_owned()).filter(|s| !s.is_empty()).collect();
    Ok(BookDetails {
        key: key.to_owned(), title, author, description, genres,
        cover_url: cover(def, &doc, key, ".summary_image img")?,
        status: text(&doc, ".post-status .summary-content")?,
    })
}

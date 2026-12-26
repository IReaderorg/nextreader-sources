// Adapted from IReader-extensions, sources/multisrc/readnovelfull.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Includes the direct sources/en/libread metadata and catalog layout.

use crate::{INVALID, LIMIT, non_blank};
use nextreader_source_sdk::host::html::Node;
use nextreader_source_sdk::protocol::{BookDetails, BookItem, BookPage, FilterValue, HostHttpResponse};
use nextreader_template_simple_html::factory::{Browse, Definition, Operation, Site, Use};
use std::collections::BTreeSet;

fn field(node: &Node, css: Option<&str>) -> Result<Option<String>, String> {
    let Some(css) = css else { return Ok(None) };
    Ok(node.select_first(css)?.and_then(|item| non_blank(item.text())))
}

fn cover(
    site: &impl Site, def: &Definition<'_>, url: &str, node: &Node, selector: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(css) = selector else { return Ok(None) };
    let Some(image) = node.select_first(css)? else { return Ok(None) };
    // A blocked CDN cover must not hide an otherwise readable book.
    Ok(["data-src", "src"].into_iter().find_map(|name| {
        let raw = image.attr(name).and_then(non_blank)?;
        site.image(def, url, &raw, Use::Cover).ok()
    }))
}

pub fn catalog(
    site: &impl Site, def: &Definition<'_>, browse: Browse<'_>, page: u32,
    filters: &[FilterValue], response: &HostHttpResponse,
) -> Result<BookPage, String> {
    let cards = def.cards.as_ref().ok_or(INVALID)?;
    let doc = Node::parse(&response.body)?;
    let rows = doc.select(cards.rows.row)?;
    if rows.len() > 512 {
        return Err(LIMIT.into());
    }
    let url = &response.final_url;
    let mut books = Vec::new();
    let mut seen = BTreeSet::new();
    for row in rows {
        let Some(link) = row.select_first(cards.rows.link.ok_or(INVALID)?)? else { continue };
        let Some(raw) = link.attr("href").and_then(non_blank) else { continue };
        let key = def.link(url, &raw, Use::Page)?;
        if !seen.insert(key.clone()) {
            continue;
        }
        let title = field(&row, cards.rows.title)?
            .or_else(|| link.attr("title").and_then(non_blank))
            .or_else(|| non_blank(link.text()))
            .ok_or(INVALID)?;
        if title.len() > 2048 {
            return Err(LIMIT.into());
        }
        books.push(BookItem {
            key,
            title,
            author: field(&row, cards.author)?,
            cover_url: cover(site, def, url, &row, cards.cover)?,
        });
    }
    if books.is_empty()
        && doc.select_first(".archive, .col-content, .list-novel, .ul-list1, .no-results")?.is_none()
    {
        return Err(INVALID.into());
    }
    // Both search endpoints accept one query and no page parameter. For
    // listings, only follow a link matching our own next route exactly.
    let mut has_next_page = false;
    if matches!(browse, Browse::Listing(_)) && !books.is_empty() && page < 100 {
        match site.request(def, Operation::Catalog(browse, page + 1, filters)) {
            Ok(next) => {
                has_next_page = doc.select(".pagination a, .pages a, .page a, a[rel=next]")?
                    .into_iter().filter_map(|a| a.attr("href"))
                    .any(|href| def.link(url, &href, Use::Page).is_ok_and(|link| link == next.url));
            }
            Err(error) if error == "factory.page" => {}
            Err(error) => return Err(error),
        }
    }
    Ok(BookPage { books, has_next_page })
}

pub fn details(
    site: &impl Site, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
) -> Result<BookDetails, String> {
    let rules = def.details.as_ref().ok_or(INVALID)?;
    let doc = Node::parse(&response.body)?;
    let title = field(&doc, Some(rules.title))?.ok_or(INVALID)?;
    let author = field(&doc, Some(rules.author.unwrap_or(
        ".info span[title=Author], .info a[href*=author], span.author, dt[title=Author] + dd",
    )))?;
    let description = field(&doc, rules.summary)?;
    if title.len() > 2048 || author.as_ref().is_some_and(|s| s.len() > 2048)
        || description.as_ref().is_some_and(|s| s.len() > 256 * 1024)
    {
        return Err(LIMIT.into());
    }
    let status = field(&doc, Some(".info span[title=Status], .info span.status, dt[title=Status] + dd"))?
        .and_then(|value| {
            let lower = value.to_ascii_lowercase();
            if lower.contains("ongoing") {
                Some("Ongoing".into())
            } else if lower.contains("complete") {
                Some("Completed".into())
            } else if lower.contains("hiatus") {
                Some("Hiatus".into())
            } else {
                None
            }
        });
    let mut genre_nodes = doc.select(
        ".info span[title=Genre] a, .info a[href*=genre], .genres a, dt[title=Genre] + dd a",
    )?;
    if genre_nodes.is_empty() {
        genre_nodes = doc.select("dt[title=Genre] + dd")?;
    }
    let mut genres = Vec::new();
    for node in genre_nodes {
        for genre in node.text().split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if genre.len() > 256 || genres.len() >= 128 {
                return Err(LIMIT.into());
            }
            if !genres.iter().any(|g: &String| g.eq_ignore_ascii_case(genre)) {
                genres.push(genre.to_owned());
            }
        }
    }
    Ok(BookDetails {
        key: key.to_owned(),
        title,
        author,
        description,
        cover_url: cover(site, def, key, &doc, rules.cover)?,
        status,
        genres,
    })
}

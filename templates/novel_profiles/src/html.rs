// Adapted from the public novel sources in IReader-extensions.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

pub fn field(row: &[Option<String>], index: usize) -> &str {
    row.get(index).and_then(Option::as_deref).unwrap_or_default().trim()
}

pub fn attr(doc: &Node, css: &str, name: &str) -> R<Option<String>> {
    Ok(doc.select_first(css)?.and_then(|n| n.attr(name)).and_then(|s| optional(&s)))
}

pub fn values(doc: &Node, css: &str) -> R<Vec<String>> {
    if css.is_empty() { return Ok(Vec::new()); }
    Ok(doc.select(css)?.into_iter().filter_map(|n| optional(&n.text())).collect())
}

pub fn artwork<P: Profile>(doc: &Node, css: &str) -> R<Option<String>> {
    if css.is_empty() { return Ok(None); }
    let Some(node) = doc.select_first(css)? else { return Ok(None) };
    Ok(["data-src", "data-lazy-src", "data-original", "src", "content"].iter()
        .filter_map(|key| node.attr(key)).find_map(|s| P::cover(&s)))
}

pub fn cards<P: Profile>(
    html: &str, rows: &str, link: &str, title: &str, image: &str,
) -> R<Vec<BookItem>> {
    let fields = [
        (link, "href"), (title, ""), (image, "data-src"), (image, "data-lazy-src"),
        (image, "data-original"), (image, "src"), (link, "title"),
    ];
    let mut books = Vec::new();
    for row in utilities::html_rows(html, rows, &fields, 512)? {
        let Ok(key) = P::key(field(&row, 0)) else { continue };
        let Some(title) = optional(field(&row, 1)).or_else(|| optional(field(&row, 6))) else {
            continue;
        };
        let cover_url = (2..=5).find_map(|n| P::cover(field(&row, n)));
        books.push(BookItem { key, title, author: None, cover_url });
    }
    Ok(books)
}

#[derive(Default)]
pub struct Info<'a> {
    pub title: &'a str,
    pub author: &'a str,
    pub summary: &'a str,
    pub genres: &'a str,
    pub cover: &'a str,
    pub state: &'a str,
}

pub fn details<P: Profile>(key: &str, html: &str, css: Info<'_>) -> R<BookDetails> {
    let doc = Node::parse(html)?;
    let value = |sel: &str| if sel.is_empty() { Ok(None) } else { text(&doc, sel) };
    let title = value(css.title)?.or(attr(&doc, "meta[property='og:title']", "content")?)
        .ok_or(INVALID)?;
    Ok(BookDetails {
        key: key.to_owned(),
        title,
        author: value(css.author)?,
        description: optional(&values(&doc, css.summary)?.join("\n\n")),
        cover_url: artwork::<P>(&doc, css.cover)?,
        status: value(css.state)?.as_deref().and_then(status),
        genres: values(&doc, css.genres)?,
    })
}

pub fn anchors<P: Profile>(html: &str, rows: &str, link: &str, title: &str) -> R<Vec<ChapterItem>> {
    let fields = [(link, "href"), (title, ""), (link, "title"), ("time", "datetime")];
    let mut chapters = Vec::new();
    let mut times = Vec::new();
    for row in utilities::html_rows(html, rows, &fields, 10_000)? {
        let href = field(&row, 0);
        if href.is_empty() || href.starts_with('#') { continue; }
        let key = P::key(href)?;
        let title = optional(field(&row, 1)).or_else(|| optional(field(&row, 2))).ok_or(INVALID)?;
        chapters.push(ChapterItem { key, title, number: None, date_upload: None });
        times.push(field(&row, 3).to_owned());
    }
    dates(&mut chapters, &times, None)?;
    Ok(chapters)
}

pub fn project<P: Profile>(key: &str, html: &str, skip: &str) -> R<Vec<Part>> {
    if html.trim().is_empty() { return Err(OFFLINE.into()); }
    utilities::chapter(html, key, skip, &[P::BASE])
}

pub fn body<P: Profile>(key: &str, html: &str, roots: &[&str], heading: &str, skip: &str)
    -> R<Vec<Part>>
{
    let doc = Node::parse(html)?;
    if doc.select_first(".chapter-locked, .locked-chapter, .paywall, .chapter-paywall")?.is_some() {
        return Err(LOCKED.into());
    }
    for selector in roots {
        let Some(root) = doc.select_first(selector)? else { continue };
        let mut pages = project::<P>(key, &root.outer_html(), skip)?;
        if !heading.is_empty() && let Some(title) = text(&doc, heading)?
            && !matches!(pages.first(), Some(Part::Text { text }) if text == &title)
        {
            pages.insert(0, Part::Text { text: title });
        }
        return Ok(pages);
    }
    Err(OFFLINE.into())
}

pub fn decode_slug(slug: &str) -> Option<String> {
    let mut buffer = Vec::new();
    let mut bytes = slug.bytes();
    while let Some(b) = bytes.next() {
        let c = match b {
            b'%' => {
                let high = (bytes.next()? as char).to_digit(16)?;
                let low = (bytes.next()? as char).to_digit(16)?;
                (high * 16 + low) as u8
            }
            b'-' => b' ',
            _ => b,
        };
        buffer.push(c);
    }
    optional(&String::from_utf8(buffer).ok()?)
}

pub fn selected<P: Profile>(key: &str, doc: &Node, css: &str, skip: &str) -> R<Vec<Part>> {
    let mut fragment = String::new();
    for row in doc.select(css)? {
        let html = row.outer_html();
        if fragment.len() + html.len() > 2 * 1024 * 1024 { return Err(LIMIT.into()); }
        fragment.push_str(&html);
    }
    project::<P>(key, &fragment, skip)
}

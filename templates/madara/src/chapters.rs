// Adapted from IReader-extensions. This Source Code Form is subject to
// the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was
// not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nextreader_source_sdk::{
    host::{html::Node, utilities},
    protocol::ChapterItem,
};
use nextreader_template_simple_html::factory::novel::has_next;
use std::collections::BTreeSet;

pub(super) fn form(url: String, data: &str) -> HostHttpRequest {
    let mut request = HostHttpRequest::post(url, data);
    request.headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
    request.allow_redirects = false;
    request.use_cookies = false;
    request
}

fn challenge(status: u16) -> Result<(), String> {
    match status {
        401 => Err(Failure::Authentication.into()),
        403 => Err(Failure::Permission.into()),
        429 => Err(Failure::RateLimited.into()),
        500..=599 => Err(Failure::Unavailable.into()),
        _ => Ok(()),
    }
}

pub(super) fn fetch<P: Profile>(
    site: &Madara<P>, key: &str, page: Option<u32>,
) -> Result<ChapterPage, String> {
    let def = site.definition();
    let action = Operation::Chapters(key, page);
    let response = def.response(site, action)?;
    if P::INDEX == Index::WordPress {
        let doc = Node::parse(&response.body)?;
        let id = doc.select_first(".rating-post-id")?.and_then(|el| el.attr("value"))
            .filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_digit()));
        if let Some(id) = id {
            let body = format!("action=manga_get_chapters&manga={id}");
            for path in ["/wp-admin/admin-ajax.php", "/ajax/chapters/"] {
                let url = def.link(key, path, Use::Page)?;
                let mut req = form(url.clone(), &body);
                site.headers(action, &mut req.headers)?;
                site.authorize(action, &mut req)?;
                if req.url != url { return Err(Failure::Permission.into()); }
                let index = site.send(&req)?;
                challenge(index.status)?;
                if index.final_url != url { return Err(invalid()); }
                if matches!(index.status, 404 | 405) || (index.status == 200
                    && matches!(index.body.trim(), "" | "0" | "-1")) { continue; }
                def.check_response(&url, &index)?;
                let page = Node::parse(&index.body)?;
                if page.select_first("li.wp-manga-chapter")?.is_some() {
                    return site.parse_chapters(&def, key, Some(1), &index);
                }
            }
        }
    }
    site.parse_chapters(&def, key, page, &response)
}

pub(super) fn complete_index(body: &str) -> Result<(), String> {
    let doc = Node::parse(body)?;
    if doc.select_first(".chapter-listing .load-more, .listing-chapters_wrap .load-ajax, #manga-chapters-holder:empty, .chapter-listing [aria-busy=true], .lcp_prevlink[href], .lcp_nextlink[href]")?.is_some() {
        return Err("page.incomplete".into());
    }
    Ok(())
}

pub fn chapter_rows<P: Profile>(
    def: &Definition<'_>, key: &str, page: u32, response: &HostHttpResponse,
) -> Result<ChapterPage, String> {
    if !book::<P>(key) || !(1..=100).contains(&page) { return Err(invalid()); }
    let html = &response.body;
    let lcp = P::INDEX == Index::ListCategoryPosts;
    let (selector, link) = if lcp {
        ("ul[id^=lcp_instance_] > li > a[href]", "")
    } else {
        ("li.wp-manga-chapter:not(.locked):not(.premium)", "a[href]")
    };
    let mut chapters = Vec::new();
    let mut dates = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |href: String, name: String, date: String| -> Result<(), String> {
        let title = name.trim().to_owned();
        if title.is_empty() || href.trim().is_empty() { return Err(invalid()); }
        let url = def.link(key, href.trim(), Use::Page)?;
        let prefix = format!("{}/", key.trim_end_matches('/'));
        let alternate = prefix.replacen(&format!("/{}/", P::BOOK), &format!("/{}/", P::CHAPTER), 1);
        if !chapter::<P>(&url) || (!lcp && !url.starts_with(&prefix) && !url.starts_with(&alternate)) {
            return Err(invalid());
        }
        if seen.insert(url.clone()) {
            let number = title.split(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ','))
                .find(|s| s.as_bytes().first().is_some_and(u8::is_ascii_digit))
                .and_then(|s| s.trim_end_matches(['.', ',']).replace(',', ".").parse::<f32>().ok())
                .filter(|n| n.is_finite());
            chapters.push(ChapterItem { key: url, title, number, date_upload: None });
            dates.push(date);
        }
        Ok(())
    };
    if HTML_ROWS.supported() {
        let fields = [(link, "href"), (link, ""), ("time", "datetime"), (".chapter-release-date, i", ""), (".fa-lock", "")];
        for mut row in utilities::html_rows(html, selector, &fields, 10_000)? {
            if row.len() != fields.len() { return Err(invalid()); }
            if row[4].is_some() { continue; }
            let date = row[2].take().or_else(|| row[3].take()).unwrap_or_default();
            add(row[0].take().ok_or_else(invalid)?, row[1].take().ok_or_else(invalid)?, date)?;
        }
    } else {
        for row in Node::parse(html)?.select(selector)? {
            let mut date = None;
            let anchor = if lcp { row } else {
                if row.select_first(".fa-lock")?.is_some() { continue; }
                date = row.select_first("time")?.and_then(|time| time.attr("datetime"));
                if date.is_none() {
                    date = row.select_first(".chapter-release-date, i")?.map(|node| node.text());
                }
                row.select_first(link)?.ok_or_else(invalid)?
            };
            add(anchor.attr("href").ok_or_else(invalid)?, anchor.text(), date.unwrap_or_default())?;
        }
    }
    if chapters.is_empty() { return Err(Failure::Unavailable.into()); }
    if DATES.supported() && dates.iter().any(|d| !d.is_empty()) {
        let texts = dates.iter().map(|d| if d.len() <= 128 { d.as_str() } else { "" }).collect::<Vec<_>>();
        let reference = response.headers.iter()
            .find_map(|(name, value)| name.eq_ignore_ascii_case("date").then_some(value.as_str()));
        for (row, date) in chapters.iter_mut().zip(utilities::dates(&texts, reference)?) {
            row.date_upload = date;
        }
    }
    let mut has_next_page = false;
    if lcp {
        let doc = Node::parse(html)?;
        if doc.select_first("a.lcp_nextlink[href]")?.is_some() {
            if !has_next(def, &doc, key, "a.lcp_nextlink[href]", "lcp_page0", page)? {
                return Err("page.incomplete".into());
            }
            has_next_page = true;
        }
    } else if P::INDEX != Index::Archive {
        chapters.reverse();
    }
    Ok(ChapterPage { chapters, has_next_page })
}

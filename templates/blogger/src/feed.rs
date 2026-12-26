// Adapted from IReader-extensions, sources/multisrc/blogger.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use crate::{INVALID, LIMIT, search_key};
use nextreader_source_sdk::protocol::HostHttpRequest;
use nextreader_template_simple_html::factory::{Definition, Site};
use serde::Deserialize;

#[derive(Default, Deserialize)]
pub(super) struct Field {
    #[serde(rename = "$t")]
    pub value: String,
}

#[derive(Deserialize)]
struct Link {
    rel: String,
    href: String,
}

#[derive(Deserialize)]
pub(super) struct Category {
    pub term: String,
}

#[derive(Deserialize)]
pub(super) struct Thumbnail {
    pub url: String,
}

#[derive(Deserialize)]
pub(super) struct Entry {
    pub title: Field,
    #[serde(default)]
    pub content: Field,
    #[serde(default)]
    pub summary: Field,
    #[serde(default)]
    pub category: Vec<Category>,
    #[serde(default)]
    link: Vec<Link>,
    #[serde(rename = "media$thumbnail")]
    pub thumbnail: Option<Thumbnail>,
}

impl Entry {
    pub fn article(&self) -> &str {
        self.link.iter().find(|l| l.rel == "alternate").map_or("", |l| l.href.as_str())
    }

    pub fn book_title(&self) -> &str {
        let title = self.title.value.trim();
        title.strip_suffix(" - Tanıtım").unwrap_or(title)
    }

    pub fn label(&self) -> &str {
        let title = self.book_title();
        let needle = search_key(title);
        self.category.iter().map(|c| c.term.as_str())
            .find(|t| search_key(t) == needle).unwrap_or(title)
    }
}

#[derive(Deserialize)]
struct Document {
    feed: Feed,
}

#[derive(Deserialize)]
struct Feed {
    #[serde(rename = "openSearch$totalResults")]
    total: Field,
    #[serde(rename = "openSearch$startIndex")]
    start: Field,
    #[serde(default)]
    entry: Vec<Entry>,
}

// One response at a time. Blogger may return fewer entries than advertised
// by its next link. Advance only by the actual row count, including duplicates.
pub(super) fn visit(
    site: &impl Site, def: &Definition<'_>, path: &str,
    mut receive: impl FnMut(Entry) -> Result<(), String>,
) -> Result<(), String> {
    let mut start = 1;
    let mut expected = None;
    let mut remaining = 16 * 1024 * 1024_usize;
    for _ in 0..48 {
        let url = format!("{path}&max-results=150&start-index={start}");
        let mut request = HostHttpRequest::get(&url);
        request.use_cookies = false;
        request.allow_redirects = false;
        let reply = site.send(&request)?;
        def.check_response(&url, &reply)?;
        remaining = remaining.checked_sub(reply.body.len()).ok_or(LIMIT)?;
        let Document { feed } = serde_json::from_str(&reply.body).map_err(|_| INVALID)?;
        let total = feed.total.value.parse::<usize>().map_err(|_| INVALID)?;
        if total > 4096 || feed.entry.len() > 150 {
            return Err(LIMIT.into());
        }
        if feed.start.value.parse::<usize>().ok() != Some(start)
            || expected.is_some_and(|count| count != total)
            || (feed.entry.is_empty() && total != 0)
            || start - 1 + feed.entry.len() > total
        {
            return Err(INVALID.into());
        }
        expected = Some(total);
        start += feed.entry.len();
        for entry in feed.entry {
            if entry.title.value.len() > 2048 || entry.category.len() > 128
                || entry.category.iter().any(|c| c.term.len() > 512)
            {
                return Err(LIMIT.into());
            }
            receive(entry)?;
        }
        if start > total {
            return Ok(());
        }
    }
    Err(LIMIT.into())
}

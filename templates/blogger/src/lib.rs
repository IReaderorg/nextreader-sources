// Adapted from IReader-extensions, sources/multisrc/blogger.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Optional Turkish Blogger defaults for the public Seri and Bölüm feeds.
mod feed;

use feed::{Entry, visit};
use nextreader_source_sdk::{
    capabilities::CHAPTER_HTML,
    host::{html::Node, utilities},
    protocol::{
        BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent as Part,
        HostHttpResponse, SourceManifest,
    },
    simple::encode_query_component,
};
use nextreader_template_simple_html::factory::{Content, Definition, Media, Site, Use};
use std::collections::BTreeSet;

const INVALID: &str = "source.invalid_response";
const LIMIT: &str = "source.limit";

pub struct Blog {
    pub id: &'static str,
    pub origin: &'static str,
}

pub fn definition(manifest: SourceManifest) -> Definition<'static> {
    let mut def = Definition::custom(manifest);
    def.cover_origins = &["https://blogger.googleusercontent.com"];
    def.content = Some(Content { selector: "#ceviri p, #ceviri img", media: Media::Mixed });
    def
}

fn search_key(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()).collect()
}

fn non_blank(text: String) -> Option<String> {
    let clean = text.trim();
    (!clean.is_empty()).then(|| clean.to_owned())
}

fn chapter_number(title: &str) -> Option<f32> {
    let folded = title.to_lowercase();
    let raw = folded.split_once("bölüm")?.1.trim_start();
    let number: String = raw.chars()
        .take_while(|c| c.is_ascii_digit() || matches!(*c, ',' | '.')).collect();
    number.trim_end_matches([',', '.']).replace(',', ".")
        .parse::<f32>().ok().filter(|n| n.is_finite())
}

impl Blog {
    fn series_url(&self) -> String {
        format!("https://www.blogger.com/feeds/{}/posts/default/-/Seri?alt=json", self.id)
    }

    fn key(&self, raw: &str, def: &Definition<'_>) -> Option<String> {
        let path = raw.split(['?', '#']).next()?.trim();
        let upgraded = path.strip_prefix("http://").map(|rest| format!("https://{rest}"));
        let url = upgraded.as_deref().unwrap_or(path);
        if !url.strip_prefix(self.origin)?.starts_with('/') {
            return None;
        }
        def.link(self.origin, url, Use::Page).ok()
    }

    pub fn catalog(&self, site: &impl Site, page: u32, query: &str) -> Result<BookPage, String> {
        if query.len() > 1024 {
            return Err(LIMIT.into());
        }
        let mut books = Vec::new();
        if page > 1 {
            return Ok(BookPage { books, has_next_page: false });
        }
        let def = site.definition();
        let query = search_key(query);
        let mut seen = BTreeSet::new();
        visit(site, &def, &self.series_url(), |item| {
            let Some(key) = self.key(item.article(), &def) else { return Ok(()) };
            let title = item.book_title();
            if title.is_empty() || !search_key(title).contains(&query) || !seen.insert(key.clone()) {
                return Ok(());
            }
            if books.len() >= 512 {
                return Err(LIMIT.into());
            }
            let info = metadata(item, key, site, &def)?;
            books.push(BookItem {
                key: info.key, title: info.title, author: info.author, cover_url: info.cover_url,
            });
            Ok(())
        })?;
        Ok(BookPage { books, has_next_page: false })
    }

    fn series(&self, site: &impl Site, key: &str) -> Result<(String, Entry), String> {
        let def = site.definition();
        let key = self.key(key, &def).ok_or("source.permission")?;
        let mut found = None;
        visit(site, &def, &self.series_url(), |item| {
            if found.is_none() && self.key(item.article(), &def).as_ref() == Some(&key) {
                found = Some(item);
            }
            Ok(())
        })?;
        Ok((key, found.ok_or("source.removed")?))
    }

    pub fn details(&self, site: &impl Site, key: &str) -> Result<BookDetails, String> {
        let (key, entry) = self.series(site, key)?;
        metadata(entry, key, site, &site.definition())
    }

    pub fn chapters(
        &self, site: &impl Site, key: &str, page: Option<u32>,
    ) -> Result<ChapterPage, String> {
        if page.unwrap_or(1) != 1 {
            return Err("factory.page".into());
        }
        let (_, series) = self.series(site, key)?;
        let label = series.label();
        if label.is_empty() || label.len() > 512 || matches!(label, "." | "..") {
            return Err(INVALID.into());
        }
        let path = format!(
            "https://www.blogger.com/feeds/{}/posts/summary/-/{}/B%C3%B6l%C3%BCm?alt=json&orderby=published",
            self.id, encode_query_component(label),
        );
        let def = site.definition();
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut bytes = 0;
        visit(site, &def, &path, |entry| {
            let Some(key) = self.key(entry.article(), &def) else { return Ok(()) };
            let Some(title) = non_blank(entry.title.value) else { return Ok(()) };
            if seen.insert(key.clone()) {
                bytes += title.len() + key.len();
                if bytes > 1024 * 1024 {
                    return Err(LIMIT.into());
                }
                let number = chapter_number(&title);
                chapters.push(ChapterItem { key, title, number, date_upload: None });
            }
            Ok(())
        })?;
        if chapters.is_empty() {
            return Err(INVALID.into());
        }
        Ok(ChapterPage { chapters, has_next_page: false })
    }

    pub fn content(
        &self, site: &impl Site, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        let body = doc.select_first("#ceviri")?.ok_or(INVALID)?;
        if body.select_first("p, br, img, div, script, style, ins, select, iframe")?.is_none() {
            let lines: Vec<_> = body.text().lines().map(str::trim).filter(|s| !s.is_empty())
                .take(4097).map(|s| Part::Text { text: s.to_owned() }).collect();
            if lines.len() > 4096 {
                return Err(LIMIT.into());
            }
            if lines.is_empty() {
                return Err(INVALID.into());
            }
            return Ok(lines);
        }
        if CHAPTER_HTML.supported() {
            return utilities::chapter(&body.outer_html(), key, "ins, select", &[self.origin]);
        }
        if body.select_first("p script, p style, p ins, p select, p iframe")?.is_some() {
            return Err("source.unsupported".into());
        }
        def.parse_content(site, key, response)
    }
}

fn metadata(
    entry: Entry, key: String, site: &impl Site, def: &Definition<'_>,
) -> Result<BookDetails, String> {
    let title = non_blank(entry.book_title().to_owned()).ok_or(INVALID)?;
    let html = if entry.content.value.trim().is_empty() {
        &entry.summary.value
    } else {
        &entry.content.value
    };
    let doc = Node::parse(html)?;
    let author = doc.select_first("#tauther")?.and_then(|a| non_blank(a.text()));
    let description = non_blank(
        doc.select_first("#syn_bod")?.map_or_else(|| doc.text(), |s| s.text()),
    );
    let src = doc.select_first("img[src]")?.and_then(|n| n.attr("src"));
    let cover_url = src.as_deref().into_iter().chain(entry.thumbnail.as_ref().map(|t| t.url.as_str()))
        .find_map(|raw| site.image(def, &key, raw, Use::Cover).ok());
    let label = entry.label();
    let mut genres = Vec::new();
    let mut status = None;
    for category in &entry.category {
        match category.term.as_str() {
            "Tamamlandı" => status = Some("Completed".into()),
            "Devam Ediyor" if status.is_none() => status = Some("Ongoing".into()),
            "" | "Devam Ediyor" | "Novel" | "Seri" | "Series" => {}
            term if term != label => genres.push(term.to_owned()),
            _ => {}
        }
    }
    Ok(BookDetails { key, title, author, description, cover_url, status, genres })
}

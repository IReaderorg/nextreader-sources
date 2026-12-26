// Adapted from IReader-extensions, sources/en/kaystls.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_novel_pages::*;
use nextreader_template_simple_html::factory::Factory;

const ORIGIN: &str = "https://kaystls.site";
const PARAGRAPHS: &str = ".entry-content .wp-block-column > p.wp-block-paragraph";

#[derive(Default)]
pub struct KaysTranslations;

impl Site for KaysTranslations {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: "org.nextreader.en.kaystls".into(), name: "Kay's Translations".into(),
            lang: "en".into(), version: 1, nsfw: false,
            base_urls: vec![ORIGIN.into()],
            supports_latest: true, description: "Read novels from Kay's Translations.".into(),
        })
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![CHAPTER_HTML.optional()]
    }

    fn page_actions(&self) -> Vec<Action> {
        vec![Action::BookDetails, Action::Chapters]
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing { id: "popular".into(), label: "Popular".into() },
            Listing { id: "latest".into(), label: "Latest free chapters".into() },
        ]
    }

    fn list(&self, id: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if !matches!(id, "popular" | "latest") { return Err(UNSUPPORTED.into()); }
        self.browse(id, page, "", filters)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        if query.len() > 1024 { return Err(LIMIT.into()); }
        self.browse("popular", page, query.trim(), filters)
    }

    fn send(&self, req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        send(req)
    }

    fn request(
        &self, _def: &Definition<'_>, action: Operation<'_>,
    ) -> Result<HostHttpRequest, String> {
        let key = match action {
            Operation::Details(key) | Operation::Content(key) => key,
            Operation::Chapters(key, None | Some(1)) => key,
            _ => return Err(UNSUPPORTED.into()),
        };
        Ok(request(&public_key(ORIGIN, key)?, None))
    }

    fn parse_details(
        &self, def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&response.body)?;
        let mut paragraphs = Vec::new();
        for p in doc.select(PARAGRAPHS)? {
            if p.select_first("a[href*='novelupdates.com']")?.is_none() {
                paragraphs.push(p.text().trim().to_owned());
            }
        }
        Ok(BookDetails {
            key: key.to_owned(),
            title: text(&doc, ".entry-content .wp-block-column > h1")?.ok_or(INVALID)?,
            cover_url: cover(def, &doc, key, ".entry-content .wp-block-cover img")?,
            description: clean(&paragraphs.join("\n")), status: status(string(&toc(&doc)?["statusKey"])),
            author: None, genres: Vec::new(),
        })
    }

    fn parse_chapters(
        &self, _def: &Definition<'_>, _key: &str, _page: Option<u32>, response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        let data = toc(&Node::parse(&response.body)?)?;
        let locked = usize::try_from(data["numLocked"].as_u64().ok_or(INVALID)?).map_err(|_| LIMIT)?;
        let mut rows = Vec::new();
        for row in array(&data["chapters"])? {
            let ts = row["ts"].as_i64().ok_or(INVALID)?;
            let id = row["id"].as_u64().ok_or(INVALID)?;
            rows.push(((ts, id), row));
        }
        rows.sort_by_key(|row| row.0);
        rows.truncate(rows.len().checked_sub(locked).ok_or(INVALID)?);
        if rows.is_empty() && locked > 0 { return Err(PAID.into()); }
        let mut seen = std::collections::BTreeSet::new();
        let mut list = Vec::new();
        for ((ts, _), row) in rows {
            let key = public_key(ORIGIN, string(&row["href"]))?;
            if !seen.insert(key.clone()) { continue; }
            let n = list.len() + 1;
            let mut title = clean(&string(&row["title"]).replace("&nbsp;", " "))
                .unwrap_or_else(|| format!("Chapter {n}"));
            let lower = key.to_ascii_lowercase();
            if let Some((volume, tail)) = lower.split("/v").skip(1).find_map(|s| s.split_once('c'))
                && !volume.is_empty() && volume.bytes().all(|c| c.is_ascii_digit())
                && tail.starts_with(|c: char| c.is_ascii_digit())
                && !title.to_ascii_lowercase().starts_with("volume ")
            {
                title = format!("Volume {volume} {title}");
            }
            let mut item = chapter(key, title);
            item.number = Some(n as f32);
            item.date_upload = ts.checked_mul(1000).filter(|n| *n > 0);
            list.push(item);
        }
        chapters(list, false)
    }

    fn parse_content(
        &self, _def: &Definition<'_>, key: &str, response: &HostHttpResponse,
    ) -> Result<Vec<Part>, String> {
        let doc = Node::parse(&response.body)?;
        if doc.select_first(".post-password-form, .chapter-locked, .paywall")?.is_some() {
            return Err(PAID.into());
        }
        let body = doc.select(PARAGRAPHS)?.iter().map(Node::outer_html).collect::<String>();
        prose(&body, key, ORIGIN, "")
    }
}

impl KaysTranslations {
    fn browse(
        &self, id: &str, page: u32, query: &str, filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        if !(1..=100).contains(&page) { return Err(LIMIT.into()); }
        if !filters.is_empty() { return Err(UNSUPPORTED.into()); }
        let mut result = Vec::new();
        let def = self.definition();
        let endpoint = format!("{ORIGIN}/wp-admin/admin-ajax.php");
        if !query.is_empty() {
            if page > 1 || query.chars().count() < 2 { return books(result, false); }
            let body = form(self, &endpoint, &[("action", "kay_series_search"), ("q", query)])?;
            for row in array(&parse(&body)?)? {
                result.push(BookItem {
                    key: public_key(ORIGIN, string(&row["url"]))?, title: string(&row["title"]).into(),
                    author: None, cover_url: def.link(ORIGIN, string(&row["image"]), Use::Cover).ok(),
                });
            }
            return books(result, false);
        }
        let url = format!("{ORIGIN}/browse/");
        let mut doc = Node::parse(&get(self, &url)?)?;
        if page > 1 || id == "latest" {
            let nonce = attr(&doc, "#kay-browse-grid[data-nonce]", "data-nonce")?.ok_or(INVALID)?;
            if nonce.len() > 128 { return Err(LIMIT.into()); }
            let sort = if id == "latest" { "updated_free" } else { "popular" };
            let reply = form(self, &endpoint, &[
                ("action", "kay_browse_query"), ("_wpnonce", &nonce), ("status", "all"),
                ("sort", sort), ("page", &page.to_string()),
            ])?;
            let data = parse(&reply)?;
            let cards = data["html"].as_str().ok_or(INVALID)?;
            doc = Node::parse(&format!("{}{}", cards, string(&data["pagination"])))?;
        }
        for row in doc.select("article.kay-card")? {
            let Some(title) = row.select_first(".kay-card-title a[href]")? else { continue };
            result.push(BookItem {
                key: public_key(ORIGIN, &title.attr("href").ok_or(INVALID)?)?, title: title.text().trim().into(),
                author: None, cover_url: cover(&def, &row, &url, ".kay-card-thumb img")?,
            });
        }
        let more = doc.select(".kay-pg[data-page]")?.into_iter()
            .filter_map(|el| el.attr("data-page")?.parse::<u32>().ok()).any(|n| n > page);
        books(result, more)
    }
}

fn toc(doc: &Node) -> Result<Value, String> {
    let script = text(doc, "script#kay-series-toc-js-js-after")?.ok_or(INVALID)?;
    let data = script.split_once("window.KaySeriesTOCData =").ok_or(INVALID)?.1;
    let body = data.trim_start().lines().next().ok_or(INVALID)?.trim().trim_end_matches(';');
    parse(body)
}

export_extended_source!(Factory<KaysTranslations>);

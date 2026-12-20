use nextreader_source_sdk::host::{html::Node, http, webview};
use nextreader_source_sdk::protocol::{
    BookDetails, BookItem, BookPage, ChapterItem, ChapterPage, ChapterPageContent, FilterDef,
    FilterValue, HostHttpResponse, Listing, SourceManifest,
};
use nextreader_source_sdk::simple::{encode_query_component, extract_paragraphs};
use nextreader_source_sdk::{export_extended_source, page::Action};
use nextreader_template_simple_html::factory::{Definition, Factory, Site};
use serde::Deserialize;

const SOURCE_ID: &str = "org.nextreader.en.freewebnovel";
const BASE_URL: &str = "https://freewebnovel.com";

#[derive(Default)]
pub struct FreeWebNovel;

#[derive(Deserialize)]
struct AjaxChaptersResponse {
    #[serde(rename = "totalPage", default)]
    total_page: u32,
    #[serde(default)]
    html: String,
}

impl Site for FreeWebNovel {
    fn definition(&self) -> Definition<'_> {
        Definition::custom(SourceManifest {
            id: SOURCE_ID.into(),
            name: "FreeWebNovel".into(),
            lang: "en".into(),
            version: 1,
            nsfw: false,
            base_urls: vec![BASE_URL.into()],
            supports_latest: true,
            description: "Reads English web novels from FreeWebNovel.".into(),
        })
    }

    fn listings(&self) -> Vec<Listing> {
        vec![
            Listing::popular(),
            Listing::latest(),
            Listing {
                id: "new_novels".into(),
                label: "New Novels".into(),
            },
        ]
    }

    fn filters(&self) -> Vec<FilterDef> {
        vec![FilterDef::Select {
            id: "region".into(),
            label: "Region".into(),
            options: vec![
                "All".into(),
                "Chinese".into(),
                "Japanese".into(),
                "Korean".into(),
                "English".into(),
            ],
        }]
    }

    fn list(
        &self,
        listing_id: &str,
        page: u32,
        filters: &[FilterValue],
    ) -> Result<BookPage, String> {
        list_books(listing_id, "", region_slug(filters), page)
    }

    fn search(&self, query: &str, page: u32, filters: &[FilterValue]) -> Result<BookPage, String> {
        list_books("latest", query.trim(), region_slug(filters), page)
    }

    fn page_actions(&self) -> Vec<Action> {
        // The ordinary chapter list requires a separate paginated JSON feed.
        // A book document alone cannot prove that all chapters are present.
        vec![Action::BookDetails]
    }

    // The host binds the request to the selected document and approved origin.
    fn page_details(&self, key: &str, response: &HostHttpResponse) -> Result<BookDetails, String> {
        if response.status != 200
            || response.final_url != key
            || !key
                .strip_prefix(BASE_URL)
                .is_some_and(|path| path.starts_with('/'))
            || response.body.len() > 4 * 1024 * 1024
            || response.body.trim().is_empty()
        {
            return Err("page.invalid".into());
        }
        self.parse_details(&self.definition(), key, response)
    }

    // Keep the generic chapter DOM parser out of this JSON-only operation.
    fn page_chapters(
        &self,
        _key: &str,
        _response: &HostHttpResponse,
    ) -> Result<ChapterPage, String> {
        Err("page.unsupported".into())
    }

    fn details(&self, book_key: &str) -> Result<BookDetails, String> {
        let url = absolute(book_key);
        let resp = fetch_page(&url)?;
        self.parse_details(&self.definition(), &url, &resp)
    }

    fn parse_details(
        &self,
        _def: &Definition<'_>,
        key: &str,
        resp: &HostHttpResponse,
    ) -> Result<BookDetails, String> {
        let doc = Node::parse(&resp.body)?;

        let title = doc
            .select_first("div.m-desc h1.tit")?
            .map(|n| n.text().trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "missing book title".to_string())?;

        let cover_url = doc
            .select_first("div.m-book1 div.pic img")?
            .and_then(|img| img.attr("src").or_else(|| img.attr("data-src")))
            .map(|raw| absolute(&raw))
            .filter(|s| !s.is_empty());

        let paragraphs: Vec<String> = doc
            .select("div.inner p")?
            .into_iter()
            .map(|p| p.text().trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let description = if paragraphs.is_empty() {
            None
        } else {
            Some(paragraphs.join("\n"))
        };

        let author = doc.select_first("div.right a.a1")?.and_then(|a| {
            a.attr("title")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    let t = a.text().trim().to_string();
                    (!t.is_empty()).then_some(t)
                })
        });

        let genres = doc
            .select_first(r#"[title="Genre"] + *"#)?
            .map(|n| {
                n.text()
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let status = doc
            .select_first(r#"[title="Status"] + *"#)?
            .and_then(|n| normalize_status(&n.text()));

        let canonical = doc
            .select_first(r#"link[rel="canonical"]"#)?
            .and_then(|n| n.attr("href"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                doc.select_first("div.cur div.wp a:nth-child(5)")
                    .ok()
                    .flatten()
                    .and_then(|n| n.attr("href"))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            });
        let key = canonical
            .map(|c| absolute(&c))
            .unwrap_or_else(|| key.to_owned());

        Ok(BookDetails {
            key,
            title,
            author,
            description,
            cover_url,
            status,
            genres,
        })
    }

    fn chapters(&self, book_key: &str, page: Option<u32>) -> Result<ChapterPage, String> {
        let page_num = page.unwrap_or(1).max(1);
        let url = chapter_list_url(book_key, page);
        let resp = fetch_page(&url)?;

        let parsed: AjaxChaptersResponse = serde_json::from_str(&resp.body)
            .map_err(|e| format!("failed to parse chapters JSON from {url}: {e}"))?;
        let wrapped = format!("<ul>{}</ul>", parsed.html);
        let doc = Node::parse(&wrapped)?;

        let mut chapters = Vec::new();
        for li in doc.select("li")? {
            let Some(link) = li.select_first("a[href]")? else {
                continue;
            };
            let Some(href) = link.attr("href") else {
                continue;
            };
            let key = absolute(&href);
            if key.is_empty() {
                continue;
            }
            let title = link
                .attr("title")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| link.text().trim().to_string());
            if title.is_empty() {
                continue;
            }
            chapters.push(ChapterItem {
                key,
                title,
                number: None,
                date_upload: None,
            });
        }

        let total_page = parsed.total_page.max(1);
        Ok(ChapterPage {
            chapters,
            has_next_page: page_num < total_page,
        })
    }

    fn content(&self, chapter_key: &str) -> Result<Vec<ChapterPageContent>, String> {
        let url = absolute(chapter_key);
        let resp = fetch_page(&url)?;
        let doc = Node::parse(&resp.body)?;
        extract_paragraphs(&doc, "div.txt #article h4, div.txt #article p")
    }
}

fn chapter_list_url(book_key: &str, page: Option<u32>) -> String {
    let base = absolute(book_key);
    let number = page.unwrap_or(1).max(1);
    format!("{base}?ajax=chapters&page={number}&pageSize=200")
}

fn list_books(listing_id: &str, query: &str, region: &str, page: u32) -> Result<BookPage, String> {
    let number = page.max(1);
    let kind = listing_kind(listing_id);
    let region_path = format!("/sort/latest-release/{region}");
    let native_region = !region.is_empty() && query.is_empty() && kind == "latest-release";
    let path = if native_region {
        region_path.clone()
    } else {
        format!("/sort/{kind}")
    };

    let url = build_listing_url(&path, query, number);
    let resp = fetch_page(&url)?;
    let doc = Node::parse(&resp.body)?;

    let region_selector = format!("a[href$='{region_path}']");
    let mut books = Vec::new();
    for row in doc.select("div.ul-list1 div.li-row")? {
        if !region.is_empty() && !native_region && row.select_first(&region_selector)?.is_none() {
            continue;
        }
        let Some(link) = row.select_first("div.txt a[href*='/novel/']")? else {
            continue;
        };
        let title = link
            .attr("title")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| link.text().trim().to_string());
        let key = link.attr("href").map(|h| absolute(&h)).unwrap_or_default();
        if title.is_empty() || key.is_empty() {
            continue;
        }
        let cover_url = row
            .select_first("div.pic img")?
            .and_then(|img| img.attr("src").or_else(|| img.attr("data-src")))
            .map(|raw| absolute(&raw))
            .filter(|s| !s.is_empty());
        books.push(BookItem {
            key,
            title,
            author: None,
            cover_url,
        });
    }

    let next_suffix = if !query.is_empty() {
        format!("&page={}", number + 1)
    } else {
        format!("{path}/{}", number + 1)
    };
    let next_selector = format!("a[href$='{next_suffix}']");
    let has_next_page = doc.select_first(&next_selector)?.is_some();

    Ok(BookPage {
        books,
        has_next_page,
    })
}

fn listing_kind(listing_id: &str) -> &'static str {
    match listing_id {
        "popular" | "Popular" => "most-popular",
        "new_novels" | "New Novels" => "latest-novel",
        _ => "latest-release",
    }
}

fn region_slug(filters: &[FilterValue]) -> &'static str {
    let raw = filters
        .iter()
        .find(|f| f.id.eq_ignore_ascii_case("region"))
        .map(|f| f.value.trim())
        .unwrap_or("");
    match raw.to_ascii_lowercase().as_str() {
        "chinese" | "chinese-novel" | "1" => "chinese-novel",
        "japanese" | "japanese-novel" | "2" => "japanese-novel",
        "korean" | "korean-novel" | "3" => "korean-novel",
        "english" | "english-novel" | "4" => "english-novel",
        _ => "",
    }
}

fn build_listing_url(path: &str, query: &str, page: u32) -> String {
    if !query.is_empty() {
        format!(
            "{BASE_URL}/search?keyword={}&page={page}",
            encode_query_component(query)
        )
    } else if page > 1 {
        format!("{BASE_URL}{path}/{page}")
    } else {
        format!("{BASE_URL}{path}")
    }
}

fn absolute(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        String::new()
    } else if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_string()
    } else {
        format!("{BASE_URL}/{}", trimmed.trim_start_matches('/'))
    }
}

fn normalize_status(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("ongoing") {
        Some("Ongoing".into())
    } else if trimmed.eq_ignore_ascii_case("complete") || trimmed.eq_ignore_ascii_case("completed")
    {
        Some("Completed".into())
    } else if trimmed.to_ascii_lowercase().contains("hiatus") {
        Some("Hiatus".into())
    } else if trimmed.to_ascii_lowercase().contains("cancel") {
        Some("Cancelled".into())
    } else {
        None
    }
}

fn fetch_page(url: &str) -> Result<HostHttpResponse, String> {
    let resp = http::get(url)?;
    if is_challenge_response(&resp) {
        let wv = webview::get(url).map_err(|e| {
            format!("Cloudflare challenge on {url} requires WebView verification: {e}")
        })?;
        ensure_ok(wv.status, url)?;
        return Ok(wv);
    }
    ensure_ok(resp.status, url)?;
    Ok(resp)
}

fn is_challenge_response(resp: &HostHttpResponse) -> bool {
    if resp.status != 403 && resp.status != 503 {
        return false;
    }
    let has_cf_header = resp.headers.iter().any(|(k, v)| {
        k.eq_ignore_ascii_case("cf-mitigated") && v.to_ascii_lowercase().contains("challenge")
    });
    has_cf_header
        || resp.body.contains("challenges.cloudflare.com")
        || resp.body.contains("Just a moment")
}

fn ensure_ok(status: u16, url: &str) -> Result<(), String> {
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("HTTP {status} fetching {url}"))
    }
}

export_extended_source!(Factory<FreeWebNovel>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_media_never_needs_a_decoded_payload() {
        let reply = nextreader_source_sdk::dispatch_extended::<Factory<FreeWebNovel>>(
            br#"{"op":"media","version":1}"#,
        );
        let value: serde_json::Value = serde_json::from_slice(&reply).expect("reply");
        assert_eq!(value["message"], "media.unsupported");
    }

    #[test]
    fn factory_keeps_the_custom_regions_and_page_identity() {
        use nextreader_source_sdk::Source;
        let source = <Factory<FreeWebNovel>>::default();
        FreeWebNovel.definition().validate().expect("definition");
        assert_eq!(source.manifest().id, SOURCE_ID);
        assert_eq!(source.manifest().base_urls, [BASE_URL]);
        assert_eq!(
            source
                .listings()
                .iter()
                .map(|l| l.id.as_str())
                .collect::<Vec<_>>(),
            ["popular", "latest", "new_novels"]
        );
        let filters = source.filters();
        let [FilterDef::Select { id, options, .. }] = filters.as_slice() else {
            panic!("region selector")
        };
        assert_eq!(id, "region");
        assert_eq!(
            options,
            &["All", "Chinese", "Japanese", "Korean", "English"]
        );
        let book = absolute("/novel/7");
        assert_eq!(
            chapter_list_url(&book, Some(0)),
            format!("{book}?ajax=chapters&page=1&pageSize=200")
        );
        assert_eq!(
            chapter_list_url(&book, Some(2)),
            format!("{book}?ajax=chapters&page=2&pageSize=200")
        );
        assert_eq!(
            chapter_list_url(&book, None),
            chapter_list_url(&book, Some(1))
        );
    }

    #[test]
    fn reader_supplied_details_use_the_checked_book_and_never_treat_ajax_as_a_full_page() {
        use nextreader_source_sdk::ExtendedSource;
        let source = <Factory<FreeWebNovel>>::default();
        assert_eq!(source.page_actions(), [Action::BookDetails]);
        let key = absolute("/novel/7");
        let body = HostHttpResponse {
            status: 200,
            final_url: absolute("/novel/8"),
            headers: Default::default(),
            body: "<h1>Another document</h1>".into(),
        };
        assert!(source.page_details(&key, &body).is_err());
        let reply = nextreader_source_sdk::dispatch_extended::<Factory<FreeWebNovel>>(format!(r#"{{"op":"page","version":1,"action":"chapters","book_key":"{key}","url":"{key}","html":"<p>First page only</p>"}}"#).as_bytes());
        let value: serde_json::Value = serde_json::from_slice(&reply).expect("reply");
        assert_eq!(value["kind"], "error");
        assert_eq!(value["message"], "page.unsupported");
    }

    #[test]
    fn resolves_urls_like_kotlin_source() {
        assert_eq!(absolute(""), "");
        assert_eq!(
            absolute("//cdn.freewebnovel.com/cover.jpg"),
            "https://cdn.freewebnovel.com/cover.jpg"
        );
        assert_eq!(
            absolute("/novel/follow-the-path-of-dao-from-infancy"),
            "https://freewebnovel.com/novel/follow-the-path-of-dao-from-infancy"
        );
        assert_eq!(
            absolute("https://freewebnovel.com/novel/abc"),
            "https://freewebnovel.com/novel/abc"
        );
    }

    #[test]
    fn builds_listing_and_search_urls() {
        assert_eq!(
            build_listing_url("/sort/most-popular", "", 1),
            "https://freewebnovel.com/sort/most-popular"
        );
        assert_eq!(
            build_listing_url("/sort/most-popular", "", 3),
            "https://freewebnovel.com/sort/most-popular/3"
        );
        assert_eq!(
            build_listing_url("/sort/latest-release", "dao & path", 2),
            "https://freewebnovel.com/search?keyword=dao%20%26%20path&page=2"
        );
    }

    #[test]
    fn maps_region_and_status() {
        let filters = vec![FilterValue {
            id: "region".into(),
            value: "Korean".into(),
        }];
        assert_eq!(region_slug(&filters), "korean-novel");
        assert_eq!(normalize_status("OnGoing").as_deref(), Some("Ongoing"));
        assert_eq!(normalize_status("Complete").as_deref(), Some("Completed"));
        assert_eq!(normalize_status("On Hiatus").as_deref(), Some("Hiatus"));
        assert_eq!(normalize_status("Cancelled").as_deref(), Some("Cancelled"));
        assert_eq!(normalize_status("Unknown"), None);
    }

    #[test]
    fn detects_cloudflare_challenge_responses() {
        let mut headers = std::collections::BTreeMap::new();
        headers.insert("cf-mitigated".into(), "challenge".into());
        let cf = HostHttpResponse {
            status: 403,
            final_url: BASE_URL.into(),
            headers,
            body: String::new(),
        };
        assert!(is_challenge_response(&cf));

        let ok = HostHttpResponse {
            status: 200,
            final_url: BASE_URL.into(),
            headers: std::collections::BTreeMap::new(),
            body: "Just a moment".into(),
        };
        assert!(!is_challenge_response(&ok));
    }
}

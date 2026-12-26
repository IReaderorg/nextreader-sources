// Adapted from IReader-extensions, sources/zh/shu69.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "zh";
    const ID: &'static str = "org.nextreader.zh.shu69";
    const NAME: &'static str = "69书吧";
    const BASE: &'static str = "https://www.69shu.xyz";
    const DESCRIPTION: &'static str = "69书吧小说排行榜";
    const PAGES: &'static [Action] = DETAILS;
    const CURSORS: bool = true;
    const FEEDS: &'static [(&'static str, &'static str)] = &[("rank", "总排行榜")];

    fn filters() -> Vec<FilterDef> {
        vec![select("rank", "排行榜", RANKS), select("category", "分类", GENRES)]
    }

    fn catalog(_: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let response = if let Some(q) = query {
            if n != 1 { return Err(INVALID.into()); }
            Self::form("/search", &[("searchkey", q)])?
        } else {
            let category = GENRES.iter().position(|v| choice(fields, "category") == Some(*v)).unwrap_or(0);
            let rank = RANKS.iter().position(|v| choice(fields, "rank") == Some(*v)).unwrap_or(0);
            if category == 0 {
                Self::get(&format!("/rank/{}/{n}.html", RANK_PATHS[rank]))?
            } else {
                Self::get(&format!("/sort/{}/{n}.html", SORT_PATHS[category]))?
            }
        };
        let books = cards::<Self>(
            &response.body, "div.book-coverlist", "a.cover", "h4.name", "a.cover > img",
        )?;
        Ok(book_page(books, query.is_none()))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let mut info = details::<Self>(key, html, Info {
            title: "h1", cover: "div.cover > img", summary: "#bookIntro", ..Info::default()
        })?;
        let doc = Node::parse(html)?;
        info.author = attr(&doc, "div.caption-bookinfo > p a", "title")?;
        info.status = text(&doc, "div.caption-bookinfo > p")?.and_then(|v| {
            if v.contains("连载") { Some("Ongoing".into()) }
            else if v.contains("完结") || v.contains("完本") { Some("Completed".into()) }
            else { None }
        });
        Ok(info)
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        use nextreader_source_sdk::{capabilities::PAGINATION, host::pagination};

        let cache = PAGINATION.supported();
        let chain = key.strip_prefix(Self::BASE).ok_or(DENIED)?;
        let resume = if cache { pagination::resume(chain, n).ok().flatten() } else { None };
        let (mut current, start) = if let Some(url) = resume.filter(|_| n > 1) {
            (Self::key(&url)?, n)
        } else {
            if n > 3 { return Err(LIMIT.into()); }
            let html = Self::get(key)?.body;
            let doc = Node::parse(&html)?;
            let Some(url) = attr(&doc, "dd.all > a", "href")? else {
                if n != 1 { return Err(INVALID.into()); }
                let rows = anchors::<Self>(
                    &html, "div.panel.hidden-xs > dl.panel-chapterlist:nth-child(2) > dd", "a", "a",
                )?;
                return chapter_page(rows, false);
            };
            (Self::key(&url)?, 1)
        };
        let mut seen = BTreeSet::new();
        for index in start..=n {
            if !seen.insert(current.clone()) { return Err(INVALID.into()); }
            let html = Self::get(&current)?.body;
            let doc = Node::parse(&html)?;
            let next = doc.select("div.listpage a.onclick")?.into_iter()
                .find(|el| el.text().contains("下一页"))
                .and_then(|a| a.attr("href"))
                .filter(|s| !s.is_empty() && !s.starts_with("javascript:") && !s.starts_with('#'))
                .map(|s| Self::key(&s)).transpose()?.filter(|url| url != &current);
            if let Some(url) = &next && cache {
                let _ = pagination::remember(chain, index + 1, url);
            }
            if index == n {
                let rows = anchors::<Self>(&html, "dl.panel-chapterlist dd:not(.all)", "a", "a")?;
                return chapter_page(rows, next.is_some());
            }
            current = next.ok_or(OFFLINE)?;
        }
        Err(INVALID.into())
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let mut pages = body::<Self>(key, &Self::get(key)?.body, &["#chaptercontent"], "", "nav, .ads")?;
        pages.retain(|v| !matches!(v, Part::Text { text } if text.contains("69书吧")));
        Ok(pages)
    }
}

const RANKS: &[&str] = &[
    "总排行榜", "月排行榜", "周排行榜", "日排行榜", "收藏榜", "字数榜", "推荐榜", "新书榜", "更新榜",
];
const RANK_PATHS: &[&str] = &[
    "allvisit", "monthvisit", "weekvisit", "dayvisit", "goodnum", "words", "allvote", "postdate", "lastupdate",
];
const GENRES: &[&str] = &["无", "全部", "玄幻", "仙侠", "都市", "历史", "游戏", "科幻", "灵异", "言情", "其它"];
const SORT_PATHS: &[&str] = &[
    "none", "all", "xuanhuan", "xianxia", "dushi", "lishi", "youxi", "kehuan", "kongbu", "nvsheng", "qita",
];

export_extended_source!(Source<Novel>);

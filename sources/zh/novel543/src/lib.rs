// Adapted from IReader-extensions, sources/zh/novel543.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "zh";
    const ID: &'static str = "org.nextreader.zh.novel543";
    const NAME: &'static str = "Novel543";
    const BASE: &'static str = "https://www.novel543.com";
    const DESCRIPTION: &'static str = "Novel543 中文小說";
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[("home", "首頁")];

    fn catalog(_: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        if n != 1 { return Err(INVALID.into()); }
        if let Some(id) = query.filter(|q| digits(q)) {
            let key = Self::key(&format!("/{id}/"))?;
            let doc = Node::parse(&Self::get(&key)?.body)?;
            let mut books = Vec::new();
            if let Some(title) = text(&doc, "section#detail div.media-content.info h1.title")? {
                let cover_url = artwork::<Self>(&doc, "section#detail div.cover img")?;
                books.push(BookItem { key, title, author: None, cover_url });
            }
            return Ok(book_page(books, false));
        }
        let url = query.map(|q| format!("/search/{}", encode(q))).unwrap_or_else(|| "/".into());
        let html = Self::get(&url)?.body;
        let selector = if query.is_some() {
            "div.search-list ul.list > li.media"
        } else { "ul.list > li.media" };
        let link = ".media-content h3 a";
        let mut books = cards::<Self>(&html, selector, link, link, ".media-left img")?;
        if query.is_none() {
            books.extend(cards::<Self>(
                &html, "ul.list li > a[href^='/'][href$='/']", "", "h3, b, span", "img",
            )?);
        }
        books.retain(|v| path(&v.key, Self::BASE, "/").is_ok_and(digits));
        Ok(book_page(books, false))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        details::<Self>(key, html, Info {
            title: "section#detail div.media-content.info h1.title",
            cover: "section#detail div.cover img", summary: "section#detail div.mod div.intro",
            author: "section#detail div.media-content.info p.meta span.author",
            genres: "section#detail div.media-content.info p.meta a[href*='/bookstack/']",
            ..Info::default()
        })
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        if n != 1 || !digits(path(key, Self::BASE, "/")?) { return Err(INVALID.into()); }
        let doc = Node::parse(&Self::get(key)?.body)?;
        let link = attr(&doc, concat!(
            "div.mod p.action.buttons a.button.is-info[href$='/dir'], ",
            "div.media-content.info a.button.is-info[href$='/dir']",
        ), "href")?.ok_or(OFFLINE)?;
        let directory = Self::key(&link)?;
        let html = Self::get(&directory)?.body;
        let mut chapters = anchors::<Self>(&html, "div.chaplist ul.all li a", "", "")?;
        let sort = text(&Node::parse(&html)?, "div.chaplist .header button.reverse span:last-child")?;
        if sort.as_deref() == Some("倒序") { chapters.reverse(); }
        for (i, chapter) in chapters.iter_mut().enumerate() { chapter.number = Some((i + 1) as f32); }
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let mut pages = body::<Self>(key, &Self::get(key)?.body, &["div.content.py-5"], "", READER_SKIP)?;
        pages.retain(|part| !matches!(part, Part::Text { text } if [
            "請記住本站域名", "手機版閱讀網址", "novel543", "稷下書院", "最快更新", "章節報錯",
            "关注微信", "公众号", "溫馨提示",
        ].iter().any(|marker| text.contains(*marker))));
        Ok(pages)
    }
}

export_extended_source!(Source<Novel>);

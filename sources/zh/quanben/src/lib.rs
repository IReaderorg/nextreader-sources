// Adapted from IReader-extensions, sources/zh/quanben.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "zh";
    const ID: &'static str = "org.nextreader.zh.quanben";
    const NAME: &'static str = "Quanben";
    const BASE: &'static str = "https://www.quanben.io";
    const DESCRIPTION: &'static str = "全本小说";
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[("home", "全部")];

    fn filters() -> Vec<FilterDef> {
        vec![select("genre", "分类", GENRES)]
    }

    fn catalog(_: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        if n != 1 { return Err(INVALID.into()); }
        let url = if let Some(q) = query {
            format!("/index.php?c=book&a=search&keywords={}", encode(q))
        } else {
            let category = GENRES.iter().position(|v| choice(fields, "genre") == Some(*v)).unwrap_or(0);
            if category == 0 { "/".to_owned() } else { format!("/c/{}.html", CODES[category]) }
        };
        let html = Self::get(&url)?.body;
        let mut books = cards::<Self>(&html, "div.list2", "h3 > a", "h3 > a", "img")?;
        if query.is_none() {
            books.extend(cards::<Self>(&html, "ul.list > li:first-child", "a", "a", "img")?);
        }
        // AMP search and ordinary lists refer to one work.
        books.retain_mut(|v| {
            let Ok(slug) = slug_of(&v.key) else { return false };
            v.key = format!("{}/n/{slug}/", Self::BASE);
            true
        });
        Ok(book_page(books, false))
    }

    fn details(key: &str) -> R<BookDetails> {
        let slug = slug_of(key)?;
        Self::book_html(key, &Self::get(&format!("/n/{slug}/"))?.body)
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let mut info = details::<Self>(key, html, Info {
            title: "div.list2 h3", cover: "div.list2 img", summary: "div.description",
            ..Info::default()
        })?;
        for row in utilities::html_rows(html, "div.list2 p", &[("", ""), ("span", "")], 64)? {
            let label = field(&row, 0);
            let value = field(&row, 1);
            if label.starts_with("作者") { info.author = optional(value); }
            if label.starts_with("类别") {
                info.genres = value.split([',', '，']).filter_map(optional).collect();
            }
        }
        info.status = Some("Completed".into());
        Ok(info)
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        if n != 1 { return Err(INVALID.into()); }
        let slug = slug_of(key)?;
        let html = Self::get(&format!("/n/{slug}/list.html"))?.body;
        let rows = utilities::html_rows(&html, "ul.list3 li a", &[("", "href"), ("", "")], 10_000)?;
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        for row in rows {
            let raw = field(&row, 0);
            let Ok(url) = Self::key(raw) else { continue };
            let Some(file) = url.rsplit('/').next() else { continue };
            let Some(id) = file.strip_suffix(".html").filter(|v| digits(v)) else { continue };
            if !seen.insert(file.to_owned()) { continue; }
            let key = Self::key(&format!("/n/{slug}/{file}"))?;
            let title = required(field(&row, 1))?;
            chapters.push(ChapterItem { key, title, number: number(id), date_upload: None });
        }
        ordered(&mut chapters);
        for (i, chapter) in chapters.iter_mut().enumerate() { chapter.number = Some((i + 1) as f32); }
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let (slug, file) = path(key, Self::BASE, "/n/")?.split_once('/').ok_or(INVALID)?;
        segment(slug)?;
        if !file.strip_suffix(".html").is_some_and(digits) { return Err(INVALID.into()); }
        body::<Self>(key, &Self::get(key)?.body, &["#contentbody", "#content", ".content"], "", READER_SKIP)
    }
}

const GENRES: &[&str] = &[
    "全部", "玄幻", "都市", "言情", "穿越", "青春", "仙侠", "灵异", "悬疑", "历史",
    "军事", "游戏", "竞技", "科幻", "职场", "官场", "现言", "耽美", "其它",
];
const CODES: &[&str] = &[
    "all", "xuanhuan", "dushi", "yanqing", "chuanyue", "qingchun", "xianxia",
    "lingyi", "xuanyi", "lishi", "junshi", "youxi", "jingji", "kehuan", "zhichang",
    "guanchang", "xianyan", "danmei", "qita",
];

fn slug_of(key: &str) -> R<&str> {
    let tail = path(key, Novel::BASE, "/n/").or_else(|_| path(key, Novel::BASE, "/amp/n/"))?;
    segment(tail.split('/').next().ok_or(INVALID)?)
}

export_extended_source!(Source<Novel>);

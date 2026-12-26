// Adapted from IReader-extensions, sources/ar/novelparadise.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ar";
    const ID: &'static str = "org.nextreader.ar.novelparadise";
    const NAME: &'static str = "NovelParadise";
    const BASE: &'static str = "https://www.novelsparadise.site";
    const DESCRIPTION: &'static str = "جنة الروايات";
    const PAGES: &'static [Action] = BOTH;
    const FEEDS: &'static [(&'static str, &'static str)] = &[
        ("latest", "أحدث الروايات"), ("new", "اجدد الروايات"), ("trending", "الرائجة اليوم"),
        ("completed", "الروايات المكتملة"), ("all", "كل الروايات"),
    ];

    fn catalog(feed: &str, n: u32, query: Option<&str>, _: &[FilterValue]) -> R<BookPage> {
        let path = if let Some(q) = query {
            format!("/np-light/search/?q={}&page={n}", encode(q).replace("%20", "+"))
        } else {
            let mut url = match feed {
                "trending" => "/np-light/trending/",
                "new" => "/np-light/series-list/?orderby=date",
                _ => "/np-light/series-list/",
            }.to_owned();
            if n > 1 {
                let separator = if feed == "new" { '&' } else { '?' };
                url.push_str(&format!("{separator}page={n}"));
            }
            url
        };
        let html = Self::get(&path)?.body;
        let doc = Node::parse(&html)?;
        require_page(&doc)?;
        let link = "a.series-card-main[href*='/np-light/series/']";
        let fields = [
            (link, "href"), ("h2, h3, a.serie-s", ""), (link, ""),
            (".series-status-badge", ""), (".series-status-badge", "class"),
            ("img", "data-src"),
            ("img", "src"), ("img", "srcset"),
        ];
        let mut books = Vec::new();
        let mut names = BTreeSet::new();
        for row in utilities::html_rows(&html, "article", &fields, 512)? {
            let Ok(key) = Self::key(field(&row, 0).trim_end_matches('/')) else { continue };
            if !series(&key) { continue; }
            if feed == "completed" && status(field(&row, 3)).as_deref() != Some("Completed")
                && status(field(&row, 4)).as_deref() != Some("Completed")
            {
                continue;
            }
            let Some(title) = [1, 2].iter().find_map(|i| clean_title(field(&row, *i))) else { continue };
            let name = title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
            if !names.insert(name) { continue; }
            let cover_url = (5..=7).find_map(|i| {
                field(&row, i).split(',').rev().find_map(|choice| {
                    let raw = choice.split_whitespace().next()?;
                    if ["data:", "placeholder", "blank.gif", "no-image", "default-cover", "spacer"]
                        .iter().any(|token| raw.to_ascii_lowercase().contains(*token))
                    {
                        return None;
                    }
                    Self::cover(raw)
                })
            });
            books.push(BookItem { key, title, author: None, cover_url });
        }
        let next = if doc.select_first("a.next, a.nextpostslink")?.is_some() {
            true
        } else {
            let label = normalized(&text(&doc, "nav.pager, .pager")?.unwrap_or_default());
            let mut nums = label.split(|c: char| !c.is_ascii_digit()).filter_map(|s| s.parse::<u32>().ok());
            match (nums.next(), nums.next()) {
                (Some(current), Some(last)) => current < last,
                _ => false,
            }
        };
        let mut result = book_page(books, next);
        if feed == "completed" { result.has_next_page = next; }
        Ok(result)
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let doc = Node::parse(html)?;
        require_page(&doc)?;
        let mut item = details::<Self>(key, html, Info {
            title: "h1.entry-title, h1",
            cover: "img.series-cover-poster, .sertothumb img, .seriesthumb img",
            author: "dd a[href*='/search/'], .serl .serval, [class*='author'] a",
            genres: "dd a[href*='/genre/'], a[href*='/np-light/genre/'], .sertogenre a, a[rel=category]",
            state: ".series-status-badge, .seriestatus .is-ongoing, .seriestatus .is-completed",
            ..Info::default()
        })?;
        if let Some(title) = values(&doc, "h1")?.into_iter().rev()
            .find(|s| !s.contains('/')).and_then(|s| clean_title(&s))
        {
            item.title = title;
        }
        for selector in [".description-full", ".description-short", ".sersysfull", ".sersys", ".entry-content"] {
            item.description = text(&doc, selector)?;
            if item.description.is_some() { break; }
        }
        Ok(item)
    }

    fn index_html(key: &str, html: &str) -> R<ChapterPage> {
        if !series(key) { return Err(INVALID.into()); }
        require_page(&Node::parse(html)?)?;
        let fields = [("", "href"), ("", ""), ("time", ""), ("time", "datetime")];
        let mut rows = utilities::html_rows(&html, concat!(
            "section.chapter-list a.chapter-row[href], section.chapter-list a[href*='chapter-'], ",
            ".eplisterfull ul li a[href], .eplister ul li a[href], ul.list-chapters li a[href]",
        ), &fields, 10_000)?;
        if rows.is_empty() {
            rows = utilities::html_rows(&html, "a[href*='/chapter-'], a[href^='chapter-']", &fields, 10_000)?;
        }
        let mut chapters = Vec::new();
        let mut seen = BTreeSet::new();
        let mut times = Vec::new();
        for row in rows {
            let raw = field(&row, 0);
            let url = if raw.starts_with("chapter-") {
                Self::key(&format!("{}/{raw}", key.trim_end_matches('/')))?
            } else {
                Self::key(raw)?
            };
            let path = path(&url, Self::BASE, "/np-light/series/")?;
            let Some((_, tail)) = path.rsplit_once('/') else { continue };
            if !seen.insert(url.trim_end_matches('/').to_owned()) { continue; }
            let value = tail.trim_start_matches("chapter-");
            let value = normalized(decode_slug(value).as_deref().unwrap_or(value));
            let date = field(&row, 2);
            let label = field(&row, 1);
            let label = label.strip_prefix(date).or_else(|| label.strip_suffix(date)).unwrap_or(label)
                .trim_matches(|c: char| c.is_whitespace() || "·-:,/—".contains(c));
            let title = optional(&normalized(label)).unwrap_or_else(|| format!("الفصل {value}"));
            chapters.push(ChapterItem { key: url, title, number: number(&value), date_upload: None });
            times.push(optional(field(&row, 3)).unwrap_or_else(|| date.to_owned()));
        }
        dates(&mut chapters, &times, None)?;
        ordered(&mut chapters);
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        path(key, Self::BASE, "/np-light/series/")?.split_once('/').ok_or(INVALID)?;
        let html = Self::get(key)?.body;
        require_page(&Node::parse(&html)?)?;
        body::<Self>(key, &html, &[
            ".chapter-content", ".entry-content", ".epcontent", ".reading-content", "#chapter-content", ".text-left",
        ], "h1.chapter-heading, h1", "nav, footer, header, .sidebar, .comments, .ads, [class*='ad-'], .announ")
    }
}

fn series(key: &str) -> bool {
    path(key, Novel::BASE, "/np-light/series/").and_then(segment).is_ok()
}

fn require_page(doc: &Node) -> R<()> {
    let title = text(doc, "title")?.unwrap_or_default().to_lowercase();
    if title.contains("just a moment") || title.contains("verify you are human")
        || doc.select_first("#challenge-form")?.is_some()
    {
        return Err("source.verification".into());
    }
    Ok(())
}

fn normalized(label: &str) -> String {
    label.chars().map(|c| match c {
        '٠'..='٩' => (b'0' + (c as u32 - '٠' as u32) as u8) as char,
        '۰'..='۹' => (b'0' + (c as u32 - '۰' as u32) as u8) as char,
        _ => c,
    }).collect()
}

fn clean_title(raw: &str) -> Option<String> {
    let title = normalized(raw);
    let mut name = title.trim_end_matches(|c: char| c.is_whitespace() || "★☆✦✧".contains(c));
    if let Some((main, rating)) = name.rsplit_once(' ')
        && rating.contains(['.', ',']) && number(&rating.replace(',', ".")).is_some_and(|v| v <= 5.0)
    {
        name = main;
    }
    for badge in [
        "مستمرة", "مكتملة", "متابعة", "منتهية", "جديدة", "جديد", "ongoing", "completed", "new", "updating",
    ] {
        if let Some(rest) = name.strip_prefix(badge)
            && rest.starts_with(|c: char| c.is_whitespace() || "·:-–—".contains(c))
        {
            name = rest.trim_start_matches(|c: char| c.is_whitespace() || "·:-–—".contains(c));
            break;
        }
    }
    optional(name)
}

export_extended_source!(Source<Novel>);

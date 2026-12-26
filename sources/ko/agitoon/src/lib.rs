// Adapted from IReader-extensions, sources/kr/agitoon.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_novel_profiles::*;

#[derive(Default)]
pub struct Novel;

impl Profile for Novel {
    const LANG: &'static str = "ko";
    const ID: &'static str = "org.nextreader.ko.agitoon";
    const NAME: &'static str = "Agitoon";
    const BASE: &'static str = "https://agit664.xyz";
    const DESCRIPTION: &'static str = "아지툰 소설";
    const ROWS: bool = false;
    const PAGES: &'static [Action] = DETAILS;
    const FEEDS: &'static [(&'static str, &'static str)] = &[("daily", "요일별 소설")];

    fn filters() -> Vec<FilterDef> {
        vec![select("weekday", "요일", DAYS)]
    }

    fn catalog(_: &str, n: u32, query: Option<&str>, fields: &[FilterValue]) -> R<BookPage> {
        let response = if let Some(q) = query {
            if n != 1 { return Err(INVALID.into()); }
            Self::form("/novel/search.php", &[
                ("mode", "get_data_novel_list_p_sch"), ("search_novel", q), ("list_limit", "0"),
            ])?
        } else {
            let day = match DAYS.iter().position(|v| choice(fields, "weekday") == Some(*v)) {
                None | Some(0) => day_from_site()?,
                Some(i) => i - 1,
            };
            Self::form("/novel/index.update.php", &[
                ("mode", "get_data_novel_list_p"), ("novel_menu", "3"), ("np_day", &day.to_string()),
                ("np_rank", "1"), ("np_distributor", "0"), ("np_genre", "00"), ("np_order", "1"),
                ("np_genre_ex_1", "00"), ("np_genre_ex_2", "00"),
                ("list_limit", &((n - 1) * 20).to_string()),
                ("is_query_first", if n == 1 { "true" } else { "false" }),
            ])?
        };
        let data = parse(&response.body)?;
        let mut books = Vec::new();
        for row in array(&data["list"])? {
            let id = scalar(&row["wr_id"]);
            if !digits(&id) { continue; }
            let Some(title) = optional(string(row, "wr_subject")) else { continue };
            let dir = string(row, "np_dir").trim_matches('/');
            let cover_url = if !dir.is_empty() && dir.split('/').all(|s| segment(s).is_ok()) {
                segment(string(row, "np_thumbnail")).ok()
                    .and_then(|name| Self::cover(&format!("/{dir}/thumbnail/{name}")))
            } else { None };
            books.push(BookItem {
                key: Self::key(&format!("/novel/list/{id}"))?, title, cover_url, author: None,
            });
        }
        Ok(book_page(books, query.is_none()))
    }

    fn book_html(key: &str, html: &str) -> R<BookDetails> {
        let mut info = details::<Self>(key, html, Info {
            title: "h5.pt-2", cover: "div.col-5.pr-0.pl-0 img",
            summary: ".pt-1.mt-1.pb-1.mb-1", author: ".post-item-list-cate-v",
            genres: ".col-7 > .post-item-list-cate > span", ..Info::default()
        })?;
        info.author = info.author.and_then(|s| optional(s.split_once(':')?.1));
        Ok(info)
    }

    fn chapters(key: &str, n: u32) -> R<ChapterPage> {
        let id = path(key, Self::BASE, "/novel/list/")?;
        if n != 1 || !digits(id) { return Err(INVALID.into()); }
        let response = Self::form("/novel/list.update.php", &[
            ("mode", "get_data_novel_list_c"), ("wr_id_p", id), ("page_no", "1"),
            ("cnt_list", "10000"), ("order_type", "Asc"),
        ])?;
        let data = parse(&response.body)?;
        let mut chapters = Vec::new();
        let mut times = Vec::new();
        for (i, row) in array(&data["list"])?.iter().enumerate() {
            let id = scalar(&row["wr_id"]);
            if !digits(&id) { return Err(INVALID.into()); }
            chapters.push(ChapterItem {
                key: Self::key(&format!("/novel/view/{id}/2"))?,
                title: required(string(row, "wr_subject"))?,
                number: Some((i + 1) as f32), date_upload: None,
            });
            times.push(string(row, "wr_datetime").to_owned());
        }
        dates(&mut chapters, &times, None)?;
        chapter_page(chapters, false)
    }

    fn read(key: &str) -> R<Vec<Part>> {
        let id = path(key, Self::BASE, "/novel/view/")?.strip_suffix("/2").ok_or(INVALID)?;
        if !digits(id) { return Err(INVALID.into()); }
        let mut pages = body::<Self>(key, &Self::get(key)?.body, &["#id_wr_content"], "", "nav, .ads")?;
        pages.retain(|v| !matches!(v, Part::Text { text } if text == "팝업메뉴는 빈공간을 더치하거나 스크룰시 사라집니다"));
        Ok(pages)
    }
}

const DAYS: &[&str] = &["오늘", "일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일"];

// Guests have no device clock. Read the public response's UTC weekday,
// or let the reader choose a day explicitly when Date is unavailable.
fn day_from_site() -> R<usize> {
    let site = Novel::get("/")?;
    let day = site.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("date"))
        .and_then(|(_, v)| v.split_once(',')).map(|(day, _)| day.trim()).ok_or(OFFLINE)?;
    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].iter()
        .position(|v| day.eq_ignore_ascii_case(v)).ok_or_else(|| OFFLINE.to_owned())
}

export_extended_source!(Source<Novel>);

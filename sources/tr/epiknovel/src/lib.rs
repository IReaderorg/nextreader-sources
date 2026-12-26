// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/tu/epiknovel (EpikNovel.kt).

use nextreader_source_sdk::export_extended_source;
use nextreader_template_serial_fiction::{Grid, Profile, Serial};
use nextreader_template_simple_html::factory::Factory;

#[derive(Default)]
pub struct EpikNovel;

impl Profile for EpikNovel {
    const ID: &'static str = "org.nextreader.tr.epiknovel";
    const NAME: &'static str = "EpikNovel";
    const LANGUAGE: &'static str = "tr";
    const ORIGIN: &'static str = "https://www.epiknovel.com";
    const LATEST: &'static str = "/seri-listesi?Sayfa={page}";
    const SEARCH: &'static str = "/seri-listesi?q={query}";
    const MAX_PAGE: u32 = 30;
    const GRID: Grid = Grid {
        row: "div.col-lg-12.col-md-12", anchor: "h3 > a", title: "h3",
        use_title_attr: false, cover: "img",
    };
    const TITLE: &'static str = "h1#tables";
    const COVER: &'static str = "img.manga-cover";
    const DESCRIPTION: &'static str = "#wrapper > div.row > div.col-md-9 > div:nth-child(6) > p:nth-child(3)";
    const AUTHOR: &'static str = "#NovelInfo > p:nth-child(4)";
    const STATUS: &'static str = "#wrapper > div.row > div.col-md-9 > div.row > div.col-md-9 > h4:nth-child(3) > a";
    const LINKS: &'static str = "table tr td:nth-child(1) > a[href]";
    const ARTICLE: &'static str = "div#icerik";
}

export_extended_source!(Factory<Serial<EpikNovel>>);

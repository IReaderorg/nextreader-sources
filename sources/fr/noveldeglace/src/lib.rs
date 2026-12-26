// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/fr/noveldeglace (NovelDeGlace.kt).

use nextreader_source_sdk::export_extended_source;
use nextreader_template_serial_fiction::{Grid, Profile, Serial};
use nextreader_template_simple_html::factory::Factory;

#[derive(Default)]
pub struct NovelDeGlace;

impl Profile for NovelDeGlace {
    const ID: &'static str = "org.nextreader.fr.noveldeglace";
    const NAME: &'static str = "NovelDeGlace";
    const LANGUAGE: &'static str = "fr";
    const ORIGIN: &'static str = "https://noveldeglace.com";
    const LATEST: &'static str = "/roman/";
    const SEARCH: &'static str = "/search?x=0&y=0&name={query}";
    const MAX_PAGE: u32 = 1;
    const GRID: Grid = Grid {
        row: "article", anchor: "h2 > a", title: "h2",
        use_title_attr: false, cover: "img",
    };
    const RESULTS: Grid = Grid {
        row: "#content li", anchor: ".news-list-tit h5 a", title: "",
        use_title_attr: true, cover: "img",
    };
    const TITLE: &'static str = "div.entry-content > div > strong";
    const COVER: &'static str = ".su-row > div > div > img";
    const DESCRIPTION: &'static str = "div[data-title=Synopsis]";
    const AUTHOR: &'static str = "div.romans > div.project-large > div.su-row > div.su-column.su-column-size-3-4 > div > div:nth-child(3) > strong";
    const GENRES: &'static str = ".genre";
    const LINKS: &'static str = ".chpt a[href], a.chpt[href]";
    const ARTICLE: &'static str = ".chapter-content";
}

export_extended_source!(Factory<Serial<NovelDeGlace>>);

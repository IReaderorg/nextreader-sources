// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/fr/chireads (Chireads.kt).

use nextreader_source_sdk::export_extended_source;
use nextreader_template_serial_fiction::{Grid, Profile, Serial};
use nextreader_template_simple_html::factory::Factory;

#[derive(Default)]
pub struct Chireads;

impl Profile for Chireads {
    const ID: &'static str = "org.nextreader.fr.chireads";
    const NAME: &'static str = "Chireads";
    const LANGUAGE: &'static str = "fr";
    const ORIGIN: &'static str = "https://chireads.com";
    const LATEST: &'static str = "/category/translatedtales/page/{page}/";
    const SEARCH: &'static str = "/search?x=0&y=0&name={query}";
    const MAX_PAGE: u32 = 50;
    const GRID: Grid = Grid {
        row: "#content li", anchor: ".news-list-tit h5 a", title: "",
        use_title_attr: false, cover: "img",
    };
    const RESULTS: Grid = Grid {
        row: "#content li", anchor: ".news-list-tit h5 a", title: "",
        use_title_attr: true, cover: "img",
    };
    const TITLE: &'static str = ".inform-title";
    const COVER: &'static str = ".inform-product img";
    const DESCRIPTION: &'static str = ".inform-inform-txt";
    const LINKS: &'static str = ".chapitre-table a[href]";
    const ARTICLE: &'static str = "#content";
}

export_extended_source!(Factory<Serial<Chireads>>);

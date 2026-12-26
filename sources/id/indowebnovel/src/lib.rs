// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/in/indowebnovel (IndoWebNovel.kt).

use nextreader_source_sdk::export_extended_source;
use nextreader_template_serial_fiction::{Grid, Profile, Serial};
use nextreader_template_simple_html::factory::Factory;

#[derive(Default)]
pub struct IndoWebNovel;

impl Profile for IndoWebNovel {
    const ID: &'static str = "org.nextreader.id.indowebnovel";
    const NAME: &'static str = "IndoWebNovel";
    const LANGUAGE: &'static str = "id";
    const ORIGIN: &'static str = "https://indowebnovel.id";
    const LATEST: &'static str = "/page/{page}/";
    const SEARCH: &'static str = "/page/{page}/?s={query}";
    const MAX_PAGE: u32 = 10;
    const GRID: Grid = Grid {
        row: ".flexbox3 .flexbox3-item", anchor: "a", title: "",
        use_title_attr: true, cover: "img",
    };
    const RESULTS: Grid = Grid {
        row: ".flexbox2 .flexbox2-item", anchor: "a", title: "",
        use_title_attr: true, cover: "img",
    };
    const TITLE: &'static str = ".series-title h2";
    const COVER: &'static str = ".series-thumb img";
    const DESCRIPTION: &'static str = ".series-synops p";
    const LINKS: &'static str = ".series-chapter li .flexch-infoz a[href]";
    const TITLED_LINKS: bool = true;
    const ARTICLE: &'static str = ".readersss";
}

export_extended_source!(Factory<Serial<IndoWebNovel>>);

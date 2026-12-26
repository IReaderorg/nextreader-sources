// Adapted from IReader-extensions, sources/multisrc/readwn/wuxiaspot.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_source_sdk::export_extended_source;
use nextreader_template_readwn::{Flavor, ReadWn};

#[derive(Default)]
pub struct Site;

impl Flavor for Site {
    const ID: &'static str = "org.nextreader.en.wuxiaspot";
    const NAME: &'static str = "Wuxia Space";
    const BASE: &'static str = "https://www.wuxiaspot.com";
}

export_extended_source!(ReadWn<Site>);

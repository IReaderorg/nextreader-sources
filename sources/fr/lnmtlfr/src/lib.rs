// Adapted from IReader-extensions. This Source Code Form is subject to
// the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was
// not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_madara::{Factory, Madara, Profile};

#[derive(Default)]
struct Origin;

impl Profile for Origin {
    const ID: &'static str = "org.nextreader.fr.lnmtlfr";
    const NAME: &'static str = "Lnmtlfr";
    const LANGUAGE: &'static str = "fr";
    const ORIGIN: &'static str = "https://lnmtlfr.com";
}

nextreader_source_sdk::export_extended_source!(Factory<Madara<Origin>>);

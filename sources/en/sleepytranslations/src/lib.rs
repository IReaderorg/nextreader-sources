// Adapted from IReader-extensions. This Source Code Form is subject to
// the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was
// not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

use nextreader_template_madara::{Factory, Madara, Profile};

#[derive(Default)]
struct Origin;

impl Profile for Origin {
    const ID: &'static str = "org.nextreader.en.sleepytranslations";
    const NAME: &'static str = "SleepyTranslations";
    const LANGUAGE: &'static str = "en";
    const ORIGIN: &'static str = "https://sleepytranslations.com";
    const ARCHIVE: &'static str = "series";
}

nextreader_source_sdk::export_extended_source!(Factory<Madara<Origin>>);

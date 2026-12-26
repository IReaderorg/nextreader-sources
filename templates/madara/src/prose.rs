// Adapted from IReader-extensions. This Source Code Form is subject to
// the terms of the Mozilla Public License, v. 2.0. If a copy of the MPL was
// not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;
use nextreader_source_sdk::host::{html::Node, utilities};
use nextreader_template_simple_html::factory::novel::text;

pub fn content<P: Profile>(key: &str, body: &str) -> Result<Vec<ChapterPageContent>, String> {
    if !chapter::<P>(key) { return Err(invalid()); }
    let doc = Node::parse(body)?;
    if doc.select_first(".chapter-protected, .chapter-locked, .post-password-form")?.is_some() {
        return Err(Failure::Subscription.into());
    }
    let mut result = Vec::new();
    if let Some(title) = text(&doc, "#chapter-heading, .reading-content .text-center")? {
        result.push(ChapterPageContent::Text { text: title });
    }
    let before = result.len();
    let mut bodies = doc.select(".reading-content > .text-left, .reading-content > .text-right")?;
    if bodies.is_empty() {
        for selector in [".reading-content", ".entry-content_wrap", ".text-left, .text-right"] {
            bodies = doc.select(selector)?;
            if !bodies.is_empty() { break; }
        }
    }
    let ordered = CHAPTER_HTML.supported();
    for root in bodies {
        if ordered {
            let skip = ".code-block, .adsbygoogle, .wp-biographia-container-around, .chapter-nav, .c-selectpicker, #chapter-heading, .text-center, .sharedaddy, .social-share, .ad-slot, .advertisement";
            let parts = utilities::chapter(&root.outer_html(), key, skip, &[P::ORIGIN])?;
            result.extend(parts);
        } else {
            // The older host can preserve conventional prose paragraphs but
            // cannot place mixed inline art or split embedded breaks reliably.
            if root.select_first("img, br")?.is_some() {
                return Err(Failure::Unsupported.into());
            }
            for paragraph in root.select("p")? {
                let text = paragraph.text().trim().to_owned();
                if !text.is_empty() { result.push(ChapterPageContent::Text { text }); }
            }
        }
    }
    if result.len() == before { return Err(Failure::Unavailable.into()); }
    Ok(result)
}

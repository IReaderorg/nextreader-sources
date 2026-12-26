// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from IReader-extensions, sources/ru/novelovh (NovelOvh.kt).

use super::{BASE, ChapterPageContent, Definition, INVALID, Use, Value, identifier, text};
use std::collections::BTreeMap;

#[derive(Default)]
struct Body {
    images: BTreeMap<String, String>,
    pages: Vec<ChapterPageContent>,
    line: String,
    remaining: usize,
    image_budget: usize,
}

impl Body {
    fn flush(&mut self) {
        let text = self.line.trim();
        if !text.is_empty() { self.pages.push(ChapterPageContent::Text { text: text.into() }); }
        self.line.clear();
    }

    fn visit(&mut self, nodes: &[Value], depth: u8) -> Result<(), String> {
        if depth > 16 || nodes.len() > self.remaining { return Err("source.limit".into()); }
        self.remaining -= nodes.len();
        for node in nodes {
            let kind = text(node, "type").ok_or(INVALID)?;
            match kind {
                "text" => self.line.push_str(node["text"].as_str().ok_or(INVALID)?),
                "hardBreak" => self.flush(),
                "horizontalRule" | "delimiter" => {
                    self.flush();
                    self.pages.push(ChapterPageContent::Text { text: "***".into() });
                }
                "image" => {
                    self.flush();
                    let ids = node.pointer("/attrs/pages").and_then(Value::as_array).ok_or(INVALID)?;
                    if ids.len() > 256 || self.pages.len().saturating_add(ids.len()) > 10_000 {
                        return Err("source.limit".into());
                    }
                    let alt = text(&node["attrs"], "alt").filter(|s| s.len() <= 1024);
                    for id in ids {
                        let id = identifier(id)?;
                        let Some(url) = self.images.get(&id) else { continue };
                        self.image_budget = self.image_budget
                            .checked_sub(url.len() + alt.map_or(0, str::len))
                            .ok_or("source.limit")?;
                        self.pages.push(ChapterPageContent::ImageUrl {
                            url: url.clone(), alt: alt.map(str::to_owned),
                        });
                    }
                }
                "paragraph" | "orderedList" | "bulletList" | "listItem" | "blockquote"
                | "heading" | "italic" | "bold" | "underline" => {
                    let block = !matches!(kind, "italic" | "bold" | "underline");
                    if block { self.flush(); }
                    if let Some(children) = node["content"].as_array() {
                        self.visit(children, depth + 1)?;
                    }
                    if block { self.flush(); }
                }
                _ => return Err("source.unsupported".into()),
            }
            if self.pages.len() > 10_000 { return Err("source.limit".into()); }
        }
        Ok(())
    }
}

pub(super) fn pages(def: &Definition<'_>, data: &Value) -> Result<Vec<ChapterPageContent>, String> {
    let mut body = Body { remaining: 20_000, image_budget: 1024 * 1024, ..Body::default() };
    for image in data["pages"].as_array().into_iter().flatten() {
        let Some(link) = text(image, "image") else { continue };
        if let Ok(url) = def.link(BASE, link, Use::Image) {
            body.images.insert(identifier(&image["id"])?, url);
        }
    }
    let tree = data.pointer("/content/content").and_then(Value::as_array).ok_or(INVALID)?;
    body.visit(tree, 0)?;
    body.flush();
    if body.pages.is_empty() { return Err("source.unavailable".into()); }
    Ok(body.pages)
}

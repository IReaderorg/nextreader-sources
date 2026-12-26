// Adapted from IReader-extensions, sources/en/ao3.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::*;

type Choices = &'static [(&'static str, &'static str)];
const SORTS: Choices = &[
    ("Hits", "hits"), ("Kudos", "kudos"), ("Comments", "comments"),
    ("Bookmarks", "bookmarks"), ("Word Count", "word_count"),
    ("Date Updated", "revised_at"), ("Date Posted", "created_at"),
];
const FIELDS: &[(&str, &str, Choices)] = &[
    ("creators", "Author", &[]),
    ("complete", "Completion", &[("All works", ""), ("Complete only", "T"), ("In progress only", "F")]),
    ("crossover", "Crossover", &[("All works", ""), ("Include crossovers", "T"), ("Exclude crossovers", "F")]),
    ("single_chapter", "Single Chapter", &[("All works", ""), ("Single chapter only", "1"), ("Multi-chapter only", "0")]),
    ("word_count", "Word Count (e.g. 1000-50000, >1000, <5000)", &[]),
    ("fandom_names", "Fandoms", &[]),
    ("character_names", "Characters", &[]),
    ("relationship_names", "Relationships", &[]),
    ("freeform_names", "Additional Tags", &[]),
    ("rating_ids", "Rating", &[
        ("Any", ""), ("Not Rated", "9"), ("General Audiences", "10"),
        ("Teen And Up Audiences", "11"), ("Mature", "12"), ("Explicit", "13"),
    ]),
];

// ABI 1 has single selections. Groups of three support every combination
// without asking readers to choose from a list of 64 combinations.
const GROUPS: &[(&str, &str, &str, Choices)] = &[
    ("warnings_1", "Warnings (1/2)", "archive_warning_ids", &[
        ("Creator Chose Not To Use Archive Warnings", "14"),
        ("Graphic Depictions Of Violence", "17"), ("Major Character Death", "18"),
    ]),
    ("warnings_2", "Warnings (2/2)", "archive_warning_ids", &[
        ("No Archive Warnings Apply", "16"), ("Rape/Non-Con", "19"), ("Underage", "20"),
    ]),
    ("categories_1", "Categories (1/2)", "category_ids", &[("F/F", "116"), ("F/M", "22"), ("Gen", "21")]),
    ("categories_2", "Categories (2/2)", "category_ids", &[("M/M", "23"), ("Multi", "2246"), ("Other", "24")]),
];

fn group_options(choices: Choices) -> Vec<String> {
    let mut options = vec!["Any".into()];
    for mask in 1..8 {
        let labels: Vec<_> = choices.iter().enumerate()
            .filter_map(|(i, &(label, _))| (mask & (1 << i) != 0).then_some(label)).collect();
        options.push(labels.join(" + "));
    }
    options
}

pub(super) fn definitions() -> Vec<FilterDef> {
    let select = |id: &str, label: &str, values: Choices| FilterDef::Select {
        id: id.into(), label: label.into(),
        options: values.iter().map(|&(name, _)| name.to_owned()).collect(),
    };
    let mut out = vec![select("sort", "Sort by", SORTS)];
    for &(id, label, values) in FIELDS {
        out.push(if values.is_empty() {
            FilterDef::Text { id: id.into(), label: label.into() }
        } else {
            select(id, label, values)
        });
    }
    for &(id, label, _, choices) in GROUPS {
        out.push(FilterDef::Select {
            id: id.into(), label: label.into(), options: group_options(choices),
        });
    }
    out
}

fn chosen(choices: Choices, value: &str) -> Result<&'static str, String> {
    choices.iter().find_map(|&(label, v)| (label == value).then_some(v)).ok_or_else(|| INVALID.into())
}

pub(super) fn url(page: u32, query: &str, values: &[FilterValue]) -> Result<String, String> {
    let mut fields = std::collections::BTreeMap::new();
    if values.len() > 15 { return Err(LIMIT.into()); }
    for value in values {
        if value.value.len() > 256 || value.value.chars().any(char::is_control)
            || fields.insert(value.id.as_str(), value.value.trim()).is_some()
        {
            return Err(INVALID.into());
        }
    }
    let mut sort = chosen(SORTS, fields.remove("sort").unwrap_or("Hits"))?;
    if sort == "hits" && !query.is_empty() { sort = "_score"; }
    let mut url = format!("{ORIGIN}/works/search?page={page}&work_search%5Blanguage_id%5D=en&work_search%5Bsort_column%5D={sort}&work_search%5Bsort_direction%5D=desc");
    let mut param = |name: &str, value: &str| {
        if !value.is_empty() {
            url.push_str(&format!("&work_search%5B{name}%5D={}", encode(value)));
        }
    };
    param("query", query);
    for &(id, _, choices) in FIELDS {
        if let Some(value) = fields.remove(id) {
            param(id, if choices.is_empty() { value } else { chosen(choices, value)? });
        }
    }
    for &(id, _, name, choices) in GROUPS {
        if let Some(input) = fields.remove(id) {
            let mask = group_options(choices).iter().position(|v| v == input).ok_or(INVALID)?;
            for (i, &(_, value)) in choices.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    param(&format!("{name}%5D%5B"), value);
                }
            }
        }
    }
    if !fields.is_empty() { return Err(UNSUPPORTED.into()); }
    if url.len() > 4096 { return Err(LIMIT.into()); }
    Ok(url)
}

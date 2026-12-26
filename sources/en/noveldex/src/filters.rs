// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from the public NovelDex catalog filters in IReader-extensions.

use super::{BASE, FilterDef, FilterValue, INVALID, encode_query_component};

const GENRES: &[&str] = &[
    "Any", "Action", "Adventure", "Campus", "Comedy", "Contemporary", "Contemporary Romance",
    "Dark Romance", "Display Name", "Drama", "Fantasy", "GameLit", "Gender Bender", "Harem",
    "Historical", "Historical Fantasy", "Horror", "Isekai", "Josei", "LitRPG", "Martial Arts",
    "Mecha", "Medical", "Melodrama", "Military", "Military Drama", "Mystery", "Omegaverse",
    "Political", "Psychological", "Psychological Drama", "Psychological Thriller", "Regression",
    "Revenge", "Reverse Harem", "Romance", "Romance Fantasy", "Romantic Comedy", "School Life",
    "Sci-Fi", "Seinen", "Shoujo", "Shoujo Ai", "Shounen", "Shounen Ai", "Slice of Life",
    "Sports", "Supernatural", "Survival", "Suspense", "Thriller", "Tragedy", "Virtual Reality",
    "Wuxia", "Xianxia", "Xuanhuan", "Yaoi", "Yuri",
];

const TAGS: &[&str] = &[
    "Any", "Academy", "Accelerated Growth", "Acting", "Action", "Adapted to Manhwa", "Adventure",
    "Adventurers", "Alternate World", "Antihero Protagonist", "Apocalypse", "Aristocracy",
    "Beautiful Female Lead", "Betrayal", "Business Management", "Calm Protagonist",
    "Character Growth", "Chat Rooms", "Childhood Friends", "Clever Protagonist", "Comedy",
    "Corruption", "Dark", "Dark Fantasy", "Demons", "Devoted Love Interests", "Drama",
    "Dungeons", "European Ambience", "Fantasy", "Fantasy Creatures", "Fantasy World",
    "Female Protagonist", "Game Elements", "Gender Bender", "Genius Protagonist",
    "Handsome Male Lead", "Hard-Working Protagonist", "Harem", "Heroes", "Hidden Abilities",
    "Hunters", "Isekai", "Kingdom Building", "Level System", "Light Novel", "Livestreaming",
    "Magic", "Male Protagonist", "Male to Female", "Martial Arts", "Medieval", "Military",
    "Misunderstandings", "Modern Day", "Modern Fantasy", "Monsters", "Nobles", "Obsessive Love",
    "Overpowered Protagonist", "Politics", "Possession", "Possessive Characters",
    "Protagonist Strong from the Start", "Pure Love", "Regression", "Regret", "Reincarnation",
    "Revenge", "Romance", "Romance Fantasy", "Royalty", "Schemes And Conspiracies",
    "School Life", "Second Chance", "Secret Identity", "Slice of Life", "Slow Romance",
    "Special Abilities", "Strong to Stronger", "Supernatural", "Survival", "Sword And Magic",
    "Sword Wielder", "System", "Tower Climbing", "Training", "Transmigration",
    "Transported into a Game World", "Urban Fantasy", "Wars", "Weak to Strong", "Yandere",
    "Yuri",
];

const FIELDS: &[(&str, &str, &[&str])] = &[
    ("sort", "Browse order", &[
        "Listing order", "Updated", "Trending", "Longest", "Bookmarked",
        "Rating", "Newest", "Alphabetical",
    ]),
    ("status", "Status", &[
        "Any", "Ongoing", "Completed", "Hiatus", "Dropped", "Discontinued", "Upcoming",
    ]),
    ("origin", "Browse origin", &["Any", "Korean", "Japanese", "Chinese", "Other"]),
    ("genre", "Genre 1", GENRES),
    ("genre2", "Genre 2", GENRES),
    ("genre3", "Genre 3", GENRES),
    ("exgenre", "Exclude genre", GENRES),
    ("tag", "Tag 1", TAGS),
    ("tag2", "Tag 2", TAGS),
    ("tag3", "Tag 3", TAGS),
    ("extag", "Exclude tag", TAGS),
    ("ch_min", "Minimum chapters when browsing", &["Any", "10", "25", "50", "100", "200", "500", "1000"]),
    ("sale", "Browse discounts", &["Any", "On sale"]),
];

pub(super) fn definitions() -> Vec<FilterDef> {
    FIELDS.iter().map(|&(id, label, options)| FilterDef::Select {
        id: id.into(),
        label: label.into(),
        options: options.iter().copied().map(String::from).collect(),
    }).collect()
}

#[derive(Default)]
pub(super) struct Query {
    sort: String,
    status: String,
    origin: String,
    genres: Vec<String>,
    tags: Vec<String>,
    exgenre: String,
    extag: String,
    minimum: String,
    sale: bool,
}

impl Query {
    pub(super) fn from_filters(filters: &[FilterValue]) -> Result<Self, String> {
        let mut query = Self::default();
        for field in filters {
            let id = field.id.as_str();
            let value = field.value.as_str();
            let (_, _, values) = FIELDS.iter().find(|f| f.0 == id).ok_or(INVALID)?;
            if !values.contains(&value) {
                return Err(INVALID.into());
            }
            if values.first() == Some(&value) {
                continue;
            }
            let term = slug(value);
            match id {
                "sort" => query.sort = term,
                "status" => query.status = value.to_ascii_uppercase(),
                "origin" => query.origin = term,
                "genre" | "genre2" | "genre3" => add(&mut query.genres, term),
                "tag" | "tag2" | "tag3" => add(&mut query.tags, term),
                "exgenre" => query.exgenre = term,
                "extag" => query.extag = term,
                "ch_min" => query.minimum = term,
                "sale" => query.sale = true,
                _ => return Err(INVALID.into()),
            }
        }
        Ok(query)
    }

    pub(super) fn catalog_url(&self, listing: &str, page: u32) -> Result<String, String> {
        if !matches!(listing, "popular" | "latest" | "updated" | "trending") {
            return Err(INVALID.into());
        }
        let sort = if self.sort.is_empty() { listing } else { self.sort.as_str() };
        let mut url = format!("{BASE}/api/ai/series?page={page}&limit=20&sort={sort}&nsfw=exclude");
        let mut param = |name: &str, value: &str| {
            if !value.is_empty() {
                url.push('&');
                url.push_str(name);
                url.push('=');
                url.push_str(&encode_query_component(value));
            }
        };
        param("status", &self.status);
        param("type", "novel");
        param("origin", &self.origin);
        param("genre", &self.genres.join(","));
        param("exgenre", &self.exgenre);
        param("tag", &self.tags.join(","));
        param("extag", &self.extag);
        param("ch_min", &self.minimum);
        if self.sale {
            param("sale", "true");
        }
        Ok(url)
    }

    // The title endpoint only accepts a query. Apply the same status and
    // inclusion/exclusion choices to its short result set as the legacy source.
    pub(super) fn matches(&self, status: &str, labels: &[String]) -> bool {
        let values: Vec<_> = labels.iter().map(|s| slug(s)).collect();
        let includes = |terms: &[String]| terms.is_empty() || terms.iter().any(|t| values.contains(t));
        (self.status.is_empty() || self.status.eq_ignore_ascii_case(status))
            && includes(&self.genres)
            && includes(&self.tags)
            && !values.contains(&self.exgenre)
            && !values.contains(&self.extag)
    }
}

fn slug(value: &str) -> String {
    value.trim().to_ascii_lowercase().replace(' ', "-")
}

fn add(values: &mut Vec<String>, value: String) {
    if !values.contains(&value) {
        values.push(value);
    }
}

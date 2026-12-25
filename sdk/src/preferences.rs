//! Optional, versioned source preferences. Secret and login fields only open
//! account controls for a reviewed origin. They never return a credential.
//! Values are strings; multi-selects use a JSON array at setting_get.
//! Use aliases for prior keys. Old schema values remain available on rollback.
use serde::{Deserialize, Serialize};

pub const ID: &str = "source.preferences";
pub const VERSION: u32 = 1;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub version: u32,
    pub items: Vec<Field>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Field {
    pub key: String,
    pub kind: String,
    pub label: String,
    pub hint: Option<String>,
    pub defaults: Vec<String>,
    pub choices: Vec<Choice>,
    pub min: Option<i32>,
    pub max: Option<i32>,
    pub step: Option<i32>,
    pub limit: Option<u32>,
    pub required: bool,
    pub origin: Option<String>,
    pub when: Option<Condition>,
    pub aliases: Vec<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub key: String,
    pub equals: String,
}

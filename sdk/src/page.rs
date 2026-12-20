//! Optional parsing of a page deliberately supplied by the reader. The host
//! checks the installation, page, origin and current approval before delivery.
//! This operation has no network access and carries no browser credentials.
use crate::protocol::HostHttpResponse;
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    BookDetails,
    Chapters,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Advertisement {
    pub version: u32,
    pub actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Page,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub op: Operation,
    pub version: u32,
    pub action: Action,
    pub book_key: String,
    pub url: String,
    pub html: String,
}

impl Command {
    /// Reuse a site's ordinary document parser without making a second request.
    pub fn into_response(self) -> HostHttpResponse {
        HostHttpResponse {
            status: 200,
            final_url: self.url,
            headers: Default::default(),
            body: self.html,
        }
    }
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Command")
            .field("version", &self.version)
            .field("action", &self.action)
            .finish_non_exhaustive()
    }
}

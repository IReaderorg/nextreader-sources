//! Optional source.storyboard v1 metadata for a source.content video segment.
//! Advertise it as optional. Without support the same track plays normally.
//! A sheet is one anonymous HTTPS JPEG/PNG on the selected video's origin.
use crate::{capabilities::Failure, content::{MetadataValue, Segment}};
use std::collections::BTreeMap;

pub const ID: &str = "source.storyboard";
pub const VERSION: u32 = 1;

pub struct Storyboard {
    /// Stable within the segment. Never use a signed URL as an identifier.
    pub id: String,
    pub url: String,
    pub columns: u32,
    pub rows: u32,
    /// Row-major frames. The last row may have unused cells.
    pub frames: u32,
    /// Frame zero covers [0, interval_ms). A single still covers all times.
    pub interval_ms: u32,
    /// Exclusive Unix timestamp in seconds, further limited by playback.
    pub expires_at: Option<u64>,
    pub preview_allowed: bool,
}

impl Storyboard {
    pub fn attach(self, segment: &mut Segment) -> Result<(), Failure> {
        if !self.preview_allowed {
            return Err(Failure::Permission);
        }
        let authority = self.url.strip_prefix("https://")
            .and_then(|s| s.split_once('/')).map(|(host, _)| host).unwrap_or_default();
        if segment.kind != "video" || segment.metadata.contains_key(ID) || segment.metadata.len() >= 32
            || self.id.len() > 96 || !self.id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            || !self.id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
            || authority.is_empty() || authority.contains(['@', '?']) || self.url.len() > 1024
            || self.url.contains(['\\', '#']) || self.url.chars().any(|c| c.is_control() || c.is_whitespace())
            || !(1..=16).contains(&self.columns) || !(1..=16).contains(&self.rows)
            || !(1..=self.columns * self.rows).contains(&self.frames)
            || !(500..=3_600_000).contains(&self.interval_ms)
            || self.expires_at.is_some_and(|s| !(1..=253_402_300_799).contains(&s))
        {
            return Err(Failure::InvalidResponse);
        }
        let mut values = BTreeMap::from([
            ("id".into(), self.id),
            ("url".into(), self.url),
            ("columns".into(), self.columns.to_string()),
            ("rows".into(), self.rows.to_string()),
            ("frames".into(), self.frames.to_string()),
            ("interval_ms".into(), self.interval_ms.to_string()),
            ("preview_allowed".into(), self.preview_allowed.to_string()),
        ]);
        if let Some(deadline) = self.expires_at {
            values.insert("expires_at".into(), deadline.to_string());
        }
        segment.metadata.insert(ID.into(), MetadataValue { version: VERSION, values });
        Ok(())
    }
}

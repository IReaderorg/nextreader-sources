//! Explicit TV and radio programme rights for source.content v1.
//! Advertise both source.content v1 and source.broadcast v1 as required when
//! serving broadcasts. Older hosts must not fall back to unrestricted media.
//! Guide-only entries can omit segments. All times are UTC Unix seconds.
use crate::{capabilities::Failure, content::{MetadataValue, Part}};
use std::collections::BTreeMap;

pub const ID: &str = "source.broadcast";
pub const VERSION: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    Tv,
    Radio,
}

pub struct Programme {
    pub kind: ChannelKind,
    pub channel: String,
    /// Omit both times for an always-on live channel.
    pub starts_at: Option<u64>,
    pub ends_at: Option<u64>,
    /// Exclusive deadline after ends_at. Omit for no replay.
    pub replay_until: Option<u64>,
    /// Can the reader play during the original window?
    pub live_allowed: bool,
    /// Seeking also requires the chosen track's seekable flag.
    pub seek_allowed: bool,
}

impl Programme {
    /// Add to a Part belonging to a tv, radio, broadcast, live or mixed work.
    /// Preserve its stable key, title, segments and unrelated metadata. Never
    /// authorize an offline download from a broadcast, even during replay.
    pub fn attach(self, part: &mut Part) -> Result<(), Failure> {
        if part.metadata.contains_key(ID) || (!part.kind.is_empty() && part.kind != "programme")
            || self.channel.is_empty() || self.channel.len() > 160
            || self.channel.trim() != self.channel || self.channel.contains("://")
            || self.channel.chars().any(|c| c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
            || self.kind == ChannelKind::Radio && part.segments.iter().any(|s| s.kind == "video")
        {
            return Err(Failure::InvalidResponse);
        }
        let mut values = BTreeMap::new();
        let kind = match self.kind {
            ChannelKind::Tv => "tv",
            ChannelKind::Radio => "radio",
        };
        values.insert("kind".into(), kind.to_owned());
        values.insert("channel".into(), self.channel);
        values.insert("live".into(), self.live_allowed.to_string());
        values.insert("seek".into(), self.seek_allowed.to_string());
        match (self.starts_at, self.ends_at) {
            (None, None) if self.live_allowed && self.replay_until.is_none() => (),
            (Some(start), Some(end)) if start > 0 && start < end && end <= 253_402_300_799 => {
                values.insert("starts_at".into(), start.to_string());
                values.insert("ends_at".into(), end.to_string());
                if let Some(until) = self.replay_until {
                    if until <= end || until > 253_402_300_799 {
                        return Err(Failure::InvalidResponse);
                    }
                    values.insert("replay_until".into(), until.to_string());
                }
            }
            _ => return Err(Failure::InvalidResponse),
        }
        part.kind = "programme".into();
        part.metadata.insert(ID.into(), MetadataValue { version: VERSION, values });
        Ok(())
    }
}

//! Content v1 builders. The caller supplies stable identities separately
//! from temporary locations. Playback, seeking, casting and offline rights
//! remain opt-in on each returned Track.
use super::{INVALID, LIMIT};
use crate::capabilities::Failure;
use crate::content::{Page, Part, Request, Segment, Track, Work};
use crate::host::utilities::PlaylistEntry;
use crate::protocol::ChapterPageContent;

#[derive(Clone, Copy)]
pub struct Edition<'a> {
    pub work_kind: &'a str,
    pub part_kind: &'a str,
    pub primary: &'a str,
    pub direction: Option<&'a str>,
    pub language: Option<&'a str>,
}

impl Edition<'_> {
    pub fn manga() -> Self {
        Self {
            work_kind: "manga", part_kind: "chapter", primary: "image",
            direction: Some("rtl"), language: None,
        }
    }

    pub fn video() -> Self {
        Self {
            work_kind: "series", part_kind: "episode", primary: "video",
            direction: None, language: None,
        }
    }

    pub fn audio() -> Self {
        Self { work_kind: "audiobook", part_kind: "chapter", primary: "audio", ..Self::video() }
    }

    pub fn work(&self, key: &str, title: &str, parts: Vec<Part>) -> Work {
        Work {
            key: key.into(), title: title.into(), kind: self.work_kind.into(),
            language: self.language.map(str::to_owned), parts, ..Work::default()
        }
    }

    pub fn part(&self, key: &str, title: &str, segments: Vec<Segment>) -> Part {
        Part {
            key: key.into(), title: title.into(), kind: self.part_kind.into(),
            language: self.language.map(str::to_owned),
            direction: self.direction.map(str::to_owned), segments, ..Part::default()
        }
    }

    pub fn segment(&self, key: &str, tracks: Vec<Track>) -> Segment {
        Segment { key: key.into(), kind: self.primary.into(), tracks, ..Segment::default() }
    }

    /// Convert one host-parsed playlist variant. A fragment of a media
    /// stream, initialization segment or unrelated rendition is not a choice.
    pub fn rendition(
        &self,
        key: &str,
        label: &str,
        format: &str,
        item: PlaylistEntry,
    ) -> Result<Track, String> {
        if item.kind != "variant" || !matches!(self.primary, "video" | "audio") {
            return Err(INVALID.into());
        }
        let mut track = Track::file(key, self.primary, label, item.url);
        track.adaptive = format == "hls";
        track.format = if track.adaptive { Some(format.into()) } else { item.mime_type };
        track.codec = item.codecs;
        track.language = self.language.map(str::to_owned);
        track.bitrate = item.bandwidth.map(u32::try_from).transpose().map_err(|_| LIMIT)?;
        track.width = item.width;
        track.height = item.height;
        track.duration_ms = item.duration_ms;
        Ok(track)
    }
}

/// Keep source-supplied page IDs in document order, including mixed chapters.
/// The image track uses a separate key so either level can be selected.
pub fn pages(
    rows: impl IntoIterator<Item = (String, ChapterPageContent)>,
) -> Result<Vec<Segment>, String> {
    let mut segments = Vec::new();
    for (key, page) in rows {
        if segments.len() >= 2048 || key.len() > 250 {
            return Err(LIMIT.into());
        }
        segments.push(match page {
            ChapterPageContent::Text { text } => Segment::text(&key, "plain", text),
            ChapterPageContent::Html { html } => Segment::text(&key, "html", html),
            ChapterPageContent::ImageUrl { url, alt } => Segment {
                tracks: vec![Track::file(&format!("{key}.image"), "image", &key, url)],
                key, kind: "image".into(), alt: alt.filter(|s| !s.trim().is_empty()),
                ..Segment::default()
            },
        });
    }
    if segments.is_empty() { return Err(INVALID.into()); }
    Ok(segments)
}

pub fn subtitle(key: &str, language: &str, format: &str, url: String) -> Track {
    let mut track = Track::file(key, "subtitle", language, url);
    track.language = Some(language.into());
    track.format = Some(format.into());
    track
}

/// Apply the selection to an already prepared, single-page work. Resolution
/// is offline. Only the selected track or a selected segment's primary track
/// is materialized. Other handles, including subtitles, remain deferred.
pub fn select(
    request: &Request,
    mut work: Work,
    resolve: impl FnOnce(&str) -> Result<(String, Option<u64>), Failure>,
) -> Result<Page, Failure> {
    if request.work_key != work.key {
        return Err(Failure::Removed);
    }
    if request.cursor.is_some() {
        return Err(Failure::Unsupported);
    }
    if let Some(part_key) = &request.part_key {
        work.parts.retain(|p| p.key == *part_key);
        if work.parts.len() != 1 {
            return Err(Failure::Removed);
        }
    }
    if let Some(asset) = &request.asset_key {
        if request.part_key.is_none() {
            return Err(Failure::InvalidResponse);
        }
        let part = work.parts.first_mut().ok_or(Failure::Removed)?;
        let segment = part.segments.iter_mut().find(|s| {
            s.key == *asset || s.tracks.iter().any(|t| t.key == *asset)
        }).ok_or(Failure::Removed)?;
        let primary = segment.key == *asset;
        if primary && (segment.text.is_some()
            || segment.kind == "subtitle" && !segment.transcript.is_empty())
        {
            return Ok(work.into());
        }
        let track = segment.tracks.iter_mut().find(|t| {
            if primary { t.kind == segment.kind } else { t.key == *asset }
        }).ok_or(Failure::Removed)?;
        if let Some(handle) = track.deferred_key.take() {
            let (url, expiry) = resolve(&handle)?;
            track.url = Some(url);
            track.expires_at = expiry;
        }
        if track.url.is_none() {
            return Err(Failure::InvalidResponse);
        }
    }
    Ok(work.into())
}

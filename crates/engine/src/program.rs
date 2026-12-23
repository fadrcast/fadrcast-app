// SPDX-License-Identifier: AGPL-3.0-only
//! What the engine asks Fadrcast while it plays.

use async_trait::async_trait;
use std::path::PathBuf;

/// Decides what goes on air. The engine asks for one item at a time, one track ahead.
#[async_trait]
pub trait Program: Send + Sync {
    /// The next item, or `None` to let the engine play any file of the music folder.
    async fn next(&self) -> Option<Item>;
    /// Whether this person may take the air live.
    async fn authorize_live(&self, user: &str, password: &str) -> bool;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    /// Identifiers given back in [`crate::TrackStarted`] when the item goes on air.
    pub track_id: i64,
    pub playlist_id: Option<i64>,
    pub kind: Kind,
    pub title: String,
    pub artist: Option<String>,
    /// Volume correction, in decibels.
    pub gain: f64,
    /// Crossfade with the neighbours, in seconds. The shorter of the two wins, and only music is mixed.
    pub crossfade: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Music,
    Jingle,
    Podcast,
    Ad,
    Live,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Music => "music",
            Self::Jingle => "jingle",
            Self::Podcast => "podcast",
            Self::Ad => "ad",
            Self::Live => "live",
        }
    }

    pub(crate) fn parse(kind: &str) -> Self {
        match kind {
            "jingle" => Self::Jingle,
            "podcast" => Self::Podcast,
            "ad" => Self::Ad,
            "live" => Self::Live,
            _ => Self::Music,
        }
    }
}

impl Item {
    /// The item as a Liquidsoap request.
    pub(crate) fn to_request(&self) -> String {
        let crossfade = if self.kind == Kind::Music { self.crossfade.max(0.) } else { 0. };
        let mut fields = vec![
            ("fadrcast_id", self.track_id.to_string()),
            ("fadrcast_kind", self.kind.as_str().to_owned()),
            ("fadrcast_gain", format!("{:.2} dB", self.gain)),
            ("liq_cross_duration", format!("{crossfade:.2}")),
            ("title", self.title.clone()),
            // Always there, so that a tag of the file never comes back when the field was emptied.
            ("artist", self.artist.clone().unwrap_or_default()),
        ];
        if let Some(playlist) = self.playlist_id {
            fields.push(("fadrcast_playlist", playlist.to_string()));
        }
        let fields: Vec<_> = fields.into_iter().map(|(name, value)| format!("{name}={}", quoted(&value))).collect();
        format!("annotate:{}:{}", fields.join(","), self.path.display())
    }
}

fn quoted(value: &str) -> String {
    let value: String = value.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_carries_everything_the_script_needs() {
        let mut item = Item {
            path: "/music/a: b.mp3".into(),
            track_id: 7,
            playlist_id: Some(2),
            kind: Kind::Music,
            title: "Say \"hi\",\n\\o/".into(),
            artist: None,
            gain: -3.456,
            crossfade: 2.,
        };
        assert_eq!(
            item.to_request(),
            r#"annotate:fadrcast_id="7",fadrcast_kind="music",fadrcast_gain="-3.46 dB",liq_cross_duration="2.00",title="Say \"hi\", \\o/",artist="",fadrcast_playlist="2":/music/a: b.mp3"#
        );
        item.kind = Kind::Jingle;
        assert!(item.to_request().contains(r#"liq_cross_duration="0.00""#));
    }
}

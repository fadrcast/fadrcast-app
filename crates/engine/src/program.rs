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

#[derive(Debug, Clone, Default, PartialEq)]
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
    /// The part of the file that plays, in seconds: from the start of the file, and to its end when empty.
    pub starts_at: f64,
    pub ends_at: Option<f64>,
    /// Seconds before its end from which the next item may play over it.
    pub tail: f64,
    /// How it starts over the end of the item chosen before it.
    pub mix: Mix,
}

/// The start of an item over the end of the previous one, which fades out meanwhile.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mix {
    /// Zero: one after the other.
    pub seconds: f64,
    /// Whether it fades in, or starts at its full volume.
    pub fade_in: bool,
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

/// Duration of a frame of Liquidsoap, in seconds. It uses one before it knows how a track starts over another:
/// without it, that track would be late.
const FRAME: f64 = 0.02;

impl Item {
    /// The item as a Liquidsoap request.
    pub(crate) fn to_request(&self) -> String {
        let mut fields = vec![
            ("fadrcast_id", self.track_id.to_string()),
            ("fadrcast_kind", self.kind.as_str().to_owned()),
            ("fadrcast_gain", format!("{:.2} dB", self.gain)),
            ("liq_cross_end_duration", format!("{:.3}", if self.tail > 0. { self.tail + FRAME } else { 0. })),
            ("liq_cross_start_duration", format!("{:.3}", self.mix.seconds.max(0.))),
            ("fadrcast_fade_in", self.mix.fade_in.to_string()),
            ("title", self.title.clone()),
            // Always there, so that a tag of the file never comes back when the field was emptied.
            ("artist", self.artist.clone().unwrap_or_default()),
        ];
        if self.starts_at > 0. {
            fields.push(("liq_cue_in", format!("{:.3}", self.starts_at)));
        }
        if let Some(ends_at) = self.ends_at {
            fields.push(("liq_cue_out", format!("{ends_at:.3}")));
        }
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
            starts_at: 0.,
            ends_at: Some(180.5),
            tail: 2.,
            mix: Mix { seconds: 1.5, fade_in: true },
        };
        assert_eq!(
            item.to_request(),
            r#"annotate:fadrcast_id="7",fadrcast_kind="music",fadrcast_gain="-3.46 dB",liq_cross_end_duration="2.020",liq_cross_start_duration="1.500",fadrcast_fade_in="true",title="Say \"hi\", \\o/",artist="",liq_cue_out="180.500",fadrcast_playlist="2":/music/a: b.mp3"#
        );
        item.starts_at = 0.25;
        assert!(item.to_request().contains(r#"liq_cue_in="0.250""#));
    }
}

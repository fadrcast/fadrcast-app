// SPDX-License-Identifier: AGPL-3.0-only
//! What the editor of the points of a track needs.

use super::api_error;
use crate::channels::Channels;
use crate::models::{Point, Station, Track, merge};
use crate::waveforms;
use fadrcast_library::{LONGEST_MIX_MS, Points, analyse, excerpt};
use laravel::http::File;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use std::path::PathBuf;

/// In milliseconds from the start of the file. What is not said goes back to the suggestion of the last scan.
#[laravel::input]
#[validate(authenticated)]
pub struct Chosen {
    start: Sometimes<Option<i64>>,
    intro: Sometimes<Option<i64>>,
    next: Sometimes<Option<i64>>,
    end: Sometimes<Option<i64>>,
}

pub async fn set(
    channels: Inject<Channels>,
    station: Station,
    mut track: Track,
    Valid(input): Valid<Chosen>,
) -> laravel::Result<Json<Track>> {
    let mut by_hand = Vec::new();
    let mut take = |point, value: Sometimes<Option<i64>>| match value {
        Sometimes::Present(value) => {
            by_hand.push(point);
            value
        }
        Sometimes::Missing => None,
    };
    let chosen = Points {
        start: take(Point::Start, input.start),
        intro: take(Point::Intro, input.intro),
        next: take(Point::Next, input.next),
        end: take(Point::End, input.end),
    };
    let points = merge(chosen, &by_hand, *track.points_found, track.duration_ms);
    if points != points.within(track.duration_ms) {
        let longest = LONGEST_MIX_MS / 1000;
        invalid!(points => format!(
            "The points must follow each other in the file, and the next track start at most {longest} s before the end."
        ));
    }
    update!(track { points, points_by_hand: by_hand }).await?;
    channels.of(&station).refresh();
    Ok(Json(track))
}

/// One byte for each 20 ms: the highest sample.
pub async fn waveform(channels: Inject<Channels>, station: Station, track: Track) -> laravel::Result<Response> {
    let (folder, file) = (waveforms::folder(), playable(&channels, &station, &track)?);
    let waveform = laravel::task::spawn_blocking(move || match std::fs::read(folder.join(&track.fingerprint)) {
        Ok(waveform) => Ok(waveform),
        // Not in backups, and older stations do not have it yet.
        Err(_) => {
            let waveform = analyse(&file)?.waveform;
            waveforms::keep(&folder, &track.fingerprint, &waveform)?;
            Ok(waveform)
        }
    });
    let waveform = waveform.await?.map_err(api_error)?;
    Ok(bytes(waveform, "application/octet-stream"))
}

#[laravel::query]
pub struct Excerpt {
    #[default]
    #[validate(between(0, 86_400_000))]
    from: i64,
    #[default = 10_000]
    #[validate(between(1, 90_000))]
    length: i64,
}

/// A part of the track as it sounds on air, in WAV: browsers play it to the millisecond.
pub async fn listen(
    channels: Inject<Channels>,
    station: Station,
    track: Track,
    Query(part): Query<Excerpt>,
) -> laravel::Result<Response> {
    let (file, gain) = (playable(&channels, &station, &track)?, track.gain(&station));
    let sound = laravel::task::spawn_blocking(move || excerpt(&file, part.from, part.length, gain));
    Ok(bytes(sound.await?.map_err(api_error)?, "audio/wav"))
}

/// The whole file as it is. Players ask for the parts they need.
pub async fn file(channels: Inject<Channels>, station: Station, track: Track) -> laravel::Result<File> {
    let file = playable(&channels, &station, &track)?;
    Ok(File::new(file).with_header("cache-control", "private, no-cache"))
}

fn playable(channels: &Channels, station: &Station, track: &Track) -> laravel::Result<PathBuf> {
    let file = channels.of(station).library.media.join(&track.path);
    if track.error.is_some() || !file.is_file() {
        return Err(laravel::abort_with(409, "This file cannot be played."));
    }
    Ok(file)
}

fn bytes(content: Vec<u8>, kind: &'static str) -> Response {
    let headers = [("content-type", kind), ("cache-control", "private, no-cache")];
    (headers, content).into_response()
}

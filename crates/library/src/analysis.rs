// SPDX-License-Identifier: AGPL-3.0-only
use crate::background;
use ebur128::{EbuR128, Mode};
use fadrcast_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

/// How loud a file sounds (EBU R 128).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Average loudness, in LUFS. `None` for silence.
    pub integrated: Option<f64>,
    /// Highest peak between samples, in dBTP.
    pub peak: f64,
    /// Exact duration, counted while decoding.
    pub duration_ms: i64,
}

impl Loudness {
    /// Highest peak left after the correction, so that encoding does not clip.
    const CEILING: f64 = -1.;

    /// Correction to apply to reach `target` LUFS without saturating.
    pub fn gain(&self, target: f64) -> f64 {
        match self.integrated {
            Some(integrated) => (target - integrated).min(Self::CEILING - self.peak).clamp(-30., 30.),
            None => 0.,
        }
    }
}

/// Blocks per second of what is measured along a file.
pub const BLOCKS: u32 = 50;
const BLOCK_MS: i64 = 1000 / BLOCKS as i64;

/// Where a file starts, lets the next one start and ends, in milliseconds. Empty: nothing special there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export_to = "api.ts"))]
pub struct Points {
    /// Skips the silence of the beginning.
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub start: Option<i64>,
    /// End of the introduction: until there, someone may speak over the track.
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub intro: Option<i64>,
    /// The next track starts there, over the end of this one.
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub next: Option<i64>,
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub end: Option<i64>,
}

impl Points {
    /// Without those that make no sense in a file of this duration, or next to the others.
    #[must_use]
    pub fn within(self, duration_ms: i64) -> Self {
        let start = self.start.filter(|start| (0..duration_ms).contains(start));
        let from = start.unwrap_or(0);
        let end = self.end.filter(|end| *end > from && *end <= duration_ms);
        let to = end.unwrap_or(duration_ms);
        let intro = self.intro.filter(|intro| *intro >= from && *intro <= to);
        let next = self.next.filter(|next| *next > from && *next <= to && to - next <= LONGEST_MIX_MS);
        Self { start, intro, next, end }
    }
}

/// Everything learnt by decoding a file.
#[derive(Debug, Clone)]
pub struct Analysis {
    pub loudness: Loudness,
    /// Suggested from the volume at both ends.
    pub points: Points,
    /// Highest sample of each block, from 0 to 255.
    pub waveform: Vec<u8>,
}

/// Decode the whole file and measure it. Takes about a second for a song, when its turn has come.
pub fn analyse(file: &Path) -> Result<Analysis> {
    background::run(|| measure(file))
}

fn measure(file: &Path) -> Result<Analysis> {
    let mut decoder = Decoder::open(file)?;
    let mut meter: Option<EbuR128> = None;
    let mut frames = 0u64;
    let mut waveform = Vec::new();
    let mut powers = Vec::new();
    let (mut highest, mut sum, mut count) = (0f32, 0f64, 0u32);
    while let Some((rate, channels)) = decoder.next()? {
        let samples = &decoder.samples;
        let meter = match &mut meter {
            Some(meter) => meter,
            none => none.insert(EbuR128::new(channels, rate, Mode::I | Mode::TRUE_PEAK).map_err(|e| undecodable(&e))?),
        };
        meter.add_frames_f32(samples).map_err(|e| undecodable(&e))?;
        for frame in samples.chunks_exact(channels as usize) {
            highest = frame.iter().fold(highest, |highest, sample| highest.max(sample.abs()));
            sum += frame.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / f64::from(channels);
            count += 1;
            if count == rate / BLOCKS {
                waveform.push((highest.min(1.) * 255.).round() as u8);
                powers.push(sum / f64::from(count));
                (highest, sum, count) = (0., 0., 0);
            }
        }
        frames += samples.len() as u64 / u64::from(channels);
    }
    let meter = meter.ok_or_else(|| undecodable(&"no sound in the file"))?;
    let (channels, rate) = (meter.channels(), meter.rate());
    let peak = (0..channels).filter_map(|channel| meter.true_peak(channel).ok()).fold(0f64, f64::max);
    let loudness = Loudness {
        integrated: meter.loudness_global().ok().filter(|loudness| loudness.is_finite()),
        peak: 20. * peak.max(1e-6).log10(),
        duration_ms: i64::try_from(frames * 1000 / u64::from(rate.max(1))).unwrap_or_default(),
    };
    Ok(Analysis { loudness, points: suggest(&powers, &loudness), waveform })
}

/// Below the average loudness by this much, in decibels: silence at both ends, and the end of what matters.
const SILENCE: f64 = 35.;
const FADED: f64 = 12.;
/// Longest time two tracks play together, and the shortest one worth it.
pub const LONGEST_MIX_MS: i64 = 30_000;
const LONGEST_SUGGESTED_MIX_MS: i64 = 15_000;
const SHORTEST_MIX_MS: i64 = 500;

fn suggest(powers: &[f64], loudness: &Loudness) -> Points {
    let Some(average) = loudness.integrated else { return Points::default() };
    let is_above = |power: f64, below: f64| 10. * power.max(1e-12).log10() > average - below;
    let is_heard = |power: &f64| is_above(*power, SILENCE);
    let (Some(first), Some(last)) = (powers.iter().position(is_heard), powers.iter().rposition(is_heard)) else {
        return Points::default();
    };
    let start = (first as i64 - 1).max(0) * BLOCK_MS;
    let end = ((last as i64 + 2) * BLOCK_MS).min(loudness.duration_ms);
    // Over 400 ms: a single beat is not the end of the track.
    let window = 20;
    let next = powers[..=last]
        .windows(window)
        .rposition(|powers| is_above(powers.iter().sum::<f64>() / window as f64, FADED))
        .map(|index| ((index + window) as i64 * BLOCK_MS).max(end - LONGEST_SUGGESTED_MIX_MS))
        // A track that stops at once is mixed like those of any station.
        .filter(|next| *next > start && end - next >= SHORTEST_MIX_MS);
    // A few hundredths of a second are not worth a point.
    Points {
        start: Some(start).filter(|start| *start >= 100),
        intro: None,
        next,
        end: Some(end).filter(|end| loudness.duration_ms - end >= 100),
    }
}

/// A part of a file, as WAV.
pub fn excerpt(file: &Path, from_ms: i64, length_ms: i64, gain: f64) -> Result<Vec<u8>> {
    let mut decoder = Decoder::open(file)?;
    decoder.seek(from_ms);
    let factor = 10f64.powf(gain / 20.) as f32;
    let mut data = Vec::new();
    let mut format = None;
    while let Some((rate, channels)) = decoder.next()? {
        format = Some((rate, channels));
        let mut position = decoder.position(rate);
        let at = |ms: i64| ms.max(0) as u64 * u64::from(rate) / 1000;
        let (from, to) = (at(from_ms), at(from_ms + length_ms));
        for frame in decoder.samples.chunks_exact(channels as usize) {
            // Two channels are enough to listen to a point.
            if (from..to).contains(&position) {
                for sample in frame.iter().take(2) {
                    data.extend((((sample * factor).clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes());
                }
            }
            position += 1;
        }
        if position >= to {
            break;
        }
    }
    let (rate, channels) = format.ok_or_else(|| undecodable(&"no sound in the file"))?;
    let channels = channels.min(2) as u16;
    let size = data.len() as u32;
    let mut wav = Vec::with_capacity(data.len() + 44);
    wav.extend(b"RIFF");
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * u32::from(channels) * 2).to_le_bytes());
    wav.extend((channels * 2).to_le_bytes());
    wav.extend(b"\x10\0data");
    wav.extend(size.to_le_bytes());
    wav.extend(data);
    Ok(wav)
}

fn undecodable(reason: &dyn std::fmt::Display) -> Error {
    Error::Storage(format!("cannot decode: {reason}"))
}

/// Reads the sound of a file, bit by bit.
/// A file without the ID3 tags it starts with. Text in UTF-16 starts with `FF FE`, which looks like the first frame of an
/// MP3: the decoder would take the tags for sound, and give up on the rest.
struct Sound {
    file: File,
    start: u64,
    length: u64,
}

impl Sound {
    fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        let mut start = 0;
        loop {
            let mut header = [0; 10];
            file.seek(SeekFrom::Start(start))?;
            let is_tag = file.read_exact(&mut header).is_ok()
                && header.starts_with(b"ID3")
                && header[6..].iter().all(|byte| *byte < 0x80);
            let length = header[6..].iter().fold(0, |length, byte| length << 7 | u64::from(*byte));
            let footer = if header[5] & 0x10 == 0 { 0 } else { 10 };
            let end = start + 10 + length + footer;
            // A tag that says it is longer than the file hides nothing worth skipping.
            if !is_tag || end >= size {
                break;
            }
            start = end;
        }
        file.seek(SeekFrom::Start(start))?;
        Ok(Self { file, start, length: size - start })
    }
}

impl Read for Sound {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

impl Seek for Sound {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(place) => SeekFrom::Start(self.start + place),
            other => other,
        };
        let place = self.file.seek(to)?;
        place.checked_sub(self.start).ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
}

impl MediaSource for Sound {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.length)
    }
}

struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    samples: Vec<f32>,
    shape: Option<(u32, u32)>,
    time_base: Option<TimeBase>,
    /// When what was just decoded starts.
    seconds: f64,
}

impl Decoder {
    fn open(file: &Path) -> Result<Self> {
        let source = Sound::open(file).map_err(|e| undecodable(&e))?;
        let mut hint = Hint::new();
        if let Some(extension) = file.extension().and_then(|extension| extension.to_str()) {
            hint.with_extension(extension);
        }
        let source = MediaSourceStream::new(Box::new(source), Default::default());
        let format = symphonia::default::get_probe()
            .probe(&hint, source, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| undecodable(&e))?;
        let track = format.default_track(TrackType::Audio).ok_or_else(|| undecodable(&"no audio track"))?;
        let track_id = track.id;
        let parameters = track
            .codec_params
            .as_ref()
            .and_then(|parameters| parameters.audio())
            .ok_or_else(|| undecodable(&"unknown codec"))?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(parameters, &AudioDecoderOptions::default())
            .map_err(|e| undecodable(&e))?;
        let time_base = track.time_base;
        Ok(Self { format, decoder, track_id, samples: Vec::new(), shape: None, time_base, seconds: 0. })
    }

    /// Decode what comes next into `samples`, interleaved. Returns their rate and number of channels.
    fn next(&mut self) -> Result<Option<(u32, u32)>> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(None),
                // A file cut short is still worth what could be read.
                Err(_) if self.shape.is_some() => return Ok(None),
                Err(e) => return Err(undecodable(&e)),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let audio = match self.decoder.decode(&packet) {
                Ok(audio) => audio,
                Err(DecodeError::DecodeError(_) | DecodeError::IoError(_)) => continue,
                Err(e) => return Err(undecodable(&e)),
            };
            let shape = (audio.spec().rate(), (audio.spec().channels().count() as u32).max(1));
            if *self.shape.get_or_insert(shape) != shape {
                return Err(undecodable(&"the format changes in the middle of the file"));
            }
            audio.copy_to_vec_interleaved(&mut self.samples);
            let time = self.time_base.and_then(|base| base.calc_time(packet.pts));
            self.seconds = time.map_or(0., |time| time.as_secs_f64());
            return Ok(Some(shape));
        }
    }

    /// Go shortly before this time, to spare the decoding of a long file. Otherwise, it is read from the start.
    fn seek(&mut self, ms: i64) {
        // What is right after a jump may be missing sound that came before.
        let to = Time::from_millis((ms - 500).max(0));
        if self.format.seek(SeekMode::Accurate, SeekTo::Time { time: to, track_id: Some(self.track_id) }).is_ok() {
            self.decoder.reset();
        }
    }

    /// Place in the file of what was just decoded, in frames.
    fn position(&self, rate: u32) -> u64 {
        (self.seconds.max(0.) * f64::from(rate)).round() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stereo 16-bit WAV file with a 1 kHz tone.
    fn tone(name: &str, amplitude: f64) -> std::path::PathBuf {
        let (rate, seconds) = (48_000u32, 4u32);
        let mut data = Vec::new();
        for frame in 0..rate * seconds {
            let angle = f64::from(frame) * 1000. * std::f64::consts::TAU / f64::from(rate);
            let sample = (angle.sin() * amplitude * 32767.) as i16;
            data.extend([sample.to_le_bytes(), sample.to_le_bytes()].concat());
        }
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 4).to_le_bytes());
        wav.extend(b"\x04\0\x10\0data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        let file = std::env::temp_dir().join(format!("fadrcast-{name}-{}.wav", std::process::id()));
        std::fs::write(&file, wav).unwrap();
        file
    }

    #[test]
    fn measures_a_reference_tone() {
        // By definition, a stereo 1 kHz tone at -20 dBFS has a loudness of -20 LUFS.
        let file = tone("reference", 0.1);
        let Analysis { loudness, points, waveform } = analyse(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert!((loudness.integrated.unwrap() + 20.).abs() < 0.2, "{loudness:?}");
        assert!((loudness.peak + 20.).abs() < 0.2, "{loudness:?}");
        assert_eq!(loudness.duration_ms, 4000);
        assert!((loudness.gain(-16.) - 4.).abs() < 0.2);
        assert_eq!(points, Points::default(), "it starts and stops at once");
        assert_eq!(waveform.len(), 200);
        assert!(waveform.iter().all(|peak| (25..=26).contains(peak)));
    }

    #[test]
    fn points_come_from_the_volume_at_both_ends() {
        let loudness = Loudness { integrated: Some(-20.), peak: -3., duration_ms: 20_000 };
        let power = |level: f64| 10f64.powf(level / 10.);
        // Silence for 1 s, sound until 12 s, then 6 s to fade away and 2 s of silence.
        let powers: Vec<_> = (0..1000)
            .map(|block| match block {
                0..50 | 900.. => 0.,
                50..600 => power(-20.),
                _ => power(-20. - f64::from(block - 600) / 10.),
            })
            .collect();
        let points = suggest(&powers, &loudness);
        assert_eq!(points.start, Some(980));
        assert_eq!(points.end, Some(18_020));
        // 12 dB less after 120 blocks.
        let next = points.next.unwrap();
        assert!((14_400..15_000).contains(&next), "{next}");
        assert_eq!(points.intro, None, "the volume does not tell when someone starts singing");

        let endless: Vec<_> = (0..5000).map(|block| if block < 100 { power(-20.) } else { power(-40.) }).collect();
        let loudness = Loudness { duration_ms: 100_000, ..loudness };
        assert_eq!(suggest(&endless, &loudness).next, Some(85_000), "tracks do not play together for ever");
    }

    #[test]
    fn points_that_make_no_sense_are_left_out() {
        let points = |start, next, end| Points { start, intro: None, next, end };
        let fine = points(Some(1000), Some(50_000), Some(58_000));
        assert_eq!(fine.within(60_000), fine);
        assert_eq!(fine.within(55_000), points(Some(1000), Some(50_000), None), "the file got shorter");
        assert_eq!(points(None, Some(20_000), None).within(60_000).next, None, "too long together");
        assert_eq!(points(Some(9000), Some(8000), Some(8500)).within(60_000), points(Some(9000), None, None));
    }

    #[test]
    fn an_excerpt_is_cut_at_the_right_place() {
        let file = tone("excerpt", 0.1);
        let whole = excerpt(&file, 0, 4000, 0.).unwrap();
        assert_eq!(whole.len(), 44 + 4 * 192_000);
        let part = excerpt(&file, 2500, 1000, 0.).unwrap();
        assert_eq!(part.len(), 44 + 4 * 48_000);
        assert!(part[44..] == whole[44 + 4 * 120_000..][..4 * 48_000]);
        assert_eq!(excerpt(&file, 3500, 1000, 0.).unwrap().len(), 44 + 4 * 24_000, "nothing after the end");
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn tags_are_not_taken_for_sound() {
        let file = tone("tagged", 0.1);
        let sound = std::fs::read(&file).unwrap();
        // Two tags, the first one with a footer. 300 bytes of `FF FE`: 2 * 128 + 44.
        let tag = |flags: u8| [b"ID3\x03\0", &[flags, 0, 0, 2, 44][..], &[0xFF, 0xFE].repeat(150)].concat();
        let tagged = [&tag(0x10)[..], &[0; 10], &tag(0), &sound].concat();
        std::fs::write(&file, tagged).unwrap();
        let mut decoder = Sound::open(&file).unwrap();
        let mut read = Vec::new();
        decoder.read_to_end(&mut read).unwrap();
        assert!(read == sound);
        assert_eq!(decoder.seek(SeekFrom::Start(4)).unwrap(), 4);
        assert_eq!(decoder.seek(SeekFrom::End(0)).unwrap(), sound.len() as u64);
        let found = analyse(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert_eq!(found.loudness.duration_ms, 4000);
    }

    #[test]
    fn silence_and_rubbish_are_not_fatal() {
        let file = tone("silence", 0.);
        assert_eq!(analyse(&file).unwrap().loudness.gain(-16.), 0.);
        std::fs::write(&file, "this is not music").unwrap();
        assert!(analyse(&file).is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_correction_never_saturates() {
        let loudness = Loudness { integrated: Some(-30.), peak: -3., duration_ms: 0 };
        assert_eq!(loudness.gain(-16.), 2.);
    }
}

// SPDX-License-Identifier: AGPL-3.0-only
use ebur128::{EbuR128, Mode};
use fadrcast_core::{Error, Result};
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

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

/// Decode the whole file and measure it. Takes about a second for a song.
pub fn measure(file: &Path) -> Result<Loudness> {
    let failed = |e: &dyn std::fmt::Display| Error::Storage(format!("cannot decode: {e}"));
    let source = std::fs::File::open(file).map_err(|e| failed(&e))?;
    let mut hint = Hint::new();
    if let Some(extension) = file.extension().and_then(|extension| extension.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            MediaSourceStream::new(Box::new(source), Default::default()),
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| failed(&e))?;
    let track = format.default_track(TrackType::Audio).ok_or_else(|| failed(&"no audio track"))?;
    let track_id = track.id;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|parameters| parameters.audio())
        .ok_or_else(|| failed(&"unknown codec"))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(|e| failed(&e))?;

    let mut meter: Option<(EbuR128, u32, u32)> = None;
    let mut samples: Vec<f32> = Vec::new();
    let mut frames = 0u64;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A file cut short is still worth what could be read.
            Err(_) if frames > 0 => break,
            Err(e) => return Err(failed(&e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(DecodeError::DecodeError(_) | DecodeError::IoError(_)) => continue,
            Err(e) => return Err(failed(&e)),
        };
        let (rate, channels) = (audio.spec().rate(), audio.spec().channels().count() as u32);
        audio.copy_to_vec_interleaved(&mut samples);
        let (meter, ..) = match &mut meter {
            Some(meter) if (meter.1, meter.2) == (rate, channels) => meter,
            Some(_) => return Err(failed(&"the format changes in the middle of the file")),
            none => {
                let new = EbuR128::new(channels, rate, Mode::I | Mode::TRUE_PEAK).map_err(|e| failed(&e))?;
                none.insert((new, rate, channels))
            }
        };
        meter.add_frames_f32(&samples).map_err(|e| failed(&e))?;
        frames += samples.len() as u64 / u64::from(channels.max(1));
    }
    let (meter, rate, channels) = meter.ok_or_else(|| failed(&"no sound in the file"))?;
    let peak = (0..channels).filter_map(|channel| meter.true_peak(channel).ok()).fold(0f64, f64::max);
    Ok(Loudness {
        integrated: meter.loudness_global().ok().filter(|loudness| loudness.is_finite()),
        peak: 20. * peak.max(1e-6).log10(),
        duration_ms: i64::try_from(frames * 1000 / u64::from(rate.max(1))).unwrap_or_default(),
    })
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
        let loudness = measure(&file).unwrap();
        std::fs::remove_file(file).unwrap();
        assert!((loudness.integrated.unwrap() + 20.).abs() < 0.2, "{loudness:?}");
        assert!((loudness.peak + 20.).abs() < 0.2, "{loudness:?}");
        assert_eq!(loudness.duration_ms, 4000);
        assert!((loudness.gain(-16.) - 4.).abs() < 0.2);
    }

    #[test]
    fn silence_and_rubbish_are_not_fatal() {
        let file = tone("silence", 0.);
        assert_eq!(measure(&file).unwrap().gain(-16.), 0.);
        std::fs::write(&file, "this is not music").unwrap();
        assert!(measure(&file).is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn the_correction_never_saturates() {
        let loudness = Loudness { integrated: Some(-30.), peak: -3., duration_ms: 0 };
        assert_eq!(loudness.gain(-16.), 2.);
    }
}

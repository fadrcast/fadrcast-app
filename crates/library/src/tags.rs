// SPDX-License-Identifier: AGPL-3.0-only
use fadrcast_core::{Error, Result};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub duration_ms: i64,
}

pub fn read_tags(file: &Path) -> Result<Tags> {
    let tagged = lofty::probe::Probe::open(file)
        // The content decides, not the extension.
        .and_then(|probe| Ok(probe.guess_file_type()?))
        .and_then(|probe| probe.read())
        .map_err(|e| Error::Storage(format!("not a readable audio file: {e}")))?;
    let duration_ms = i64::try_from(tagged.properties().duration().as_millis()).unwrap_or_default();
    let mut tags = Tags { duration_ms, ..Tags::default() };
    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        let clean = |value: Option<&str>| {
            // Tags come from anywhere: no control characters, no endless texts.
            let value: String = value?.chars().map(|c| if c.is_control() { ' ' } else { c }).take(255).collect();
            Some(value.trim().to_owned()).filter(|value| !value.is_empty())
        };
        tags.title = clean(tag.title().as_deref());
        tags.artist = clean(tag.artist().as_deref());
        tags.album = clean(tag.album().as_deref());
        tags.genre = clean(tag.genre().as_deref().or_else(|| tag.get_string(ItemKey::Genre)));
    }
    Ok(tags)
}

/// Whether this is MP3 audio, whatever the file is called.
pub fn is_mp3(file: &Path) -> bool {
    lofty::probe::Probe::open(file).and_then(|probe| Ok(probe.guess_file_type()?)).is_ok_and(|probe| {
        probe.file_type() == Some(lofty::file::FileType::Mpeg)
            && probe.read().is_ok_and(|tagged| !tagged.properties().duration().is_zero())
    })
}

/// A presentable title for a file without tags: `sunset_off-beat.mp3` gives `Sunset off beat`.
pub fn title_from_path(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let title = name.split(|c: char| c == '-' || c == '_' || c.is_whitespace()).filter(|word| !word.is_empty());
    let title = title.collect::<Vec<_>>().join(" ");
    let mut letters = title.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).take(255).collect(),
        None => name.into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_makes_a_title() {
        assert_eq!(title_from_path(Path::new("a/2-am-debug-loop.mp3")), "2 am debug loop");
        assert_eq!(title_from_path(Path::new("été__d'hiver.flac")), "Été d'hiver");
        assert_eq!(title_from_path(Path::new("---.mp3")), "---");
    }
}

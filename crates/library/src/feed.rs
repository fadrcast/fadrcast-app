// SPDX-License-Identifier: AGPL-3.0-only
//! Reads the RSS feed of a podcast.

use encoding_rs::{Encoding, UTF_8};
use fadrcast_core::{Error, Result};
use jiff::Timestamp;
use jiff::fmt::rfc2822;
use quick_xml::Reader;
use quick_xml::escape::{resolve_predefined_entity, unescape};
use quick_xml::events::{BytesStart, Event};
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Feed {
    pub title: String,
    /// Address of its image.
    pub image: Option<String>,
    /// In the order of the feed: usually the last one first. Those without sound are left out.
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Episode {
    /// What tells it from the others for ever.
    pub guid: String,
    pub title: String,
    /// Address of its audio file.
    pub url: String,
    /// Unix time.
    pub published_at: Option<i64>,
}

/// Type of the file and address, as the feed says them.
#[derive(Default)]
struct Item {
    episode: Episode,
    media: String,
}

pub fn read_feed(content: &[u8]) -> Result<Feed> {
    let refused = || Error::Config("This address does not give the feed of a podcast.".into());
    // A few wrong letters are better than no podcast.
    let (text, ..) = encoding(content).decode(content);
    let mut reader = Reader::from_str(&text);
    reader.config_mut().check_end_names = false;
    let mut feed = Feed::default();
    let mut is_feed = false;
    let mut path: Vec<String> = Vec::new();
    let mut item: Option<Item> = None;
    let mut known = HashSet::new();
    let mut said = String::new();
    loop {
        match reader.read_event().map_err(|_| refused())? {
            Event::Start(tag) => {
                let name = name(&tag);
                is_feed |= path.is_empty() && name == "rss";
                note(&name, &tag, &path, &mut feed, &mut item);
                if name == "item" {
                    item = Some(Item::default());
                }
                path.push(name);
                said.clear();
            }
            Event::Empty(tag) => note(&name(&tag), &tag, &path, &mut feed, &mut item),
            Event::Text(text) => said.push_str(&text),
            Event::CData(text) => said.push_str(&text),
            Event::GeneralRef(entity) => match (entity.resolve_char_ref(), resolve_predefined_entity(&entity)) {
                (Ok(Some(letter)), _) => said.push(letter),
                (_, Some(letters)) => said.push_str(letters),
                _ => said.push(' '),
            },
            Event::End(_) => {
                let Some(name) = path.pop() else { continue };
                let parent = path.last().map(String::as_str);
                let value = said.trim();
                match (&mut item, name.as_str()) {
                    (Some(_), "item") => {
                        let Item { mut episode, media } = item.take().unwrap_or_default();
                        if episode.guid.is_empty() {
                            episode.guid = episode.url.clone();
                        }
                        let is_video = media.starts_with("video/");
                        if !episode.url.is_empty() && !is_video && known.insert(episode.guid.clone()) {
                            feed.episodes.push(episode);
                        }
                    }
                    (Some(item), name) if parent == Some("item") => match name {
                        "title" => item.episode.title = clean(value),
                        "guid" => item.episode.guid = value.into(),
                        "pubDate" => item.episode.published_at = date(value),
                        _ => {}
                    },
                    (None, "title") if parent == Some("channel") => feed.title = clean(value),
                    (None, "url") if parent == Some("image") && feed.image.is_none() && !value.is_empty() => {
                        feed.image = Some(value.into());
                    }
                    _ => {}
                }
                said.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if is_feed { Ok(feed) } else { Err(refused()) }
}

/// The one its first line says.
fn encoding(content: &[u8]) -> &'static Encoding {
    let start = String::from_utf8_lossy(&content[..content.len().min(200)]).into_owned();
    let declared = start.split_once("?>").and_then(|(line, _)| line.split_once("encoding="));
    let label = declared.and_then(|(_, value)| value.split(['"', '\'']).nth(1));
    label.and_then(|label| Encoding::for_label(label.as_bytes())).unwrap_or(UTF_8)
}

fn name(tag: &BytesStart) -> String {
    tag.name().as_ref().to_owned()
}

/// What a tag says in its attributes.
fn note(name: &str, tag: &BytesStart, path: &[String], feed: &mut Feed, item: &mut Option<Item>) {
    let attribute = |name: &str| {
        let value = tag.try_get_attribute(name).ok().flatten()?;
        let value = unescape(&value.value).map_or_else(|_| value.value.to_string(), |value| value.into_owned());
        Some(value.trim().to_owned()).filter(|value| !value.is_empty())
    };
    match (item, name) {
        // Some have two of them: the first one is that of the episode.
        (Some(item), "enclosure") if item.episode.url.is_empty() => {
            item.episode.url = attribute("url").unwrap_or_default();
            item.media = attribute("type").unwrap_or_default();
        }
        // Larger than the other one.
        (None, "itunes:image") if path.last().is_some_and(|parent| parent == "channel") => {
            feed.image = attribute("href").or(feed.image.take());
        }
        _ => {}
    }
}

/// On one line. Many feeds escape their titles twice.
fn clean(text: &str) -> String {
    let text = unescape(text).unwrap_or(text.into());
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn date(text: &str) -> Option<i64> {
    let parser = rfc2822::DateTimeParser::new().relaxed_weekday(true);
    let date = parser.parse_timestamp(text).ok().or_else(|| text.parse::<Timestamp>().ok());
    date.map(|date| date.as_second())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_gives_its_episodes() {
        let feed = read_feed(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"><channel>
  <title>Une curiosité &amp; demie</title>
  <image><url>https://example.com/small.png</url><title>Not this one</title></image>
  <itunes:image href="https://example.com/large.png?a=1&amp;b=2"/>
  <item><title><![CDATA[Quarantaine : l&#039;origine]]></title><guid isPermaLink="false">b</guid>
    <pubDate>Tue, 29 Dec 2026 08:00:00 +0100</pubDate>
    <itunes:image href="https://example.com/episode.png"/>
    <enclosure url="https://example.com/b.mp3?x=1&amp;y=2" length="12" type="audio/mpeg"/></item>
  <item><title>Article</title><guid>text</guid></item>
  <item><title>Film</title><guid>film</guid><enclosure url="https://example.com/f.mp4" type="video/mp4"/></item>
  <item><title>Same</title><guid>b</guid><enclosure url="https://example.com/c.mp3" type="audio/mpeg"/></item>
  <item><title>  Le
    premier </title><pubDate>Mon, 27 Dec 2026 07:00:00 GMT</pubDate>
    <enclosure url="https://example.com/a.mp3" type="audio/mpeg"></enclosure></item>
</channel></rss>"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(feed.title, "Une curiosité & demie");
        assert_eq!(feed.image.as_deref(), Some("https://example.com/large.png?a=1&b=2"));
        let episode = |guid: &str, title: &str, url: &str, published_at| Episode {
            guid: guid.into(),
            title: title.into(),
            url: url.into(),
            published_at: Some(published_at),
        };
        assert_eq!(
            feed.episodes,
            [
                episode("b", "Quarantaine : l'origine", "https://example.com/b.mp3?x=1&y=2", 1_798_527_600),
                // The day of the week is wrong, as it happens. Without a guid, its address stands for it.
                episode("https://example.com/a.mp3", "Le premier", "https://example.com/a.mp3", 1_798_354_800),
            ]
        );
    }

    #[test]
    fn other_encodings_are_read_and_other_documents_refused() {
        let latin =
            b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><rss><channel><title>\xc9t\xe9</title></channel></rss>";
        assert_eq!(read_feed(latin).unwrap().title, "Été");
        for wrong in ["", "hello", "<html><title>Radio</title></html>", "<rss><channel", "{}"] {
            assert!(read_feed(wrong.as_bytes()).is_err(), "{wrong}");
        }
    }
}

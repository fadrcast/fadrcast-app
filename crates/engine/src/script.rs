// SPDX-License-Identifier: AGPL-3.0-only
//! Liquidsoap script generation.

use crate::{LiquidsoapConfig, Stream};
use std::path::Path;

/// Prefix of the lines the script prints for [`crate::LiquidsoapEngine`].
pub(crate) const EVENT_PREFIX: &str = "FADRCAST ";
/// The script reads its secrets here, so that they are never written to disk.
pub(crate) const PASSWORD_VARIABLE: &str = "FADRCAST_SOURCE_PASSWORD";
pub(crate) const CONTROL_VARIABLE: &str = "FADRCAST_CONTROL_URL";
/// Another port each time: the door of [`crate::live`] is the only one people know.
pub(crate) const LIVE_PORT_VARIABLE: &str = "FADRCAST_LIVE_PORT";

/// A Liquidsoap string literal.
pub(crate) fn quoted(value: &str) -> String {
    let mut literal = String::with_capacity(value.len() + 2);
    literal.push('"');
    for c in value.chars() {
        match c {
            '"' => literal.push_str("\\\""),
            '\\' => literal.push_str("\\\\"),
            // `#{...}` is an interpolation.
            '#' => literal.push_str("\\u0023"),
            c if c.is_control() => literal.push_str(&format!("\\u{:04x}", c as u32)),
            c => literal.push(c),
        }
    }
    literal.push('"');
    literal
}

/// Ask Fadrcast for each track, mix them, and send the result to Icecast in MP3 128 kb/s.
///
/// `backup` is a playlist used while Fadrcast has nothing to play or does not answer.
pub fn liquidsoap_script(backup: &Path, stream: &Stream, config: &LiquidsoapConfig) -> String {
    let icecast = &config.icecast;
    let live = match &stream.live_mount {
        Some(mount) => LIVE
            .replace("{port_variable}", &quoted(LIVE_PORT_VARIABLE))
            .replace("{mount}", &quoted(mount.trim_start_matches('/'))),
        None => String::new(),
    };
    let silence = match config.max_silence {
        // The language wants a decimal point.
        Some(limit) => SILENCE.replace("{seconds}", &format!("{:?}", limit.as_secs_f64())),
        None => String::new(),
    };
    SCRIPT
        .replace("{live}", &live)
        .replace("{silence}", &silence)
        .replace("{control_variable}", &quoted(CONTROL_VARIABLE))
        .replace("{prefix}", &quoted(EVENT_PREFIX))
        .replace("{password_variable}", &quoted(PASSWORD_VARIABLE))
        .replace("{icecast_port}", &icecast.port.to_string())
        // Free text comes last: nothing replaces what it contains.
        .replace("{host}", &quoted(&icecast.host))
        .replace("{icecast_mount}", &quoted(&stream.mount))
        .replace("{backup}", &quoted(&backup.to_string_lossy()))
        .replace("{about}", &about(stream))
}

/// The arguments of the output that say what the station is: free text, so written in one go.
fn about(stream: &Stream) -> String {
    let mut arguments = format!("name={}", quoted(&stream.name));
    for (argument, value) in [("genre", &stream.genre), ("url", &stream.website)] {
        if !value.is_empty() {
            arguments.push_str(&format!(",\n  {argument}={}", quoted(value)));
        }
    }
    if !stream.headers.is_empty() {
        let headers: Vec<String> =
            stream.headers.iter().map(|(name, value)| format!("({}, {})", quoted(name), quoted(value))).collect();
        arguments.push_str(&format!(",\n  headers=[{}]", headers.join(", ")));
    }
    arguments
}

const SCRIPT: &str = include_str!("radio.liq");
const LIVE: &str = include_str!("live.liq");
const SILENCE: &str = include_str!("silence.liq");

#[cfg(test)]
mod tests {
    use super::*;

    fn stream() -> Stream {
        Stream { mount: "/live".into(), name: "Radio".into(), ..Stream::default() }
    }

    #[test]
    fn script_contains_mount_and_playlist_but_no_password() {
        let script = liquidsoap_script(Path::new("/music/list.m3u"), &stream(), &LiquidsoapConfig::for_tests());
        assert!(script.contains("mount=\"/live\""));
        assert!(script.contains("\"/music/list.m3u\""));
        assert!(!script.contains("source-secret"));
        assert!(!script.contains("harbor"), "no port is opened for a live nobody asked for");
    }

    #[test]
    fn nothing_is_left_to_replace() {
        let stream = Stream { name: "{backup} radio".into(), live_mount: Some("/dj".into()), ..stream() };
        let script = liquidsoap_script(Path::new("/music/list.m3u"), &stream, &LiquidsoapConfig::for_tests());
        assert!(script.contains("name=\"{backup} radio\""));
        for name in ["{live}", "{silence}", "{seconds}", "_variable}", "{prefix}", "{mount}", "{host}", "{about}"] {
            assert!(!script.contains(name), "{name}");
        }
    }

    #[test]
    fn the_station_says_who_it_is_only_when_it_has_something_to_say() {
        let script =
            |stream: &Stream| liquidsoap_script(Path::new("/music/list.m3u"), stream, &LiquidsoapConfig::for_tests());
        let silent = script(&stream());
        assert!(!silent.contains("genre=") && !silent.contains("url=") && !silent.contains("headers="));

        let told = Stream {
            genre: "{about} \"rock\"".into(),
            website: "https://radio.test".into(),
            headers: vec![("icy-index-metadata".into(), "1".into()), ("icy-logo".into(), "{name}".into())],
            ..stream()
        };
        let told = script(&told);
        assert!(told.contains(r#"genre="{about} \"rock\"""#), "{told}");
        assert!(told.contains(r#"url="https://radio.test""#));
        assert!(told.contains(r#"headers=[("icy-index-metadata", "1"), ("icy-logo", "{name}")]"#));
    }

    #[test]
    fn values_cannot_leave_their_string() {
        assert_eq!(quoted(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(quoted("a#{x}\n"), "\"a\\u0023{x}\\u000a\"");
    }
}

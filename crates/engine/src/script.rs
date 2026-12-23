// SPDX-License-Identifier: AGPL-3.0-only
//! Liquidsoap script generation.

use crate::LiquidsoapConfig;
use std::path::Path;

/// Prefix of the lines the script prints for [`crate::LiquidsoapEngine`].
pub(crate) const EVENT_PREFIX: &str = "FADRCAST ";
/// The script reads its secrets here, so that they are never written to disk.
pub(crate) const PASSWORD_VARIABLE: &str = "FADRCAST_SOURCE_PASSWORD";
pub(crate) const CONTROL_VARIABLE: &str = "FADRCAST_CONTROL_URL";

/// A Liquidsoap string literal.
fn quoted(value: &str) -> String {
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
pub fn liquidsoap_script(backup: &Path, config: &LiquidsoapConfig) -> String {
    let icecast = &config.icecast;
    let live = match &config.live {
        Some(live) => LIVE
            .replace("{bind}", &quoted(&live.bind))
            .replace("{port}", &live.port.to_string())
            .replace("{mount}", &quoted(live.mount.trim_start_matches('/'))),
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
        .replace("{icecast_mount}", &quoted(&icecast.mount))
        .replace("{backup}", &quoted(&backup.to_string_lossy()))
        .replace("{name}", &quoted(&icecast.station_name))
}

const SCRIPT: &str = include_str!("radio.liq");
const LIVE: &str = include_str!("live.liq");
const SILENCE: &str = include_str!("silence.liq");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LiveConfig;

    #[test]
    fn script_contains_mount_and_playlist_but_no_password() {
        let script = liquidsoap_script(Path::new("/music/list.m3u"), &LiquidsoapConfig::for_tests());
        assert!(script.contains("mount=\"/live\""));
        assert!(script.contains("\"/music/list.m3u\""));
        assert!(!script.contains("source-secret"));
        assert!(!script.contains("harbor"), "no port is opened for a live nobody asked for");
    }

    #[test]
    fn nothing_is_left_to_replace() {
        let mut config = LiquidsoapConfig::for_tests();
        config.live = Some(LiveConfig { bind: "127.0.0.1".into(), port: 8005, mount: "/dj".into() });
        config.icecast.station_name = "{backup} radio".into();
        let script = liquidsoap_script(Path::new("/music/list.m3u"), &config);
        assert!(script.contains("name=\"{backup} radio\""));
        for name in [
            "{live}",
            "{silence}",
            "{seconds}",
            "_variable}",
            "{prefix}",
            "{port}",
            "{mount}",
            "{bind}",
            "{host}",
            "{name}",
        ] {
            assert!(!script.contains(name), "{name}");
        }
    }

    #[test]
    fn values_cannot_leave_their_string() {
        assert_eq!(quoted(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(quoted("a#{x}\n"), "\"a\\u0023{x}\\u000a\"");
    }
}

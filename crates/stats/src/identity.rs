// SPDX-License-Identifier: AGPL-3.0-only
//! Who is listening, without ever keeping an address.

use fadrcast_core::{Error, Result};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::io::{ErrorKind, Read, Write};
use std::net::IpAddr;
use std::path::Path;

const SALT_LENGTH: usize = 32;

/// Turns an address into a stable pseudonym (HMAC-SHA-256 with a secret of this installation).
///
/// The secret stays the same: replacing it makes every listener look new.
pub struct IpHasher {
    salt: [u8; SALT_LENGTH],
}

impl IpHasher {
    pub fn new(salt: [u8; SALT_LENGTH]) -> Self {
        Self { salt }
    }

    /// Read the secret, or create it the first time, readable by its owner only.
    pub fn from_file(file: &Path) -> Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;

        let failed = |action: &str, e: std::io::Error| {
            Error::Storage(format!("cannot {action} the statistics secret {}: {e}", file.display()))
        };
        match std::fs::read(file) {
            // A new secret would silently break the count of unique listeners: never replace it.
            Ok(bytes) => bytes.try_into().map(Self::new).map_err(|_| {
                Error::Storage(format!("the statistics secret {} is damaged: restore it from a backup", file.display()))
            }),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let mut salt = [0; SALT_LENGTH];
                std::fs::File::open("/dev/urandom")
                    .and_then(|mut random| random.read_exact(&mut salt))
                    .map_err(|e| failed("generate", e))?;
                if let Some(folder) = file.parent() {
                    std::fs::create_dir_all(folder).map_err(|e| failed("create", e))?;
                }
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(file)
                    .and_then(|mut output| output.write_all(&salt).and_then(|()| output.sync_all()))
                    .map_err(|e| failed("create", e))?;
                Ok(Self::new(salt))
            }
            Err(e) => Err(failed("read", e)),
        }
    }

    pub fn hash(&self, ip: IpAddr) -> String {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.salt).expect("HMAC takes keys of any length");
        mac.update(ip.to_canonical().to_string().as_bytes());
        // 128 bits are plenty to tell listeners apart.
        mac.finalize().into_bytes().iter().take(16).map(|byte| format!("{byte:02x}")).collect()
    }
}

/// What someone listens with, for people to read: `VLC`, `Chrome · Android`. Nothing when it is unknown.
pub fn player(user_agent: &str) -> Option<String> {
    // The first that matches wins: browsers pretend to be each other.
    const APPS: [(&str, &str); 30] = [
        ("vlc", "VLC"),
        ("winamp", "Winamp"),
        ("foobar2000", "foobar2000"),
        ("audacious", "Audacious"),
        ("rhythmbox", "Rhythmbox"),
        ("clementine", "Clementine"),
        ("strawberry", "Strawberry"),
        ("aimp", "AIMP"),
        ("mpv", "mpv"),
        ("mplayer", "MPlayer"),
        ("music player daemon", "MPD"),
        ("itunes", "iTunes"),
        ("sonos", "Sonos"),
        ("alexamediaplayer", "Alexa"),
        ("tunein", "TuneIn"),
        ("radiodroid", "RadioDroid"),
        ("transistor", "Transistor"),
        ("kodi", "Kodi"),
        ("squeeze", "Squeezebox"),
        ("applecoremedia", "Apple"),
        ("exoplayer", "ExoPlayer"),
        ("lavf", "FFmpeg"),
        ("nsplayer", "Windows Media Player"),
        ("edg", "Edge"),
        ("opr/", "Opera"),
        ("samsungbrowser", "Samsung Internet"),
        ("firefox", "Firefox"),
        ("fxios", "Firefox"),
        ("chrome", "Chrome"),
        ("crios", "Chrome"),
    ];
    const SYSTEMS: [(&str, &str); 8] = [
        ("iphone", "iPhone"),
        ("ipad", "iPad"),
        ("android", "Android"),
        ("windows", "Windows"),
        ("mac os x", "Mac"),
        ("macintosh", "Mac"),
        ("cros ", "ChromeOS"),
        ("linux", "Linux"),
    ];
    let agent = user_agent.to_lowercase();
    let find =
        |names: &[(&str, &'static str)]| names.iter().find(|(mark, _)| agent.contains(mark)).map(|(_, name)| *name);
    let app = find(&APPS).or_else(|| agent.contains("safari").then_some("Safari"));
    match (app, find(&SYSTEMS)) {
        (Some(app), Some(system)) => Some(format!("{app} · {system}")),
        (one, other) => one.or(other).map(str::to_owned),
    }
}

/// Crawlers and monitoring tools: kept, but left out of the figures.
pub fn is_bot(user_agent: Option<&str>) -> bool {
    const MARKS: [&str; 15] = [
        "bot",
        "crawl",
        "spider",
        "slurp",
        "monitor",
        "uptime",
        "pingdom",
        "curl/",
        "wget/",
        "python-",
        "go-http-client",
        "headless",
        "scan",
        "icecast",
        // radio-browser.info, which checks that the stations it lists still play.
        "stream-check",
    ];
    user_agent.is_none_or(|agent| {
        let agent = agent.to_lowercase();
        agent.trim().is_empty() || MARKS.iter().any(|mark| agent.contains(mark))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(ip: &str) -> IpAddr {
        ip.parse().unwrap()
    }

    #[test]
    fn same_address_same_hash_and_the_address_is_not_in_it() {
        let hasher = IpHasher::new([7; 32]);
        let hash = hasher.hash(ip("203.0.113.9"));
        assert_eq!(hash, hasher.hash(ip("::ffff:203.0.113.9")));
        assert_ne!(hash, hasher.hash(ip("203.0.113.10")));
        assert_ne!(hash, IpHasher::new([8; 32]).hash(ip("203.0.113.9")));
        assert_eq!(hash.len(), 32);
        assert!(!hash.contains("203.0"));
    }

    #[test]
    fn the_secret_is_created_once_and_private() {
        use std::os::unix::fs::PermissionsExt;

        let file = std::env::temp_dir().join(format!("fadrcast-salt-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let hash = IpHasher::from_file(&file).unwrap().hash(ip("192.0.2.1"));
        assert_eq!(hash, IpHasher::from_file(&file).unwrap().hash(ip("192.0.2.1")));
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);

        std::fs::write(&file, "short").unwrap();
        assert!(IpHasher::from_file(&file).is_err(), "a damaged secret is never replaced");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn players_have_a_name() {
        for (agent, name) in [
            ("VLC/3.0.20 LibVLC/3.0.20", "VLC"),
            ("Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0", "Firefox · Linux"),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0",
                "Edge · Windows",
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Version/18.0 Mobile Safari/604.1",
                "Safari · iPhone",
            ),
            ("AppleCoreMedia/1.0.0.22A3354 (iPhone; U; CPU OS 18_0 like Mac OS X; fr_fr)", "Apple · iPhone"),
            ("Lavf/60.16.100", "FFmpeg"),
        ] {
            assert_eq!(player(agent).as_deref(), Some(name));
        }
        assert_eq!(player("my-player/1.0"), None);
    }

    #[test]
    fn players_are_not_bots() {
        assert!(!is_bot(Some("VLC/3.0.20 LibVLC/3.0.20")));
        assert!(!is_bot(Some("Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0")));
        assert!(is_bot(Some("UptimeRobot/2.0")));
        assert!(is_bot(None));
    }
}

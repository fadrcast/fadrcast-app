//! Audio engine abstraction. Liquidsoap + Icecast first; replaceable later by a pure Rust engine.

use fadrcast_core::Result;
use std::path::Path;

/// Anything able to play a playlist continuously to a stream.
pub trait Engine {
    /// Start streaming. Returns once the engine process is launched.
    fn start(&mut self) -> impl std::future::Future<Output = Result<()>> + Send;
    fn stop(&mut self) -> impl std::future::Future<Output = Result<()>> + Send;
}

/// Icecast target of the Liquidsoap output.
#[derive(Debug, Clone)]
pub struct IcecastConfig {
    pub host: String,
    pub port: u16,
    pub mount: String,
    pub source_password: String,
}

/// Generate a minimal Liquidsoap script: loop a playlist file to Icecast (MP3).
pub fn liquidsoap_script(playlist: &Path, icecast: &IcecastConfig) -> String {
    format!(
        r#"radio = playlist(mode="randomize", reload_mode="watch", "{playlist}")
radio = mksafe(radio)
output.icecast(%mp3(bitrate=128), host="{host}", port={port}, password="{password}", mount="{mount}", radio)
"#,
        playlist = playlist.display(),
        host = icecast.host,
        port = icecast.port,
        password = icecast.source_password,
        mount = icecast.mount,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_contains_mount_and_playlist() {
        let cfg = IcecastConfig {
            host: "icecast".into(),
            port: 8000,
            mount: "/live".into(),
            source_password: "pw".into(),
        };
        let s = liquidsoap_script(Path::new("/music/list.m3u"), &cfg);
        assert!(s.contains("mount=\"/live\""));
        assert!(s.contains("/music/list.m3u"));
    }
}

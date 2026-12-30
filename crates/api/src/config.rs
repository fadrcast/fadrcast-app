// SPDX-License-Identifier: AGPL-3.0-only
//! Settings of the radio, read from the environment.

use fadrcast_core::Error;
use fadrcast_engine::standby::station_mount;
use fadrcast_engine::{IcecastConfig, LiquidsoapConfig, ListenerCheck, LiveDoor, Shelter};
use laravel::config::Section;
use laravel::config::app::App;
use laravel::time::ExactDuration;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Section)]
pub struct Radio {
    /// Name of the station created with the first account.
    #[env("STATION_NAME", default = "Fadrcast")]
    pub station_name: String,
    /// Its time zone. Both can be changed later in the settings of the station.
    #[env("STATION_TIMEZONE", default = "UTC")]
    pub station_timezone: String,
    /// Folder of the files generated for Liquidsoap and Icecast.
    #[env("DATA_PATH", default = "data")]
    pub data: PathBuf,
    /// Folder of the music. Each station has a folder of its own inside.
    #[env("MEDIA_PATH", default = "media")]
    pub media: PathBuf,
    /// Command that runs a Liquidsoap script.
    #[env("LIQUIDSOAP_COMMAND", default = "liquidsoap")]
    pub liquidsoap_command: String,
    /// Stations on air at the same time: each one takes memory and a part of the processor.
    #[env("STATIONS_ON_AIR", default = 5)]
    pub stations_on_air: usize,
    /// Seconds of silence before going to the next track. 0 to let silence last.
    #[env("SILENCE_SECONDS", default = 15)]
    pub silence_seconds: u64,
    /// Told when the stream stays down or silent, and when it is back: Slack, Discord, Mattermost or a script.
    #[env("ALERT_WEBHOOK_URL")]
    pub alert_webhook_url: Option<String>,
    /// Daily copies of the database to keep. 0 to make none.
    #[env("BACKUP_KEEP", default = 7)]
    pub backup_keep: usize,
    /// How long the stream may take to be reachable.
    #[env("ENGINE_START_TIMEOUT", seconds, default = 20)]
    pub start_timeout: ExactDuration,
    #[env("ICECAST_HOST", default = "127.0.0.1")]
    pub icecast_host: String,
    #[env("ICECAST_PORT", default = 8000)]
    pub icecast_port: u16,
    /// Address Icecast listens on.
    #[env("ICECAST_BIND", default = "127.0.0.1")]
    pub icecast_bind: String,
    /// Address of Icecast for listeners, when it is not the one above: behind a reverse proxy, for instance. The mount
    /// point of each station comes after it.
    #[env("STREAM_URL")]
    pub stream_url: Option<String>,
    #[env("ICECAST_SOURCE_PASSWORD", required)]
    pub icecast_source_password: String,
    #[env("ICECAST_ADMIN_PASSWORD", required)]
    pub icecast_admin_password: String,
    /// Reverse proxies in front of the server and of Icecast: they alone may give the address of someone else.
    #[env("TRUSTED_PROXIES", separator = ",", default = vec!["127.0.0.1".into()])]
    pub trusted_proxies: Vec<String>,
    #[env("ICECAST_MAX_LISTENERS", default = 100)]
    pub icecast_max_listeners: u32,
    /// Port where the DJs of every station connect to take the air live. Without it, there is no live.
    #[env("LIVE_PORT")]
    pub live_port: Option<u16>,
    /// Address the live port listens on.
    #[env("LIVE_BIND", default = "127.0.0.1")]
    pub live_bind: String,
    /// Country database in the MMDB format.
    #[env("GEOIP_DATABASE")]
    pub geoip_database: Option<PathBuf>,
    /// Where Fadrcast answers Icecast about each listener, when there is a country database.
    #[env("LISTENER_CHECK_PORT", default = 8001)]
    pub listener_check_port: u16,
    #[env("LISTENER_CHECK_BIND", default = "127.0.0.1")]
    pub listener_check_bind: String,
    /// Address Icecast reaches it at.
    #[env("LISTENER_CHECK_HOST", default = "127.0.0.1")]
    pub listener_check_host: String,
    /// Folder of the files Icecast serves itself, as Icecast sees it, when it is not the one Fadrcast writes.
    #[env("ICECAST_WEBROOT")]
    pub icecast_webroot: Option<PathBuf>,
    /// Whether podcasts and files may come from addresses inside the network of the server. Anyone with an account could
    /// then reach what only this network sees.
    #[env("FETCH_INSIDE", default = false)]
    pub fetch_inside: bool,
    /// Days listenings are kept, each with the hash of an address. Figures about nobody in particular outlive them.
    #[env("AUDIENCE_RETENTION_DAYS", default = 90)]
    pub audience_retention_days: i64,
}

impl Radio {
    pub fn icecast(&self) -> fadrcast_core::Result<IcecastConfig> {
        if self.icecast_source_password == self.icecast_admin_password {
            return Err(Error::Config("ICECAST_SOURCE_PASSWORD and ICECAST_ADMIN_PASSWORD must be different".into()));
        }
        for (name, password) in [
            ("ICECAST_SOURCE_PASSWORD", &self.icecast_source_password),
            ("ICECAST_ADMIN_PASSWORD", &self.icecast_admin_password),
        ] {
            // The first ones anybody tries.
            if ["", "changeme", "hackme", "password"].contains(&password.trim().to_lowercase().as_str()) {
                return Err(Error::Config(format!("{name} is known to everyone: choose another one")));
            }
        }
        let trusted_proxies = self
            .trusted_proxies
            .iter()
            .map(|proxy| {
                proxy.trim().parse().map_err(|_| {
                    Error::Config(format!("TRUSTED_PROXIES contains `{proxy}`, which is not an IP address"))
                })
            })
            .collect::<fadrcast_core::Result<_>>()?;
        Ok(IcecastConfig {
            host: self.icecast_host.clone(),
            port: self.icecast_port,
            bind: self.icecast_bind.clone(),
            source_password: self.icecast_source_password.clone(),
            admin_password: self.icecast_admin_password.clone(),
            trusted_proxies,
            max_listeners: self.icecast_max_listeners,
            // Room for a station that comes back before Icecast noticed that it left.
            // Each one also has a stream for listeners who wait.
            max_sources: u32::try_from(self.stations_on_air).unwrap_or(u32::MAX).saturating_mul(2).saturating_add(5),
            listener_check: None,
            sheltered: Vec::new(),
        })
    }

    /// What Icecast is configured with: with a country database, it asks about each listener.
    pub fn icecast_server(&self, app: &App) -> fadrcast_core::Result<IcecastConfig> {
        let mut icecast = self.icecast()?;
        if self.geoip_database.is_some() {
            icecast.listener_check = Some(ListenerCheck {
                host: self.listener_check_host.clone(),
                port: self.listener_check_port,
                files: self.icecast_webroot.clone().unwrap_or_else(|| self.icecast_files(app)),
            });
        }
        Ok(icecast)
    }

    /// What the program that keeps listeners connected needs to know: see [`fadrcast_engine::standby`].
    pub fn shelter(&self, app: &App) -> Shelter {
        Shelter { folder: self.data(app).join("standby") }
    }

    /// Folder of the files Icecast serves itself.
    pub fn icecast_files(&self, app: &App) -> PathBuf {
        absolute(app, &self.data).join("icecast/web")
    }

    pub fn audience_retention(&self) -> fadrcast_core::Result<i64> {
        // The listeners of a month are counted once it is over: all its listenings must still be there.
        match self.audience_retention_days {
            days @ 35.. => Ok(days),
            days => Err(Error::Config(format!("AUDIENCE_RETENTION_DAYS is {days}: the minimum is 35"))),
        }
    }

    pub fn liquidsoap_program(&self, app: &App) -> fadrcast_core::Result<Vec<String>> {
        let mut command: Vec<String> = self.liquidsoap_command.split_whitespace().map(str::to_owned).collect();
        let program = command.first_mut().ok_or_else(|| Error::Config("LIQUIDSOAP_COMMAND is empty".into()))?;
        // `bin/liquidsoap-docker` is relative to the application; `liquidsoap` is looked up in the PATH.
        if program.contains('/') {
            *program = absolute(app, Path::new(program)).to_string_lossy().into_owned();
        }
        Ok(command)
    }

    /// Every engine starts from this, with folders of its own.
    pub fn liquidsoap(&self, app: &App, live: Option<Arc<LiveDoor>>) -> fadrcast_core::Result<LiquidsoapConfig> {
        Ok(LiquidsoapConfig {
            command: self.liquidsoap_program(app)?,
            data: self.data(app),
            media: self.media(app),
            icecast: self.icecast()?,
            live,
            max_silence: (self.silence_seconds > 0).then(|| Duration::from_secs(self.silence_seconds)),
            start_timeout: Duration::from_secs(self.start_timeout.as_secs()),
        })
    }

    /// Where listeners find the stream of a mount point.
    /// The same, when people outside this machine can use it.
    pub fn public_stream_url(&self, mount: &str) -> Option<String> {
        self.stream_url.as_deref().is_some_and(is_public).then(|| self.stream_url(mount))
    }

    pub fn stream_url(&self, mount: &str) -> String {
        match &self.stream_url {
            Some(url) => {
                let url = url.trim_end_matches('/');
                // It used to be the address of the stream of the first station.
                format!("{}{mount}", url.strip_suffix("/live").unwrap_or(url))
            }
            None => format!("http://{}:{}{mount}", self.icecast_host, self.icecast_port),
        }
    }

    pub fn data(&self, app: &App) -> PathBuf {
        absolute(app, &self.data)
    }

    pub fn media(&self, app: &App) -> PathBuf {
        absolute(app, &self.media)
    }

    pub fn icecast_file(&self, app: &App) -> PathBuf {
        absolute(app, &self.data).join("icecast/icecast.xml")
    }
}

/// Liquidsoap may run elsewhere: it only gets absolute paths.
pub fn absolute(app: &App, path: &Path) -> PathBuf {
    let path = app.base_path.join(path);
    std::path::absolute(&path).unwrap_or(path)
}

/// Whether this address means something outside this machine: the Docker installation says `localhost` by default.
pub fn is_public(url: &str) -> bool {
    !["://localhost", "://127.", "://[::1]"].iter().any(|host| url.contains(host))
}

/// Lowercase letters, digits and simple signs: nothing that a proxy or a player could rewrite.
pub fn is_mount(mount: &str) -> bool {
    let simple = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '/' | '-' | '_' | '.');
    mount.len() > 1
        && mount.starts_with('/')
        && !mount.ends_with('/')
        && !mount.contains("//")
        && !mount.contains("..")
        // Taken: it is where the listeners of the others wait.
        && station_mount(mount) == mount
        && mount.chars().all(simple)
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::Application;

    #[laravel::test(app = crate::testing::create)]
    async fn icecast_refuses_the_passwords_everyone_tries(_app: Application) -> laravel::Result<()> {
        let mut radio = (*laravel::config().section::<Radio>()).clone();
        assert_eq!(radio.icecast()?.trusted_proxies, ["127.0.0.1".parse::<std::net::IpAddr>().unwrap()]);
        for password in ["", "changeme", "HackMe"] {
            radio.icecast_admin_password = password.into();
            assert!(radio.icecast().unwrap_err().to_string().contains("ICECAST_ADMIN_PASSWORD is known"), "{password}");
        }
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn streams_are_next_to_each_other(_app: Application) -> laravel::Result<()> {
        let mut radio = (*laravel::config().section::<Radio>()).clone();
        assert_eq!(radio.stream_url("/stream/rock"), "http://127.0.0.1:8000/stream/rock");
        for url in ["https://radio.example.com", "https://radio.example.com/", "https://radio.example.com/live"] {
            radio.stream_url = Some(url.into());
            assert_eq!(radio.stream_url("/stream/rock"), "https://radio.example.com/stream/rock", "{url}");
        }
        assert_eq!(radio.public_stream_url("/a").as_deref(), Some("https://radio.example.com/a"));
        radio.stream_url = Some("http://localhost:8000".into());
        assert_eq!(radio.public_stream_url("/a"), None);
        radio.stream_url = None;
        assert_eq!(radio.public_stream_url("/a"), None);
        assert!(is_mount("/stream/rock.mp3"));
        for wrong in ["", "/", "live", "/a b", "/a?b", "/a/", "/../a", "/É", "/standby/a"] {
            assert!(!is_mount(wrong), "{wrong}");
        }
        Ok(())
    }
}

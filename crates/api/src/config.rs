// SPDX-License-Identifier: AGPL-3.0-only
//! Settings of the radio, read from the environment.

use fadrcast_core::Error;
use fadrcast_engine::{IcecastConfig, LiquidsoapConfig, LiveConfig};
use laravel::config::Section;
use laravel::config::app::App;
use laravel::time::ExactDuration;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Section)]
pub struct Radio {
    /// Name of the station created at the first start.
    #[env("STATION_NAME", default = "Fadrcast")]
    pub station_name: String,
    /// Its time zone. Both can be changed later in the settings of the station.
    #[env("STATION_TIMEZONE", default = "UTC")]
    pub station_timezone: String,
    /// Folder of the files generated for Liquidsoap and Icecast.
    #[env("DATA_PATH", default = "data")]
    pub data: PathBuf,
    /// Folder of the music.
    #[env("MEDIA_PATH", default = "media")]
    pub media: PathBuf,
    /// Command that runs a Liquidsoap script.
    #[env("LIQUIDSOAP_COMMAND", default = "liquidsoap")]
    pub liquidsoap_command: String,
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
    #[env("ICECAST_MOUNT", default = "/live")]
    pub icecast_mount: String,
    /// Address of the stream for listeners, when it is not the one above: behind a reverse proxy, for instance.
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
    /// Port where DJs connect to take the air live. Without it, there is no live.
    #[env("LIVE_PORT")]
    pub live_port: Option<u16>,
    /// Address the live port listens on.
    #[env("LIVE_BIND", default = "127.0.0.1")]
    pub live_bind: String,
    /// Mount point DJs type in their streaming software.
    #[env("LIVE_MOUNT", default = "/dj")]
    pub live_mount: String,
    /// Country database in the MMDB format.
    #[env("GEOIP_DATABASE")]
    pub geoip_database: Option<PathBuf>,
    /// Days listenings are kept, each with the hash of an address. Figures about nobody in particular outlive them.
    #[env("AUDIENCE_RETENTION_DAYS", default = 90)]
    pub audience_retention_days: i64,
}

impl Radio {
    pub fn icecast(&self) -> fadrcast_core::Result<IcecastConfig> {
        let mount = valid_mount("ICECAST_MOUNT", &self.icecast_mount)?;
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
            mount,
            station_name: self.station_name.clone(),
            source_password: self.icecast_source_password.clone(),
            admin_password: self.icecast_admin_password.clone(),
            trusted_proxies,
            max_listeners: self.icecast_max_listeners,
        })
    }

    pub fn audience_retention(&self) -> fadrcast_core::Result<i64> {
        // The listeners of a month are counted once it is over: all its listenings must still be there.
        match self.audience_retention_days {
            days @ 35.. => Ok(days),
            days => Err(Error::Config(format!("AUDIENCE_RETENTION_DAYS is {days}: the minimum is 35"))),
        }
    }

    pub fn liquidsoap(&self, app: &App) -> fadrcast_core::Result<LiquidsoapConfig> {
        let mut command: Vec<String> = self.liquidsoap_command.split_whitespace().map(str::to_owned).collect();
        let program = command.first_mut().ok_or_else(|| Error::Config("LIQUIDSOAP_COMMAND is empty".into()))?;
        // `bin/liquidsoap-docker` is relative to the application; `liquidsoap` is looked up in the PATH.
        if program.contains('/') {
            *program = absolute(app, Path::new(program)).to_string_lossy().into_owned();
        }
        Ok(LiquidsoapConfig {
            command,
            data: absolute(app, &self.data),
            media: self.media(app),
            icecast: self.icecast()?,
            live: match self.live_port {
                Some(port) => Some(LiveConfig {
                    bind: self.live_bind.clone(),
                    port,
                    mount: valid_mount("LIVE_MOUNT", &self.live_mount)?,
                }),
                None => None,
            },
            max_silence: (self.silence_seconds > 0).then(|| Duration::from_secs(self.silence_seconds)),
            start_timeout: Duration::from_secs(self.start_timeout.as_secs()),
        })
    }

    /// Where listeners find the stream.
    pub fn stream_url(&self) -> String {
        self.stream_url
            .clone()
            .unwrap_or_else(|| format!("http://{}:{}{}", self.icecast_host, self.icecast_port, self.icecast_mount))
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

fn valid_mount(name: &str, mount: &str) -> fadrcast_core::Result<String> {
    if !mount.starts_with('/') || mount.len() < 2 || mount.contains(|c: char| c.is_whitespace() || c == '?') {
        return Err(Error::Config(format!("{name} is `{mount}`: expected something like `/live`")));
    }
    Ok(mount.to_owned())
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
}

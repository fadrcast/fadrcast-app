//! Settings of the radio, read from the environment.

use fadrcast_core::Error;
use fadrcast_engine::{IcecastConfig, LiquidsoapConfig};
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
    /// Folder of the files generated for Liquidsoap and Icecast.
    #[env("DATA_PATH", default = "data")]
    pub data: PathBuf,
    /// Folder of the music.
    #[env("MEDIA_PATH", default = "media")]
    pub media: PathBuf,
    /// Command that runs a Liquidsoap script.
    #[env("LIQUIDSOAP_COMMAND", default = "liquidsoap")]
    pub liquidsoap_command: String,
    /// Go on air as soon as the server starts.
    #[env("ENGINE_AUTOSTART", default = false)]
    pub autostart: bool,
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
    #[env("ICECAST_SOURCE_PASSWORD", required)]
    pub icecast_source_password: String,
    #[env("ICECAST_ADMIN_PASSWORD", required)]
    pub icecast_admin_password: String,
    /// Reverse proxies in front of Icecast that give the address of listeners.
    #[env("ICECAST_TRUSTED_PROXIES", separator = ",")]
    pub icecast_trusted_proxies: Vec<String>,
    #[env("ICECAST_MAX_LISTENERS", default = 100)]
    pub icecast_max_listeners: u32,
    /// Country database in the MMDB format.
    #[env("GEOIP_DATABASE")]
    pub geoip_database: Option<PathBuf>,
}

impl Radio {
    pub fn icecast(&self) -> fadrcast_core::Result<IcecastConfig> {
        let mount = &self.icecast_mount;
        if !mount.starts_with('/') || mount.len() < 2 || mount.contains(|c: char| c.is_whitespace() || c == '?') {
            return Err(Error::Config(format!("ICECAST_MOUNT is `{mount}`: expected something like `/live`")));
        }
        if self.icecast_source_password == self.icecast_admin_password {
            return Err(Error::Config("ICECAST_SOURCE_PASSWORD and ICECAST_ADMIN_PASSWORD must be different".into()));
        }
        let trusted_proxies = self
            .icecast_trusted_proxies
            .iter()
            .map(|proxy| {
                proxy.trim().parse().map_err(|_| {
                    Error::Config(format!("ICECAST_TRUSTED_PROXIES contains `{proxy}`, which is not an IP address"))
                })
            })
            .collect::<fadrcast_core::Result<_>>()?;
        Ok(IcecastConfig {
            host: self.icecast_host.clone(),
            port: self.icecast_port,
            bind: self.icecast_bind.clone(),
            mount: mount.clone(),
            station_name: self.station_name.clone(),
            source_password: self.icecast_source_password.clone(),
            admin_password: self.icecast_admin_password.clone(),
            trusted_proxies,
            max_listeners: self.icecast_max_listeners,
        })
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
            media: absolute(app, &self.media),
            icecast: self.icecast()?,
            start_timeout: Duration::from_secs(self.start_timeout.as_secs()),
        })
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

// SPDX-License-Identifier: AGPL-3.0-only
//! Docker Compose, run on the project this container belongs to.

use crate::Version;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

/// A command that does not end is stuck. Downloading an image has longer.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
pub const DOWNLOAD: Duration = Duration::from_secs(45 * 60);
/// What is kept of what a command said.
const TAIL: usize = 1500;

pub struct Compose {
    pub program: String,
    pub project: String,
    /// Folder of `compose.yml` on the machine: the folders of the volumes are relative to it.
    pub folder: PathBuf,
    pub files: Vec<String>,
}

impl Compose {
    pub fn env_file(&self) -> PathBuf {
        self.folder.join(".env")
    }

    /// Run a command of Compose, as if `version` were in the settings. Its answer, or the end of what it said.
    pub async fn run(
        &self,
        arguments: &[&str],
        version: Option<Version>,
        patience: Option<Duration>,
    ) -> Result<String, String> {
        let mut command = Command::new(&self.program);
        // Whatever this container was given is not a setting of the project.
        command.env_clear().env("PATH", "/usr/local/bin:/usr/bin:/bin").env("HOME", "/tmp");
        if let Some(version) = version {
            command.env("FADRCAST_VERSION", version.to_string());
        }
        command.args(["--ansi", "never", "--progress", "plain", "-p", &self.project]);
        command.arg("--project-directory").arg(&self.folder);
        for file in &self.files {
            command.args(["-f", file]);
        }
        let command = command.args(arguments).stdin(Stdio::null()).kill_on_drop(true).output();
        let output = match tokio::time::timeout(patience.unwrap_or(PATIENCE), command).await {
            Ok(Ok(output)) => output,
            Ok(Err(error)) => return Err(format!("{}: {error}", self.program)),
            Err(_) => return Err(format!("`{}` takes too long", arguments.join(" "))),
        };
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
        let said = [output.stdout, output.stderr].concat();
        Err(tail(String::from_utf8_lossy(&said).trim()).to_owned())
    }

    /// The services of the project, with this version.
    pub async fn services(&self, version: Version) -> Result<Value, String> {
        let config = self.run(&["config", "--format", "json"], Some(version), None).await?;
        let mut config: Value = serde_json::from_str(&config).map_err(|error| error.to_string())?;
        Ok(config["services"].take())
    }

    /// Name of the image without its version. An error when the settings do not choose the version.
    pub async fn image(&self) -> Result<String, String> {
        let probe = Version { major: 0, minor: 0, patch: 0 };
        let services = self.services(probe).await?;
        let image = services["fadrcast"]["image"].as_str().unwrap_or_default();
        image.strip_suffix(&format!(":{probe}")).map(str::to_owned).ok_or_else(|| {
            format!("the image of the service `fadrcast` is `{image}`: it does not follow FADRCAST_VERSION")
        })
    }
}

fn tail(text: &str) -> &str {
    let start = text.len().saturating_sub(TAIL);
    &text[(start..text.len()).find(|index| text.is_char_boundary(*index)).unwrap_or(0)..]
}

/// Docker itself, for the little that Compose does not do.
pub struct Docker(reqwest::Client);

impl Docker {
    pub fn new(socket: &Path) -> Result<Self, String> {
        let client = reqwest::Client::builder().unix_socket(socket).timeout(Duration::from_secs(60)).build();
        Ok(Self(client.map_err(|error| error.to_string())?))
    }

    /// The project this container was started from.
    pub async fn project(&self, container: &str, program: &str) -> Result<Compose, String> {
        let url = format!("http://docker/containers/{container}/json");
        let answer = self.0.get(url).send().await.and_then(reqwest::Response::error_for_status);
        let answer = answer.map_err(|error| format!("Docker does not answer: {error}"))?;
        let container: Value = answer.json().await.map_err(|error| error.to_string())?;
        let label = |name: &str| {
            let label = container["Config"]["Labels"][format!("com.docker.compose.{name}")].as_str();
            label.map(str::to_owned).ok_or_else(|| "this container was not started by Docker Compose".to_owned())
        };
        Ok(Compose {
            program: program.to_owned(),
            project: label("project")?,
            folder: label("project.working_dir")?.into(),
            files: label("project.config_files")?.split(',').map(str::to_owned).collect(),
        })
    }

    /// Give back the space of a version nobody goes back to. Docker keeps what is in use.
    pub async fn remove_image(&self, image: &str) {
        let _ = self.0.delete(format!("http://docker/images/{image}")).send().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_long_answer_is_kept_whole_letters_included() {
        assert_eq!(tail("court"), "court");
        let long = "é".repeat(TAIL);
        assert!(tail(&long).len() <= TAIL && tail(&long).chars().all(|letter| letter == 'é'));
        assert!(tail(&format!("a{long}")).chars().all(|letter| letter == 'é'));
    }
}

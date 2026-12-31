// SPDX-License-Identifier: AGPL-3.0-only
use crate::compose::{Compose, DOWNLOAD, Docker};
use crate::{ALIVE, Alive, Order, Outcome, REPORT, Reason, Report, Stage, WayBack, env, now, read, write};
use serde_json::json;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};
use tokio::time::{Instant, sleep};

/// The last update that went well: the version before it is no longer needed after the next one.
const LAST: &str = "last.json";
/// An image takes about one, and the copy of the database comes with it.
const ROOM: u64 = 3 * 1024 * 1024 * 1024;

type Trouble = (Reason, String);

#[derive(Debug, Clone)]
pub struct Settings {
    /// The Compose program.
    pub program: String,
    pub socket: PathBuf,
    /// Data of the server, which this program only reads.
    pub data: PathBuf,
    /// Folder of the reports.
    pub reports: PathBuf,
    /// Where the folder of the project is, in this container.
    pub project: PathBuf,
    pub webhook: Option<String>,
    /// How long a version that just started may take to be heard.
    pub patience: Duration,
}

impl Settings {
    pub fn from_env() -> Self {
        let read = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
        let path = |name: &str, default: &str| PathBuf::from(read(name).unwrap_or_else(|| default.into()));
        Self {
            program: read("COMPOSE_COMMAND").unwrap_or_else(|| "docker-compose".into()),
            socket: path("DOCKER_SOCKET", "/var/run/docker.sock"),
            data: path("DATA_PATH", "/data"),
            reports: path("UPDATER_PATH", "/updater"),
            project: path("PROJECT_PATH", "/project"),
            webhook: read("ALERT_WEBHOOK_URL"),
            patience: Duration::from_secs(120),
        }
    }
}

/// `fadrcast updater`, for as long as the installation runs. With `refresh`, replace the updater itself: it cannot, as
/// it would stop halfway.
pub fn main(refresh: bool) -> ExitCode {
    let settings = Settings::from_env();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
    let done = match runtime {
        Ok(runtime) => runtime.block_on(work(settings, refresh)),
        Err(error) => Err(error.to_string()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn work(settings: Settings, refresh: bool) -> Result<(), String> {
    let mut terminate = signal(SignalKind::terminate()).map_err(|error| error.to_string())?;
    let work = async {
        if refresh {
            let compose = open(&settings).await?.compose;
            return compose.run(&["up", "-d", "--no-build", "--no-deps", "updater"], None, None).await.map(|_| ());
        }
        let problem = Arc::new(std::sync::Mutex::new(Some("it is starting".to_owned())));
        tokio::spawn(say_alive(settings.reports.join(ALIVE), problem.clone()));
        let told = |now: Option<String>| *problem.lock().unwrap() = now;
        let updater = loop {
            match open(&settings).await {
                Ok(updater) => break updater,
                Err(error) => {
                    eprintln!("cannot update this installation: {error}");
                    told(Some(error));
                    sleep(Duration::from_secs(60)).await;
                }
            }
        };
        told(None);
        eprintln!("ready to update {}", updater.compose.folder.display());
        updater.resume().await;
        loop {
            updater.look().await;
            sleep(Duration::from_secs(2)).await;
        }
    };
    tokio::select! {
        // An update in progress goes on at the next start.
        _ = terminate.recv() => Ok(()),
        result = work => result,
    }
}

async fn say_alive(file: PathBuf, problem: Arc<std::sync::Mutex<Option<String>>>) {
    loop {
        let problem = problem.lock().unwrap().clone();
        // Told as soon as it is known.
        let wait = if problem.is_some() { 2 } else { 10 };
        if let Err(error) = write(&file, &Alive { at: now(), problem }) {
            eprintln!("cannot write {}: {error}", file.display());
        }
        sleep(Duration::from_secs(wait)).await;
    }
}

/// Find the project, and make sure that its version can be changed.
async fn open(settings: &Settings) -> Result<Updater, String> {
    let docker = Docker::new(&settings.socket)?;
    let container = std::fs::read_to_string("/etc/hostname").map_err(|error| error.to_string())?;
    let compose = docker.project(container.trim(), &settings.program).await?;
    // Compose writes the folder of the project in what it creates: it has to be the one of the machine.
    if !compose.folder.exists() {
        if let Some(parent) = compose.folder.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::os::unix::fs::symlink(&settings.project, &compose.folder).map_err(|error| error.to_string())?;
    }
    if compose.folder.canonicalize().ok() != settings.project.canonicalize().ok() {
        return Err(format!("{} already exists in this container", compose.folder.display()));
    }
    let image = compose.image().await?;
    Ok(Updater { settings: settings.clone(), compose, docker, image })
}

pub(crate) struct Updater {
    settings: Settings,
    compose: Compose,
    docker: Docker,
    /// Without its version.
    image: String,
}

impl Updater {
    fn save(&self, report: &Report) {
        if let Err(error) = write(&self.settings.reports.join(REPORT), report) {
            eprintln!("cannot write the report: {error}");
        }
    }

    fn stage(&self, report: &mut Report, stage: Stage) {
        eprintln!("{} -> {}: {stage:?}", report.from, report.to);
        report.stage = stage;
        self.save(report);
    }

    fn finish(&self, mut report: Report, outcome: Outcome, trouble: Option<Trouble>) -> Report {
        let (reason, detail) = trouble.unzip();
        eprintln!("{} -> {}: {outcome:?} {reason:?} {}", report.from, report.to, detail.as_deref().unwrap_or_default());
        report.finished_at = Some(now());
        report.outcome = Some(outcome);
        report.reason = reason;
        report.detail = detail.filter(|detail| !detail.is_empty());
        self.save(&report);
        report
    }

    /// Take the order of the server, if it is a new one.
    async fn look(&self) {
        let Some(order) = read::<Order>(&self.settings.data.join(crate::ORDER)) else { return };
        let last = read::<Report>(&self.settings.reports.join(REPORT));
        if last.is_none_or(|report| report.id != order.id) {
            self.update(order).await;
        }
    }

    /// The machine stopped in the middle of an update.
    async fn resume(&self) {
        let Some(report) = read::<Report>(&self.settings.reports.join(REPORT)) else { return };
        if report.finished_at.is_some() {
            return;
        }
        let version = env::version(&self.compose.env_file()).ok().flatten();
        let interrupted = (Reason::Interrupted, String::new());
        match &report.way_back {
            Some(_) if report.stage == Stage::Restoring => {
                self.restore(report, interrupted).await;
            }
            Some(_) if version == Some(report.to.to_string()) => {
                self.switch(report).await;
            }
            _ => {
                self.finish(report, Outcome::Failed, Some(interrupted));
            }
        }
    }

    async fn update(&self, order: Order) -> Report {
        let Order { id, from, to } = order;
        let mut report = Report {
            id,
            from,
            to,
            stage: Stage::Downloading,
            started_at: now(),
            finished_at: None,
            outcome: None,
            reason: None,
            detail: None,
            way_back: None,
        };
        self.stage(&mut report, Stage::Downloading);
        match self.prepare(&mut report).await {
            Ok(()) => self.switch(report).await,
            Err(trouble) => self.finish(report, Outcome::Failed, Some(trouble)),
        }
    }

    /// Everything that can fail while the station plays on.
    async fn prepare(&self, report: &mut Report) -> Result<(), Trouble> {
        let env_file = self.compose.env_file();
        let settings = |error: std::io::Error| (Reason::Settings, error.to_string());
        let version = env::version(&env_file).map_err(settings)?;
        let known = version.as_deref().and_then(|version| version.parse().ok());
        // The server says which version it is, and it might not be the server any more.
        if report.to <= report.from || known.is_some_and(|known| report.to <= known) {
            return Err((Reason::NotNewer, String::new()));
        }
        // The folder of the reports is a volume: it is where images are.
        let disk = rustix::fs::statvfs(&self.settings.reports).map_err(|error| settings(error.into()))?;
        let room = disk.f_bavail * disk.f_frsize;
        if room < ROOM {
            return Err((Reason::NoRoom, format!("{} MB left", room / 1024 / 1024)));
        }
        let pull = ["pull", "--policy", "missing", "fadrcast"];
        let pulled = self.compose.run(&pull, Some(report.to), Some(DOWNLOAD)).await;
        pulled.map_err(|error| (Reason::Download, error))?;

        self.stage(report, Stage::Saving);
        let copy = format!("/data/storage/app/backups/before-{}-{}.sqlite", report.to, now());
        let saved = self.exec(&["backup", &copy]).await;
        saved.map_err(|error| (Reason::Backup, error))?;
        // As this version writes it with the stations of today: only the next version can make a difference then.
        let _ = self.exec(&["icecast:config"]).await;
        report.way_back = Some(WayBack {
            version,
            copy,
            heard: self.is_heard().await,
            icecast: self.icecast().await.unwrap_or_default(),
        });
        self.save(report);
        env::set_version(&env_file, Some(&report.to.to_string())).map_err(settings)
    }

    /// From here on, either the new version is heard or the previous one comes back.
    async fn switch(&self, mut report: Report) -> Report {
        let before = report.way_back.clone().expect("known before anything changes");
        self.stage(&mut report, Stage::Restarting);
        let started = self.start().await.map_err(|error| (Reason::Start, error));
        let checked = match started {
            Ok(()) => {
                self.stage(&mut report, Stage::Checking);
                self.check(&before).await
            }
            Err(trouble) => Err(trouble),
        };
        if let Err(trouble) = checked {
            return self.restore(report, trouble).await;
        }
        // The listeners who waited are back on the station: what kept them can change too.
        let after = self.finish_the_rest(&before).await;
        let report = self.finish(report, Outcome::Done, None);
        if let Err(error) = after {
            eprintln!("the version is in place, but not everywhere: {error}");
        }
        self.clean(&report).await;
        let refresh = ["run", "-d", "--rm", "--no-deps", "-T", "updater", "updater", "refresh"];
        if let Err(error) = self.compose.run(&refresh, None, None).await {
            eprintln!("the updater keeps its version: {error}");
        }
        report
    }

    async fn restore(&self, mut report: Report, trouble: Trouble) -> Report {
        let before = report.way_back.clone().expect("known before anything changes");
        self.stage(&mut report, Stage::Restoring);
        let back = async {
            env::set_version(&self.compose.env_file(), before.version.as_deref()).map_err(|error| error.to_string())?;
            self.compose.run(&["stop", "fadrcast"], None, None).await?;
            // The new version may have changed the database: the previous one only knows its own.
            self.compose
                .run(&["run", "--rm", "--no-deps", "-T", "fadrcast", "restore", &before.copy], None, None)
                .await?;
            self.start().await
        };
        match back.await {
            Ok(()) => {
                let report = self.finish(report, Outcome::RolledBack, Some(trouble));
                self.docker.remove_image(&format!("{}:{}", self.image, report.to)).await;
                report
            }
            Err(error) => {
                let (reason, detail) = trouble;
                let report = self.finish(report, Outcome::Broken, Some((reason, format!("{detail}\n{error}"))));
                self.call_for_help(&report).await;
                report
            }
        }
    }

    async fn start(&self) -> Result<(), String> {
        let up = ["up", "-d", "--no-build", "--no-deps", "--wait", "--wait-timeout", "280", "fadrcast"];
        self.compose.run(&up, None, None).await.map(|_| ())
    }

    async fn check(&self, before: &WayBack) -> Result<(), Trouble> {
        let limit = Instant::now() + self.settings.patience;
        while before.heard && !self.is_heard().await {
            if Instant::now() > limit {
                return Err((Reason::Silent, String::new()));
            }
            sleep(Duration::from_secs(3)).await;
        }
        Ok(())
    }

    async fn finish_the_rest(&self, before: &WayBack) -> Result<(), String> {
        let services = self.compose.services(crate::Version { major: 0, minor: 0, patch: 0 }).await?;
        if services["standby"].is_object() {
            self.compose.run(&["up", "-d", "--no-build", "--no-deps", "standby"], None, None).await?;
        }
        // It only reads its configuration when it starts, and listeners all leave: not without a reason.
        if services["icecast"].is_object() && self.icecast().await.is_some_and(|now| now != before.icecast) {
            self.compose.run(&["restart", "icecast"], None, None).await?;
        }
        Ok(())
    }

    /// The version that was just replaced stays, to go back by hand. The one before goes.
    async fn clean(&self, report: &Report) {
        let file = self.settings.reports.join(LAST);
        if let Some(last) = read::<Report>(&file)
            && last.from != report.from
        {
            self.docker.remove_image(&format!("{}:{}", self.image, last.from)).await;
        }
        if let Err(error) = write(&file, report) {
            eprintln!("cannot write {}: {error}", file.display());
        }
    }

    /// Run `fadrcast` in the container of the server.
    async fn exec(&self, arguments: &[&str]) -> Result<String, String> {
        let command = [&["exec", "-T", "fadrcast", "fadrcast"], arguments].concat();
        self.compose.run(&command, None, None).await
    }

    /// Every station that should be on air is.
    async fn is_heard(&self) -> bool {
        self.exec(&["healthcheck", "stream"]).await.is_ok()
    }

    async fn icecast(&self) -> Option<u64> {
        let show = ["exec", "-T", "fadrcast", "cat", "/data/icecast/icecast.xml"];
        let configuration = self.compose.run(&show, None, None).await.ok()?;
        let mut hasher = DefaultHasher::new();
        configuration.hash(&mut hasher);
        Some(hasher.finish())
    }

    /// The server tells everything else itself, but it is down.
    async fn call_for_help(&self, report: &Report) {
        let Some(webhook) = &self.settings.webhook else { return };
        let Report { from, to, .. } = report;
        let text = format!(
            "Fadrcast : la mise à jour {to} a échoué, et la version {from} n’a pas pu être remise en place. La radio \
             est arrêtée. Il faut intervenir sur le serveur."
        );
        let message = json!({ "event": "update_broken", "version": to, "text": text, "content": text });
        let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).build();
        for wait in [0, 30, 300] {
            sleep(Duration::from_secs(wait)).await;
            let Ok(client) = &client else { return };
            let sent = client.post(webhook).json(&message).send().await.and_then(reqwest::Response::error_for_status);
            match sent {
                Ok(_) => return,
                // Its address is often a secret.
                Err(error) => eprintln!("alert not sent: {}", error.without_url()),
            }
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

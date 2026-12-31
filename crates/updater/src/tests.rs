// SPDX-License-Identifier: AGPL-3.0-only
//! With a script in the place of Compose, which notes what it is asked and fails on demand.

use super::*;
use std::os::unix::fs::PermissionsExt;

const SCRIPT: &str = r#"#!/bin/bash
cd "$(dirname "$0")"
while [[ $1 == -* ]]; do shift 2; done
version=$FADRCAST_VERSION
[ -n "$version" ] || version=$(sed -n 's/^FADRCAST_VERSION=//p' .env)
echo "$version $*" >> log
case "$*" in
  *config*) echo '{"services":{"fadrcast":{"image":"example/fadrcast:'"$version"'"},"standby":{},"icecast":{}}}';;
  *icecast.xml*) cat icecast.xml;;
esac
while read -r failing; do
  [[ -z $failing || "$version $*" != $failing ]] || { echo "no: $failing" >&2; exit 1; }
done < <(cat fails; echo)
[[ "$*" != "up "*" fadrcast" ]] || cp icecast.new icecast.xml
"#;

struct Yard {
    updater: Updater,
    folder: PathBuf,
}

impl Yard {
    fn new(name: &str, fails: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("fadrcast-updater-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("updates")).unwrap();
        for (file, content) in [
            ("compose", SCRIPT),
            ("fails", fails),
            ("icecast.xml", "a"),
            ("icecast.new", "a"),
            (".env", "A=1\nFADRCAST_VERSION=0.2.0\n"),
        ] {
            std::fs::write(folder.join(file), content).unwrap();
        }
        let program = folder.join("compose");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let program = program.to_str().unwrap().to_owned();
        let settings = Settings {
            program: program.clone(),
            socket: folder.join("no-docker"),
            data: folder.clone(),
            reports: folder.clone(),
            project: folder.clone(),
            webhook: None,
            patience: Duration::ZERO,
        };
        let docker = Docker::new(&settings.socket).unwrap();
        let compose = Compose { program, project: "radio".into(), folder: folder.clone(), files: vec!["c.yml".into()] };
        let image = "example/fadrcast".into();
        Self { updater: Updater { settings, compose, docker, image }, folder }
    }

    fn order(&self, id: i64, to: &str) {
        let order = Order { id, from: "0.2.0".parse().unwrap(), to: to.parse().unwrap() };
        write(&self.folder.join(crate::ORDER), &order).unwrap();
    }

    fn report(&self) -> Report {
        read(&self.folder.join(REPORT)).unwrap()
    }

    fn version(&self) -> Option<String> {
        env::version(&self.folder.join(".env")).unwrap()
    }

    /// What Compose was asked since the last call, without the names of files that change.
    fn asked(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.folder.join("log")).unwrap_or_default();
        let _ = std::fs::remove_file(self.folder.join("log"));
        log.lines()
            .filter(|line| !line.contains(" config --"))
            .map(|line| line.split("/data").next().unwrap().trim().into())
            .collect()
    }
}

impl Drop for Yard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

const UP: &str = "up -d --no-build --no-deps --wait --wait-timeout 280 fadrcast";

#[tokio::test]
async fn listeners_are_kept_while_the_station_changes() {
    let yard = Yard::new("done", "");
    assert_eq!(yard.updater.compose.image().await.as_deref(), Ok("example/fadrcast"));
    yard.order(1, "0.3.0");
    yard.updater.look().await;
    let report = yard.report();
    assert_eq!((report.outcome, report.reason), (Some(Outcome::Done), None), "{report:?}");
    assert_eq!(yard.version().as_deref(), Some("0.3.0"));
    let asked = yard.asked();
    let expected = [
        "0.3.0 pull --policy missing fadrcast",
        "0.2.0 exec -T fadrcast fadrcast backup",
        "0.2.0 exec -T fadrcast fadrcast icecast:config",
        "0.2.0 exec -T fadrcast fadrcast healthcheck stream",
        "0.2.0 exec -T fadrcast cat",
        &format!("0.3.0 {UP}"),
        "0.3.0 exec -T fadrcast fadrcast healthcheck stream",
        "0.3.0 up -d --no-build --no-deps standby",
        "0.3.0 exec -T fadrcast cat",
        "0.3.0 run -d --rm --no-deps -T updater updater refresh",
    ];
    assert_eq!(asked, expected);

    // The same order stays there until the server takes it away.
    yard.updater.look().await;
    yard.updater.resume().await;
    assert!(yard.asked().is_empty());
}

#[tokio::test]
async fn icecast_restarts_only_for_another_configuration() {
    let yard = Yard::new("icecast", "");
    std::fs::write(yard.folder.join("icecast.new"), "b").unwrap();
    yard.order(1, "0.3.0");
    yard.updater.look().await;
    assert!(yard.asked().contains(&"0.3.0 restart icecast".to_owned()));
}

#[tokio::test]
async fn nothing_is_touched_when_the_preparation_fails() {
    for (fails, to, reason) in [
        ("* pull *", "0.3.0", Reason::Download),
        ("* backup *", "0.3.0", Reason::Backup),
        ("", "0.2.0", Reason::NotNewer),
        ("", "0.1.9", Reason::NotNewer),
    ] {
        let yard = Yard::new(reason.name(), fails);
        yard.order(1, to);
        yard.updater.look().await;
        let report = yard.report();
        assert_eq!((report.outcome, report.reason), (Some(Outcome::Failed), Some(reason)));
        assert_eq!(yard.version().as_deref(), Some("0.2.0"));
        assert!(!yard.asked().iter().any(|line| line.contains(" up ") || line.contains(" stop ")), "{reason:?}");
    }
}

#[tokio::test]
async fn a_version_that_does_not_work_goes_away_with_its_database() {
    // It does not start; then, it starts but nobody hears it.
    for (fails, reason) in [("0.3.0 up *", Reason::Start), ("0.3.0 * stream", Reason::Silent)] {
        let yard = Yard::new(reason.name(), fails);
        yard.order(1, "0.3.0");
        yard.updater.look().await;
        let report = yard.report();
        assert_eq!((report.outcome, report.reason), (Some(Outcome::RolledBack), Some(reason)));
        assert_eq!(yard.version().as_deref(), Some("0.2.0"));
        let asked = yard.asked();
        let last = ["0.2.0 stop fadrcast", "0.2.0 run --rm --no-deps -T fadrcast restore", &format!("0.2.0 {UP}")];
        assert_eq!(asked[asked.len() - 3..], last);
    }
}

#[tokio::test]
async fn a_station_that_was_silent_does_not_prevent_an_update() {
    let yard = Yard::new("off", "* stream");
    yard.order(1, "0.3.0");
    yard.updater.look().await;
    assert_eq!(yard.report().outcome, Some(Outcome::Done));
}

#[tokio::test]
async fn neither_version_starts() {
    let yard = Yard::new("broken", "* up *");
    yard.order(1, "0.3.0");
    yard.updater.look().await;
    let report = yard.report();
    assert_eq!((report.outcome, report.reason), (Some(Outcome::Broken), Some(Reason::Start)));
}

#[tokio::test]
async fn an_update_cut_in_the_middle_is_finished() {
    let yard = Yard::new("cut", "");
    yard.order(1, "0.3.0");
    yard.updater.look().await;
    yard.asked();
    let mut report = yard.report();
    (report.finished_at, report.outcome, report.stage) = (None, None, Stage::Restarting);
    yard.updater.save(&report);
    yard.updater.resume().await;
    assert_eq!(yard.report().outcome, Some(Outcome::Done));
    assert_eq!(yard.asked()[0], format!("0.3.0 {UP}"));

    // Cut before anything changed.
    env::set_version(&yard.folder.join(".env"), Some("0.2.0")).unwrap();
    report.stage = Stage::Saving;
    yard.updater.save(&report);
    yard.updater.resume().await;
    assert_eq!((yard.report().outcome, yard.report().reason), (Some(Outcome::Failed), Some(Reason::Interrupted)));
    assert!(yard.asked().is_empty());
}

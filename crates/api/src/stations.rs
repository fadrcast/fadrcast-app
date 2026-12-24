// SPDX-License-Identifier: AGPL-3.0-only
//! What every station gets when it is created: an address for its stream, and a folder for its music.

use crate::models::{Category, Station};
use laravel::model::{create, update};
use laravel::prelude::*;
use std::io::ErrorKind;
use std::path::Path;

/// Without a mount point, it comes from the name.
pub async fn open(
    root: &Path,
    team_id: i64,
    name: &str,
    timezone: &str,
    mount: Option<String>,
) -> laravel::Result<Station> {
    let slug = slug(name);
    let mount = match mount {
        Some(mount) => mount,
        None => {
            let mut mount = format!("/stream/{slug}");
            let mut copy = 1;
            while is_taken(&mount).await? {
                copy += 1;
                mount = format!("/stream/{slug}-{copy}");
            }
            mount
        }
    };
    let folder = new_folder(root, &slug)?;
    let created = create!(Station { team_id, name, timezone, mount, folder: &folder }).await;
    if created.is_err() {
        // Empty, and nobody knows it.
        let _ = std::fs::remove_dir(root.join(&folder));
    }
    created
}

pub async fn is_taken(mount: &str) -> laravel::Result<bool> {
    Station::query().filter(Station::mount.eq(mount)).exists().await
}

/// `Radio Été 80` becomes `radio-ete-80`.
pub fn slug(name: &str) -> String {
    let slug = name.ascii().slug();
    if slug.is_empty() { "station".into() } else { slug.chars().take(60).collect() }
}

/// `name`, `name-2`, `name-3`... The folders of the categories are inside those of the stations: a station with the
/// name of one would be confusing.
fn names(name: &str) -> impl Iterator<Item = String> {
    let copies = (1..1000).map(move |copy| if copy == 1 { name.to_owned() } else { format!("{name}-{copy}") });
    copies.filter(|folder| Category::of(&format!("{folder}/")).is_none())
}

/// Create a folder of music that nobody uses. Returns its name.
fn new_folder(root: &Path, name: &str) -> laravel::Result<String> {
    std::fs::create_dir_all(root)?;
    for folder in names(name) {
        match std::fs::create_dir(root.join(&folder)) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(laravel::abort_with(503, format!("cannot create the music folder: {error}"))),
        }
    }
    Err(laravel::Error::msg("too many folders have this name"))
}

/// The first station once had the whole music folder: give it one inside, like the others. Called before the server
/// starts. It can be interrupted at any time, and goes on from there at the next start.
pub async fn move_in(root: &Path) -> laravel::Result<()> {
    let stations = Station::query().order_by(Station::id.asc()).get().await?;
    let others: Vec<_> = stations.iter().map(|station| station.folder.clone()).collect();
    for mut station in stations {
        // Hidden from a scan until everything is there.
        let waiting = root.join(format!(".station-{}", station.id));
        if station.folder.is_empty() {
            std::fs::create_dir_all(&waiting)?;
            gather(root, &waiting, &others)?;
            let folder = names(&slug(&station.name))
                .find(|folder| !root.join(folder).exists())
                .ok_or_else(|| laravel::Error::msg("too many folders have this name"))?;
            tracing::info!(folder, "the first station gets a folder of its own");
            update!(station { folder }).await?;
        }
        if waiting.is_dir() {
            std::fs::rename(&waiting, root.join(&station.folder))?;
        }
    }
    Ok(())
}

/// Move what is in `root` to `target`, a folder inside, except what belongs to the other stations. All or nothing.
fn gather(root: &Path, target: &Path, others: &[String]) -> std::io::Result<()> {
    let result = (|| {
        for entry in std::fs::read_dir(root)?.collect::<Result<Vec<_>, _>>()? {
            let name = entry.file_name();
            let text = name.to_string_lossy();
            if text.starts_with('.') || text == "lost+found" || others.iter().any(|folder| *folder == text) {
                continue;
            }
            std::fs::rename(entry.path(), target.join(&name))?;
        }
        Ok(())
    })();
    if result.is_err() {
        for entry in std::fs::read_dir(target).into_iter().flatten().flatten() {
            let _ = std::fs::rename(entry.path(), root.join(entry.file_name()));
        }
        let _ = std::fs::remove_dir(target);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use laravel::Application;

    fn tree(root: &Path) -> Vec<String> {
        let mut files: Vec<_> = fadrcast_engine::files::audio_files(root, &[])
            .unwrap()
            .into_iter()
            .map(|file| file.strip_prefix(root).unwrap().to_string_lossy().into_owned())
            .collect();
        files.sort();
        files
    }

    fn touch(root: &Path, files: &[&str]) {
        for file in files {
            let file = root.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
    }

    #[laravel::test(app = crate::testing::create)]
    async fn the_first_station_moves_into_a_folder_of_its_own(_app: Application) -> laravel::Result<()> {
        let mut first = crate::testing::station().await?;
        let root = std::env::temp_dir().join(format!("fadrcast-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        update!(first { folder: "", name: "Radio Été" }).await?;
        create!(Station { team_id: first.team_id, name: "Rock", mount: "/stream/rock", folder: "rock" }).await?;
        // A folder with the name of the station is music like the rest.
        touch(&root, &["song.mp3", "ads/one.mp3", "radio-ete/live.mp3", "rock/song.mp3", ".hidden/x.mp3"]);

        move_in(&root).await?;
        let all = ["radio-ete/ads/one.mp3", "radio-ete/radio-ete/live.mp3", "radio-ete/song.mp3", "rock/song.mp3"];
        assert_eq!(tree(&root), all);
        assert_eq!(Station::find_or_fail(first.id).await?.folder, "radio-ete");
        move_in(&root).await?;
        assert_eq!(tree(&root), all, "once");

        // Interrupted just before the end.
        std::fs::rename(root.join("radio-ete"), root.join(".station-1"))?;
        move_in(&root).await?;
        assert_eq!(tree(&root), all);

        // Interrupted in the middle.
        let mut first = Station::find_or_fail(first.id).await?;
        update!(first { folder: "" }).await?;
        std::fs::rename(root.join("radio-ete"), root.join(".station-1"))?;
        std::fs::rename(root.join(".station-1/song.mp3"), root.join("song.mp3"))?;
        move_in(&root).await?;
        assert_eq!(tree(&root), all);
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn a_folder_that_cannot_be_moved_leaves_everything_in_place() {
        let root = std::env::temp_dir().join(format!("fadrcast-stuck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        touch(&root, &["a.mp3", "b/c.mp3", ".to/b/other.mp3"]);
        // `b` is already there, and not empty.
        assert!(gather(&root, &root.join(".to"), &[]).is_err());
        assert_eq!(tree(&root), ["a.mp3", "b/c.mp3"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folder_never_has_the_name_of_a_category() {
        assert_eq!(names("music").next().unwrap(), "music-2");
        assert_eq!(names("rock").take(2).collect::<Vec<_>>(), ["rock", "rock-2"]);
    }
}

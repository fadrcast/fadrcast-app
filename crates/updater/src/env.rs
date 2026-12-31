// SPDX-License-Identifier: AGPL-3.0-only
//! The version, in the `.env` file next to `compose.yml`: a `docker compose up` typed by hand must find it there.

use std::io;
use std::os::unix::fs::{MetadataExt, chown};
use std::path::Path;

const NAME: &str = "FADRCAST_VERSION=";

/// What the settings say about the version.
pub fn version(file: &Path) -> io::Result<Option<String>> {
    Ok(text(file)?.lines().rev().find_map(value).map(str::to_owned))
}

/// Change this line only. The file has the passwords of its owner: it stays theirs, and as private as it was.
pub fn set_version(file: &Path, version: Option<&str>) -> io::Result<()> {
    let changed = with_version(&text(file)?, version);
    let folder = file.parent().unwrap_or(Path::new("/"));
    // Through a link, write where it leads.
    let file = file.canonicalize().unwrap_or_else(|_| file.to_owned());
    let new = file.with_file_name(".env.fadrcast-new");
    let _ = std::fs::remove_file(&new);
    let owner = if file.exists() {
        // Also gives it the same rights, before there is anything new in it.
        std::fs::copy(&file, &new)?;
        file.metadata()?
    } else {
        folder.metadata()?
    };
    std::fs::write(&new, changed)?;
    chown(&new, Some(owner.uid()), Some(owner.gid()))?;
    std::fs::File::open(&new)?.sync_all()?;
    std::fs::rename(new, file)
}

fn text(file: &Path) -> io::Result<String> {
    match std::fs::read_to_string(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

fn value(line: &str) -> Option<&str> {
    let line = line.trim_start();
    Some(line.strip_prefix("export ").unwrap_or(line).strip_prefix(NAME)?.trim())
}

fn with_version(text: &str, version: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().filter(|line| value(line).is_none()).map(str::to_owned).collect();
    if let Some(version) = version {
        let place = text.lines().position(|line| value(line).is_some()).unwrap_or(lines.len());
        lines.insert(place, format!("{NAME}{version}"));
    }
    lines.into_iter().map(|line| line + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn only_the_line_of_the_version_changes() {
        let text = "APP_URL=https://a\nFADRCAST_VERSION=0.2.0\n# mine\nSMTP_PASSWORD='a b'\n";
        let changed = with_version(text, Some("0.3.0"));
        assert_eq!(changed, "APP_URL=https://a\nFADRCAST_VERSION=0.3.0\n# mine\nSMTP_PASSWORD='a b'\n");
        assert_eq!(with_version(&changed, Some("0.2.0")), text);
        // It was not there: it goes to the end, even without a line break, and leaves without a trace.
        assert_eq!(with_version("A=1", Some("0.3.0")), "A=1\nFADRCAST_VERSION=0.3.0\n");
        assert_eq!(with_version("A=1\nFADRCAST_VERSION=0.3.0\n", None), "A=1\n");
    }

    #[test]
    fn the_file_stays_private() -> io::Result<()> {
        let folder = std::env::temp_dir().join(format!("fadrcast-env-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder)?;
        let file = folder.join(".env");
        assert_eq!(version(&file)?, None);
        set_version(&file, Some("0.2.0"))?;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
        set_version(&file, Some("0.3.0"))?;
        assert_eq!(version(&file)?.as_deref(), Some("0.3.0"));
        assert_eq!(file.metadata()?.permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(&folder)?.count(), 1);
        std::fs::remove_dir_all(folder)
    }
}

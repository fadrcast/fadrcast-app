// SPDX-License-Identifier: AGPL-3.0-only
//! `CHANGELOG.md`, the only place that says what a version changes. The one of this version is in the program; the one of
//! the latest version, published with it, tells which versions exist.
//!
//! ```text
//! ## 1.4.0 - 2027-02-01
//! ### Nouveautés
//! - Something.
//! ```

use fadrcast_updater::Version;
use serde::Serialize;

pub const INSTALLED: &str = include_str!("../../../CHANGELOG.md");

/// Sections that ask nothing of anyone. With any other one, « À faire avant » for instance, or a mistake in the name, a
/// version is not installed without someone who read it.
const HARMLESS: [&str; 4] = ["Nouveautés", "Améliorations", "Corrections", "Sécurité"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Release {
    #[cfg_attr(test, ts(type = "string"))]
    pub version: Version,
    /// Day it came out, such as 2027-02-01.
    pub date: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Section {
    pub title: String,
    /// It has to be read before the update.
    pub warning: bool,
    /// Plain text.
    pub items: Vec<String>,
}

impl Release {
    /// Whether someone has to read about it first: it asks for something, or changes what others rely on.
    pub fn needs_someone(&self, current: Version) -> bool {
        self.version.major != current.major || self.sections.iter().any(|section| section.warning)
    }
}

/// The versions, the latest first. What comes before the first one, and those not yet published, are left out.
pub fn parse(text: &str) -> Vec<Release> {
    let mut releases: Vec<Release> = Vec::new();
    let mut is_known = false;
    for line in text.lines().map(str::trim) {
        if let Some(title) = line.strip_prefix("## ") {
            let (version, date) = title.split_once(" - ").unwrap_or((title, ""));
            let version = version.trim().parse();
            is_known = version.is_ok();
            if let Ok(version) = version {
                releases.push(Release { version, date: date.trim().to_owned(), sections: Vec::new() });
            }
            continue;
        }
        let Some(release) = releases.last_mut().filter(|_| is_known && !line.is_empty()) else { continue };
        if let Some(title) = line.strip_prefix("### ") {
            let title = title.trim().to_owned();
            let warning = !HARMLESS.contains(&title.as_str());
            release.sections.push(Section { title, warning, items: Vec::new() });
            continue;
        }
        if release.sections.is_empty() {
            // Said outside of any section: who knows what it is.
            release.sections.push(Section { title: "À lire".to_owned(), warning: true, items: Vec::new() });
        }
        let Some(section) = release.sections.last_mut() else { continue };
        match (line.strip_prefix("- "), section.items.last_mut()) {
            (Some(item), _) => section.items.push(item.to_owned()),
            (None, None) => section.items.push(line.to_owned()),
            // The rest of a long line.
            (None, Some(item)) => *item = format!("{item} {line}"),
        }
    }
    releases.sort_by_key(|release| std::cmp::Reverse(release.version));
    releases
}

/// The versions after this one, the latest first.
pub fn after(releases: &[Release], current: Version) -> Vec<Release> {
    releases.iter().filter(|release| release.version > current).cloned().collect()
}

/// How far a server goes by itself, and the first version it does not take by itself.
pub fn by_itself(newer: &[Release], current: Version) -> (Option<&Release>, Option<&Release>) {
    let steps: Vec<&Release> = newer.iter().rev().collect();
    let harmless = steps.iter().position(|release| release.needs_someone(current)).unwrap_or(steps.len());
    (steps[..harmless].last().copied(), steps.get(harmless).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# Versions\n\nAu sujet.\n\n## Non publié\n### Nouveautés\n- Pas encore.\n\n\
        ## 1.0.0 - 2027-03-01\n### Nouveautés\n- Tout.\n\n\
        ## 0.4.0 - 2027-02-15\n### À faire avant\n- Ajouter `X`\n  dans `.env`.\n### Corrections\n- Un.\n- Deux.\n\n\
        ## 0.3.1 - 2027-02-02\n### Corrections\n- Trois.\n\n## 0.3.0 - 2027-02-01\n### Nouveautés\n- Quatre.\n";

    fn version(text: &str) -> Version {
        text.parse().unwrap()
    }

    #[test]
    fn each_version_says_what_it_changes() {
        let releases = parse(TEXT);
        assert_eq!(
            releases.iter().map(|each| each.version.to_string()).collect::<Vec<_>>(),
            ["1.0.0", "0.4.0", "0.3.1", "0.3.0"]
        );
        let todo = &releases[1];
        assert_eq!((todo.date.as_str(), todo.sections.len()), ("2027-02-15", 2));
        assert_eq!(todo.sections[0].items, ["Ajouter `X` dans `.env`."]);
        assert_eq!((todo.sections[0].warning, todo.sections[1].warning), (true, false));
        assert_eq!(todo.sections[1].items, ["Un.", "Deux."]);
    }

    #[test]
    fn a_server_stops_before_what_needs_someone() {
        let releases = parse(TEXT);
        let choice = |current: &str| {
            let newer = after(&releases, version(current));
            let (target, blocked) = by_itself(&newer, version(current));
            let name = |release: Option<&Release>| release.map(|release| release.version.to_string());
            (name(target), name(blocked))
        };
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(choice("0.2.0"), (some("0.3.1"), some("0.4.0")));
        assert_eq!(choice("0.3.1"), (None, some("0.4.0")));
        // Another first number is enough.
        assert_eq!(choice("0.4.0"), (None, some("1.0.0")));
        assert_eq!(choice("1.0.0"), (None, None));
    }

    #[test]
    fn a_section_with_an_unknown_name_needs_someone() {
        for text in [
            "## 0.3.0 - x\n### Nouveautes\n- A.",
            "## 0.3.0\nAttention.",
            "## 0.3.0\n### Changements incompatibles\n- B.",
        ] {
            assert!(parse(text)[0].needs_someone(version("0.2.0")), "{text}");
        }
        // What an error page looks like.
        assert!(parse("<!doctype html><h1>Not found</h1>").is_empty());
    }

    #[test]
    fn the_changelog_of_this_version_can_be_published() {
        let releases = parse(INSTALLED);
        assert_eq!(releases[0].version.to_string(), env!("CARGO_PKG_VERSION"), "the last version of CHANGELOG.md");
        for Release { version, date, sections } in releases {
            assert!(date.parse::<laravel::time::civil::Date>().is_ok(), "{version}: {date}");
            assert!(!sections.is_empty() && sections.iter().all(|section| !section.items.is_empty()), "{version}");
            for section in sections.iter().filter(|section| section.warning) {
                let known = ["À faire avant", "Changements incompatibles"];
                assert!(known.contains(&section.title.as_str()), "{version}: {}", section.title);
            }
        }
        assert!(INSTALLED.lines().filter(|line| line.starts_with("## ")).all(|line| {
            line == "## Non publié" || line[3..].split(" - ").next().is_some_and(|v| v.parse::<Version>().is_ok())
        }));
    }
}

// SPDX-License-Identifier: AGPL-3.0-only
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// `1.4.2`, and nothing else: it ends up in the name of an image. There is no way to write a trial version, so nobody
/// receives one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAVersion;

impl fmt::Display for NotAVersion {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("expected a version such as 1.4.2")
    }
}

impl std::error::Error for NotAVersion {}

impl FromStr for Version {
    type Err = NotAVersion;

    fn from_str(text: &str) -> Result<Self, NotAVersion> {
        let numbers: Vec<u32> = text.split('.').map_while(|part| part.parse().ok()).collect();
        let &[major, minor, patch] = numbers.as_slice() else { return Err(NotAVersion) };
        let version = Self { major, minor, patch };
        // Neither `+1.2.3`, nor `01.2.3`, nor a fourth part.
        if version.to_string() == text { Ok(version) } else { Err(NotAVersion) }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { major, minor, patch } = self;
        write!(f, "{major}.{minor}.{patch}")
    }
}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.to_string()
    }
}

impl TryFrom<String> for Version {
    type Error = NotAVersion;

    fn try_from(text: String) -> Result<Self, NotAVersion> {
        text.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_versions_exist_and_they_are_in_order() {
        let version = |text: &str| text.parse::<Version>();
        assert!(version("0.9.12").unwrap() < version("0.10.0").unwrap());
        assert!(version("1.0.0").unwrap() > version("0.99.99").unwrap());
        for wrong in ["", "1", "1.2", "1.2.3.4", "v1.2.3", "+1.2.3", "01.2.3", "1.2.3-beta", "1.2.3@sha256:ab", "a.b.c"]
        {
            assert_eq!(version(wrong), Err(NotAVersion), "{wrong}");
        }
    }
}

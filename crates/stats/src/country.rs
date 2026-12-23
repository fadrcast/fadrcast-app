// SPDX-License-Identifier: AGPL-3.0-only
//! Country of a listener, looked up before its address is forgotten.

use fadrcast_core::{Error, Result};
use std::net::IpAddr;
use std::path::Path;

/// A country database in the MMDB format (DB-IP Lite, GeoLite2...).
pub struct Countries(maxminddb::Reader<Vec<u8>>);

impl Countries {
    pub fn open(file: &Path) -> Result<Self> {
        maxminddb::Reader::open_readfile(file)
            .map(Self)
            .map_err(|e| Error::Config(format!("cannot read the country database {}: {e}", file.display())))
    }

    /// Who made it, such as `DBIP-Country-Lite`.
    pub fn source(&self) -> &str {
        &self.0.metadata().database_type
    }

    /// ISO 3166-1 code of the country, such as `FR`.
    pub fn code(&self, ip: IpAddr) -> Option<String> {
        #[derive(serde::Deserialize)]
        struct Record {
            country: Option<Country>,
        }
        #[derive(serde::Deserialize)]
        struct Country {
            iso_code: Option<String>,
        }
        self.0.lookup(ip).ok()?.decode::<Record>().ok()??.country?.iso_code
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_database_is_a_clear_error() {
        let error = Countries::open(Path::new("/nowhere/countries.mmdb")).err().unwrap().to_string();
        assert!(error.contains("cannot read the country database /nowhere/countries.mmdb"), "{error}");
    }

    /// `FADRCAST_COUNTRIES=storage/app/countries.mmdb cargo test -p fadrcast-stats -- --ignored`
    #[test]
    #[ignore = "needs a country database"]
    fn finds_the_country_of_an_address() {
        let file = std::env::var("FADRCAST_COUNTRIES").unwrap();
        let countries = Countries::open(Path::new(&file)).unwrap();
        assert_eq!(countries.code("212.27.48.10".parse().unwrap()).as_deref(), Some("FR"));
        assert_eq!(countries.code("127.0.0.1".parse().unwrap()), None);
    }
}

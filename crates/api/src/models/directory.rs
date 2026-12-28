// SPDX-License-Identifier: AGPL-3.0-only
use fadrcast_engine::Stream;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// Whether a station wants to be in the directories of webradios.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub enum Listing {
    /// Nothing is said: whoever adds the stream to a directory describes it.
    #[default]
    Off,
    /// The stream describes itself.
    Listed,
    /// The stream asks to be taken out.
    Hidden,
}

/// What a station says about itself, and whether its stream tells radio-browser.info in its HTTP headers. Empty
/// fields are not said.
/// <https://www.radio-browser.info/owners>
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "api.ts"))]
pub struct Directory {
    pub listing: Listing,
    pub website: String,
    /// Separated by commas.
    pub genres: String,
    /// ISO 3166-1 code.
    pub country: String,
    /// ISO 639 codes, separated by commas.
    pub languages: String,
}

impl Directory {
    /// `public_url` and `logo`: the addresses of the stream and of the image of the station, when people outside can
    /// reach them.
    pub fn describe(&self, stream: &mut Stream, public_url: Option<String>, logo: Option<String>) {
        let mut header = |name: &str, value: &str| {
            if !value.is_empty() {
                stream.headers.push((name.to_owned(), value.to_owned()));
            }
        };
        match self.listing {
            Listing::Off => return,
            // Without the first one, the second is ignored.
            Listing::Hidden => {
                header("icy-index-metadata", "1");
                header("icy-do-not-index", "1");
                return;
            }
            Listing::Listed => {}
        }
        header("icy-index-metadata", "1");
        header("icy-country-code", &self.country);
        header("icy-language-codes", &self.languages);
        header("icy-logo", &logo.unwrap_or_default());
        header("icy-main-stream-url", &public_url.unwrap_or_default());
        stream.genre.clone_from(&self.genres);
        stream.website.clone_from(&self.website);
    }
}

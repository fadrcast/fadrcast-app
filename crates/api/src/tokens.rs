// SPDX-License-Identifier: AGPL-3.0-only
//! Secrets of the links given to people. The database only has their hash.

use sha2::{Digest, Sha256};

pub fn new_token() -> String {
    laravel::str::random(40)
}

pub fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

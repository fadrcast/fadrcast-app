// SPDX-License-Identifier: AGPL-3.0-only
//! Listener statistics: from connections to audience figures.
//!
//! Everything here is computed in memory from the listenings of a period. Moments are Unix timestamps in
//! seconds, and every period runs from its start, included, to its end, excluded.

pub mod country;
pub mod figures;
pub mod identity;
pub mod listens;
pub mod programming;
pub mod sessions;

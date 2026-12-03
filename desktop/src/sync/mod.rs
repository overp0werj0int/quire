//! Desktop sync wrapper: re-exports the UI-free sync engine from `quire_core::sync` and wires
//! desktop `store::dirs()` plus the `App`-coupled `sync::app` controller.

pub mod app;

use std::path::Path;

pub use quire_core::sync::*;

/// One sync of the folder at `root`, persisting the last-sync base record in Quire's config dir.
pub fn run(r: &Remote, root: &Path, device: &str) -> Result<Outcome, String> {
    let cfg = crate::store::dirs().map(|d| d.config().to_path_buf());
    quire_core::sync::run_in(r, root, device, cfg.as_deref())
}

#[cfg(test)]
mod tests;

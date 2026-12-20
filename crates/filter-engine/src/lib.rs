pub mod basic_engine;
pub mod cosmetic;
pub mod engine;
pub mod lists;
pub mod rules;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::Arc;

use contracts::{AppConfig, ContractError, FilterEngine};

pub use basic_engine::BasicFilterEngine;
pub use engine::{AdblockFilterEngine, ENGINE_NAME};
pub use lists::{CachedListMeta, ListStore, ListUpdater, PeriodicListUpdater};

/// Stable factory signature (frozen integration point for `app-runtime`).
pub fn build_filter_engine(
    config: &AppConfig,
    data_dir: &Path,
) -> Result<Arc<dyn FilterEngine>, ContractError> {
    let engine = AdblockFilterEngine::new(config, data_dir)?;
    Ok(Arc::new(engine))
}

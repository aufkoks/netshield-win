use std::fs;
use std::path::{Path, PathBuf};

use contracts::{ContractError, ProxySnapshot};
use serde::{Deserialize, Serialize};

pub const BACKUP_FILE_NAME: &str = "proxy-backup.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyBackupRecord {
    pub active: bool,
    pub pid: u32,
    pub snapshot: ProxySnapshot,
}

/// Atomarer Speicher für den ursprünglichen Windows-Systemproxy-Zustand (`proxy-backup.json`).
#[derive(Debug, Clone)]
pub struct ProxyBackupStore {
    path: PathBuf,
}

impl ProxyBackupStore {
    pub fn in_dir(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join(BACKUP_FILE_NAME),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn save_active(&self, snapshot: &ProxySnapshot) -> Result<(), ContractError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let record = ProxyBackupRecord {
            active: true,
            pid: std::process::id(),
            snapshot: snapshot.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&record)
            .map_err(|e| ContractError::SystemProxyError(format!("Backup serialisieren: {e}")))?;

        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    pub fn load(&self) -> Result<Option<ProxyBackupRecord>, ContractError> {
        if !self.path.exists() {
            return Ok(None);
        }
        let bytes = fs::read(&self.path)?;
        let record: ProxyBackupRecord = serde_json::from_slice(&bytes)
            .map_err(|e| ContractError::SystemProxyError(format!("Backup lesen: {e}")))?;
        Ok(Some(record))
    }

    pub fn clear(&self) -> Result<(), ContractError> {
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        Ok(())
    }
}

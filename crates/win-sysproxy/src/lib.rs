pub mod backup;
pub mod guard;
pub mod mock;
pub mod registry;

pub use backup::{ProxyBackupRecord, ProxyBackupStore, BACKUP_FILE_NAME};
pub use guard::{install_process_cleanup_handlers, recover_stale_backup, ProxyGuard};
pub use mock::InMemoryProxyManager;
pub use registry::WinInetProxyManager;

#[cfg(test)]
mod tests {
    use super::*;
    use contracts::{LoopbackAddr, ProxySnapshot, SystemProxyManager};
    use std::sync::Arc;
    use uuid::Uuid;

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("netshield-sysproxy-{label}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn guard_restores_previous_snapshot_on_drop() {
        let dir = temp_dir("drop");
        let backup = ProxyBackupStore::in_dir(&dir);
        let initial = ProxySnapshot {
            proxy_enable: Some(0),
            proxy_server: Some("corp.proxy:8080".to_string()),
            proxy_override: Some("*.corp.local".to_string()),
            captured_at: chrono::Utc::now(),
        };
        let mgr = Arc::new(InMemoryProxyManager::new(initial.clone()));

        {
            let _guard = ProxyGuard::activate(
                mgr.clone(),
                backup.clone(),
                LoopbackAddr::new(8888),
                "localhost;127.0.0.1",
                false,
            )
            .unwrap();
            assert_eq!(mgr.current().proxy_enable, Some(1));
            assert_eq!(mgr.current().proxy_server.as_deref(), Some("127.0.0.1:8888"));
            assert!(backup.path().exists());
        }

        assert_eq!(mgr.current().proxy_enable, initial.proxy_enable);
        assert_eq!(mgr.current().proxy_server, initial.proxy_server);
        assert_eq!(mgr.current().proxy_override, initial.proxy_override);
        assert!(!backup.path().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recover_stale_backup_restores_and_deletes_file() {
        let dir = temp_dir("recover");
        let backup = ProxyBackupStore::in_dir(&dir);
        let original = ProxySnapshot {
            proxy_enable: Some(0),
            proxy_server: None,
            proxy_override: Some("<local>".to_string()),
            captured_at: chrono::Utc::now(),
        };
        backup.save_active(&original).unwrap();

        let mgr = InMemoryProxyManager::disabled();
        mgr.enable_proxy(LoopbackAddr::new(9999), "localhost").unwrap();
        assert_eq!(mgr.current().proxy_enable, Some(1));

        let recovered = recover_stale_backup(&mgr, &backup).unwrap();
        assert!(recovered);
        assert_eq!(mgr.current().proxy_enable, Some(0));
        assert_eq!(mgr.current().proxy_server, None);
        assert_eq!(mgr.current().proxy_override.as_deref(), Some("<local>"));
        assert!(!backup.path().exists());

        let recovered_again = recover_stale_backup(&mgr, &backup).unwrap();
        assert!(!recovered_again);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    AppConfig, AppController, AppProfileState, AppSettings, AppStatus, BypassEntry, CaStatus, DomainStats,
    FilterListEntry, ListUpdateReport, TrafficEvent, UserRule,
};
use tauri::{AppHandle, Emitter, State, Wry};

use crate::autostart;
use crate::chrome_bridge::{self, ChromeInstallLaunchResult, ChromeIntegrationStatus};
use crate::state::DesktopState;
use crate::tray::refresh_tray_menu;
use crate::updater::{self, UpdateCheckResult, UpdateInstallResult, UpdaterConfig};

fn emit_and_sync_status(app: &AppHandle<Wry>, status: &AppStatus) {
    refresh_tray_menu(app, status);
    let _ = app.emit("status-changed", status);
}

#[tauri::command]
pub fn get_status(state: State<'_, Arc<DesktopState>>) -> Result<AppStatus, String> {
    Ok(state.controller.status())
}

#[tauri::command]
pub fn get_config(state: State<'_, Arc<DesktopState>>) -> Result<AppConfig, String> {
    Ok(state.controller.config())
}

#[tauri::command]
pub async fn start_protection(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<AppStatus, String> {
    let status = state
        .controller
        .start_protection()
        .await
        .map_err(|e| e.to_string())?;
    emit_and_sync_status(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn stop_protection(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<AppStatus, String> {
    let status = state
        .controller
        .stop_protection()
        .await
        .map_err(|e| e.to_string())?;
    emit_and_sync_status(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn pause_protection(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
    duration_secs: u64,
) -> Result<AppStatus, String> {
    let secs = duration_secs.clamp(5, 86_400);
    let status = state
        .controller
        .pause_for(Duration::from_secs(secs))
        .await
        .map_err(|e| e.to_string())?;
    emit_and_sync_status(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn resume_protection(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<AppStatus, String> {
    let status = state
        .controller
        .resume()
        .await
        .map_err(|e| e.to_string())?;
    emit_and_sync_status(&app, &status);
    Ok(status)
}

#[tauri::command]
pub fn get_recent_events(
    state: State<'_, Arc<DesktopState>>,
    limit: usize,
    domain_filter: Option<String>,
) -> Result<Vec<TrafficEvent>, String> {
    Ok(state
        .controller
        .recent_events(limit.clamp(1, 500), domain_filter.as_deref()))
}

#[tauri::command]
pub fn get_domain_stats(
    state: State<'_, Arc<DesktopState>>,
    domain: String,
) -> Result<DomainStats, String> {
    Ok(state.controller.domain_stats(&domain))
}

#[tauri::command]
pub async fn quick_allow_domain(
    state: State<'_, Arc<DesktopState>>,
    domain: String,
) -> Result<(), String> {
    state
        .controller
        .quick_allow_domain(&domain)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn quick_block_domain(
    state: State<'_, Arc<DesktopState>>,
    domain: String,
) -> Result<(), String> {
    state
        .controller
        .quick_block_domain(&domain)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_domain_rules(
    state: State<'_, Arc<DesktopState>>,
    domain: String,
) -> Result<(), String> {
    state
        .controller
        .remove_domain_rules(&domain)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_domain_cosmetic_disabled(
    state: State<'_, Arc<DesktopState>>,
    domain: String,
    disabled: bool,
) -> Result<(), String> {
    state
        .controller
        .set_domain_cosmetic_disabled(&domain, disabled)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_user_rules(
    state: State<'_, Arc<DesktopState>>,
    rules: Vec<UserRule>,
) -> Result<(), String> {
    state
        .controller
        .set_user_rules(rules)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_bypass_domain(
    state: State<'_, Arc<DesktopState>>,
    domain: String,
) -> Result<(), String> {
    state
        .controller
        .add_bypass_domain(&domain)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_bypass_domain(
    state: State<'_, Arc<DesktopState>>,
    domain: String,
) -> Result<(), String> {
    state
        .controller
        .remove_bypass_domain(&domain)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_bypass_entries(state: State<'_, Arc<DesktopState>>) -> Result<Vec<BypassEntry>, String> {
    Ok(state.controller.list_bypass_entries())
}

#[tauri::command]
pub fn list_app_profiles(
    state: State<'_, Arc<DesktopState>>,
) -> Result<Vec<AppProfileState>, String> {
    Ok(state.controller.list_app_profiles())
}

#[tauri::command]
pub async fn set_app_profile_enabled(
    state: State<'_, Arc<DesktopState>>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    state
        .controller
        .set_app_profile_enabled(&id, enabled)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_custom_list(
    state: State<'_, Arc<DesktopState>>,
    id: String,
) -> Result<(), String> {
    state
        .controller
        .remove_custom_list(&id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_filter_lists(
    state: State<'_, Arc<DesktopState>>,
) -> Result<Vec<FilterListEntry>, String> {
    Ok(state.controller.list_filter_lists())
}

#[tauri::command]
pub async fn toggle_filter_list(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    state
        .controller
        .toggle_filter_list(&id, enabled)
        .await
        .map_err(|e| e.to_string())?;
    let status = state.controller.status();
    emit_and_sync_status(&app, &status);
    Ok(())
}

#[tauri::command]
pub async fn add_custom_list(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
    name: String,
    url: String,
) -> Result<(), String> {
    state
        .controller
        .add_custom_list(&name, &url)
        .await
        .map_err(|e| e.to_string())?;
    let status = state.controller.status();
    emit_and_sync_status(&app, &status);
    Ok(())
}

#[tauri::command]
pub async fn update_filter_lists(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<ListUpdateReport, String> {
    let report = state
        .controller
        .update_filter_lists()
        .await
        .map_err(|e| e.to_string())?;
    let status = state.controller.status();
    emit_and_sync_status(&app, &status);
    Ok(report)
}

#[tauri::command]
pub async fn install_ca(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<CaStatus, String> {
    let ca = state
        .controller
        .install_ca()
        .await
        .map_err(|e| e.to_string())?;
    let status = state.controller.status();
    emit_and_sync_status(&app, &status);
    Ok(ca)
}

#[tauri::command]
pub async fn uninstall_ca(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<CaStatus, String> {
    let ca = state
        .controller
        .uninstall_ca()
        .await
        .map_err(|e| e.to_string())?;
    let status = state.controller.status();
    emit_and_sync_status(&app, &status);
    Ok(ca)
}

#[tauri::command]
pub async fn reset_system_proxy(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<(), String> {
    state
        .controller
        .reset_system_proxy()
        .await
        .map_err(|e| e.to_string())?;
    let status = state.controller.status();
    emit_and_sync_status(&app, &status);
    Ok(())
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
    settings: AppSettings,
) -> Result<AppConfig, String> {
    let autostart_target = settings.auto_start_windows;
    state
        .controller
        .update_settings(settings)
        .await
        .map_err(|e| e.to_string())?;
    let _ = autostart::set_autostart_enabled(autostart_target);
    let status = state.controller.status();
    emit_and_sync_status(&app, &status);
    Ok(state.controller.config())
}

#[tauri::command]
pub fn get_autostart_enabled() -> Result<bool, String> {
    autostart::is_autostart_enabled()
}

#[tauri::command]
pub fn set_autostart_enabled(
    state: State<'_, Arc<DesktopState>>,
    enabled: bool,
) -> Result<bool, String> {
    let applied = autostart::set_autostart_enabled(enabled)?;
    // Konfigurations-Flag synchron halten (best effort)
    let mut settings = state.controller.config().settings;
    settings.auto_start_windows = applied;
    let ctrl = Arc::clone(&state.controller);
    tauri::async_runtime::spawn(async move {
        let _ = ctrl.update_settings(settings).await;
    });
    Ok(applied)
}

#[tauri::command]
pub fn get_chrome_integration_status() -> Result<ChromeIntegrationStatus, String> {
    Ok(chrome_bridge::get_chrome_integration_status())
}

#[tauri::command]
pub fn register_chrome_extension(
    extension_id: Option<String>,
) -> Result<ChromeIntegrationStatus, String> {
    chrome_bridge::register_chrome_extension(extension_id.as_deref())
}

#[tauri::command]
pub fn install_chrome_extension(
    extension_id: Option<String>,
) -> Result<ChromeInstallLaunchResult, String> {
    chrome_bridge::install_chrome_extension(extension_id.as_deref())
}

#[tauri::command]
pub fn get_updater_config() -> Result<UpdaterConfig, String> {
    Ok(updater::get_updater_config())
}

#[tauri::command]
pub fn set_updater_config(config: UpdaterConfig) -> Result<UpdaterConfig, String> {
    updater::set_updater_config(config)
}

#[tauri::command]
pub async fn check_app_update() -> Result<UpdateCheckResult, String> {
    let cfg = updater::get_updater_config();
    updater::check_app_update(&cfg).await
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle<Wry>,
    state: State<'_, Arc<DesktopState>>,
) -> Result<UpdateInstallResult, String> {
    let cfg = updater::get_updater_config();
    let check = updater::check_app_update(&cfg).await?;
    if !check.update_available {
        return Err("Kein neueres Update zum Installieren verfügbar.".to_string());
    }
    let version = check
        .latest_version
        .clone()
        .unwrap_or_else(|| "unbekannt".to_string());

    let (installer_path, sha256_verified) = updater::prepare_verified_installer(&check).await?;

    // Fail-Safe: Proxy & Systemproxy garantiert vor Start des Installers sauber wiederherstellen!
    state.shutdown_once("software_update").await;

    updater::spawn_installer_detached(&installer_path)?;

    let result = UpdateInstallResult {
        installed_version: version.clone(),
        installer_path: installer_path.to_string_lossy().into_owned(),
        sha256_verified,
        message: format!(
            "Installer für v{version} gestartet — NetShieldWin wird jetzt für das Update beendet."
        ),
    };

    // App kurz verzögert sauber beenden, damit die Antwort noch beim Frontend ankommt und die EXE freigegeben wird.
    let exit_app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        exit_app.exit(0);
    });

    Ok(result)
}

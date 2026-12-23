use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::broadcast;

use crate::{
    AppConfig, AppProfileState, AppSettings, AppStatus, BypassEntry, CaStatus, ContractError,
    ControlCommand, ControlPayload, DomainStats, FilterListEntry, ListUpdateReport, TrafficEvent,
    UserRule,
};

#[async_trait]
pub trait AppController: Send + Sync {
    async fn start_protection(&self) -> Result<AppStatus, ContractError>;
    async fn stop_protection(&self) -> Result<AppStatus, ContractError>;
    async fn pause_for(&self, duration: Duration) -> Result<AppStatus, ContractError>;
    async fn resume(&self) -> Result<AppStatus, ContractError>;

    fn status(&self) -> AppStatus;
    fn config(&self) -> AppConfig;
    fn subscribe_events(&self) -> broadcast::Receiver<TrafficEvent>;
    fn recent_events(&self, limit: usize, domain_filter: Option<&str>) -> Vec<TrafficEvent>;
    fn domain_stats(&self, domain: &str) -> DomainStats;

    async fn quick_allow_domain(&self, domain: &str) -> Result<(), ContractError>;
    async fn quick_block_domain(&self, domain: &str) -> Result<(), ContractError>;
    async fn remove_domain_rules(&self, domain: &str) -> Result<(), ContractError>;
    async fn set_domain_cosmetic_disabled(
        &self,
        domain: &str,
        disabled: bool,
    ) -> Result<(), ContractError>;
    async fn set_user_rules(&self, rules: Vec<UserRule>) -> Result<(), ContractError>;

    async fn add_bypass_domain(&self, domain: &str) -> Result<(), ContractError>;
    async fn remove_bypass_domain(&self, domain: &str) -> Result<(), ContractError>;
    fn list_bypass_entries(&self) -> Vec<BypassEntry>;

    fn list_app_profiles(&self) -> Vec<AppProfileState>;
    async fn set_app_profile_enabled(&self, id: &str, enabled: bool) -> Result<(), ContractError>;

    fn list_filter_lists(&self) -> Vec<FilterListEntry>;
    async fn toggle_filter_list(&self, id: &str, enabled: bool) -> Result<(), ContractError>;
    async fn add_custom_list(&self, name: &str, url: &str) -> Result<(), ContractError>;
    async fn remove_custom_list(&self, id: &str) -> Result<(), ContractError>;
    async fn update_filter_lists(&self) -> Result<ListUpdateReport, ContractError>;

    async fn install_ca(&self) -> Result<CaStatus, ContractError>;
    async fn uninstall_ca(&self) -> Result<CaStatus, ContractError>;
    async fn reset_system_proxy(&self) -> Result<(), ContractError>;
    async fn update_settings(&self, settings: AppSettings) -> Result<(), ContractError>;

    async fn handle_control_command(
        &self,
        command: ControlCommand,
    ) -> Result<ControlPayload, ContractError>;

    async fn shutdown(&self) -> Result<(), ContractError>;
}

// Exakte TypeScript-Spiegelung der eingefrorenen Rust-DTOs aus crates/contracts.

export type ProtectionMode =
  | { state: "running" }
  | { state: "paused"; until: string }
  | { state: "stopped" };

export type TrafficDisposition =
  | "allowed"
  | "blocked"
  | "bypassed"
  | "paused_allow"
  | "error";

export interface TrafficEvent {
  id: number;
  timestamp: string;
  method: string;
  host: string;
  url: string;
  is_https: boolean;
  disposition: TrafficDisposition;
  matched_rule: string | null;
  list_id: string | null;
  status_code: number | null;
  cosmetic_applied: boolean;
  /** Dateiname des anfragenden Programms, z. B. `chrome.exe`. */
  process: string | null;
}

export interface ProxyStats {
  total_requests: number;
  blocked_requests: number;
  allowed_requests: number;
  bypassed_connections: number;
  paused_allowed_requests: number;
  error_requests: number;
}

export interface DomainStats {
  domain: string;
  total_requests: number;
  blocked_requests: number;
  allowed_requests: number;
  bypassed_connections: number;
  is_whitelisted: boolean;
  is_blocked_by_user: boolean;
  is_bypassed: boolean;
  cosmetic_disabled: boolean;
}

export interface FilterStats {
  active_rules: number;
  active_lists: number;
  cosmetic_enabled: boolean;
  engine_name: string;
}

export type CaStoreScope = "local_machine_root" | "current_user_root";

export interface CaStatus {
  initialized: boolean;
  installed_in_store: boolean;
  store_scope: CaStoreScope;
  subject: string;
  thumbprint_sha256: string | null;
  cert_path: string | null;
  not_after: string | null;
  requires_uac_for_store_ops: boolean;
}

export interface AppStatus {
  mode: ProtectionMode;
  /** `LoopbackAddr` serialisiert transparent als Port (`u16`) für `127.0.0.1:<port>`. */
  bind_addr: number | null;
  system_proxy_active: boolean;
  cosmetic_filtering_enabled: boolean;
  https_inspection_enabled: boolean;
  recovered_stale_proxy: boolean;
  proxy_stats: ProxyStats;
  filter_stats: FilterStats;
  ca_status: CaStatus;
}

export interface AppSettings {
  proxy_port: number;
  auto_start_windows: boolean;
  manage_system_proxy: boolean;
  cosmetic_filtering_enabled: boolean;
  https_inspection_enabled: boolean;
  browser_only_inspection: boolean;
  ca_store_scope: CaStoreScope;
  list_update_interval_hours: number;
  control_pipe_name: string;
  proxy_override: string;
}

export type UserRuleKind =
  | "allow_domain"
  | "block_domain"
  | "custom_adblock"
  | "disable_cosmetic_domain";

export interface UserRule {
  id: string;
  kind: UserRuleKind;
  value: string;
  enabled: boolean;
  note: string | null;
}

export type FilterListFormat = "adblock" | "hosts" | "auto";

export interface FilterListEntry {
  id: string;
  name: string;
  url: string;
  format: FilterListFormat;
  enabled: boolean;
  builtin: boolean;
  rule_count: number;
  last_updated: string | null;
  etag: string | null;
  last_error: string | null;
}

export type BypassCategory =
  | "banking"
  | "payment"
  | "windows_update"
  | "auth"
  | "gaming_anti_cheat"
  | "app"
  | "user_custom"
  | "auto_pinning_fallback";

export interface BypassEntry {
  pattern: string;
  category: BypassCategory;
  enabled: boolean;
  builtin: boolean;
  note: string | null;
}

export interface AppConfig {
  schema_version: number;
  settings: AppSettings;
  filter_lists: FilterListEntry[];
  user_rules: UserRule[];
  bypass_entries: BypassEntry[];
  disabled_app_profiles: string[];
}

export interface AppProfileState {
  id: string;
  name: string;
  category: string;
  domains: string[];
  processes: string[];
  direct: string[];
  enabled: boolean;
}

export interface ListUpdateItem {
  id: string;
  name: string;
  updated: boolean;
  not_modified: boolean;
  rule_count: number;
  error: string | null;
}

export interface ListUpdateReport {
  items: ListUpdateItem[];
  total_active_rules: number;
}

export const DEFAULT_CHROME_EXTENSION_ID = "fkhmbdcapnjahcnmigkbljfconapjbeb";

export interface ChromeIntegrationStatus {
  registered: boolean;
  registered_browsers: string[];
  manifest_path: string | null;
  host_binary_path: string | null;
  helper_script_path: string | null;
  extension_dir_path: string | null;
  extension_id: string | null;
  default_extension_id: string;
  message: string;
}

export interface ChromeInstallLaunchResult {
  extension_id: string;
  extension_dir_path: string | null;
  explorer_opened: boolean;
  chrome_opened: boolean;
  status: ChromeIntegrationStatus;
  message: string;
}

export type UpdateSourceKind = "github_release" | "local_dir";

export interface UpdaterConfig {
  source_kind: UpdateSourceKind;
  remote_url: string;
  local_dir: string;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string | null;
  update_available: boolean;
  source_configured: boolean;
  source_kind: UpdateSourceKind;
  asset_name: string | null;
  asset_url_or_path: string | null;
  is_local_file: boolean;
  expected_sha256: string | null;
  release_notes: string | null;
  message: string;
}

export interface UpdateInstallResult {
  installed_version: string;
  installer_path: string;
  sha256_verified: boolean;
  message: string;
}

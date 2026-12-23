import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppConfig,
  AppProfileState,
  AppSettings,
  AppStatus,
  BypassEntry,
  CaStatus,
  ChromeInstallLaunchResult,
  ChromeIntegrationStatus,
  ListUpdateReport,
  TrafficEvent,
  UpdateCheckResult,
  UpdateInstallResult,
  UpdaterConfig,
  UserRule,
} from "@/types/contracts";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/** Ruft die Desktop-App auf; im normalen Browser antwortet das Vorschau-Backend. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauriRuntime()) return invoke<T>(command, args);
  const { callMock } = await import("./mockBackend");
  return callMock(command, args) as Promise<T>;
}

async function subscribe<T>(event: string, callback: (payload: T) => void): Promise<() => void> {
  if (isTauriRuntime()) return listen<T>(event, (e) => callback(e.payload));
  const { subscribeMock } = await import("./mockBackend");
  return subscribeMock(event, callback);
}

export const desktopApi = {
  getStatus: () => call<AppStatus>("get_status"),
  getConfig: () => call<AppConfig>("get_config"),
  startProtection: () => call<AppStatus>("start_protection"),
  stopProtection: () => call<AppStatus>("stop_protection"),
  pauseProtection: (durationSecs: number) => call<AppStatus>("pause_protection", { durationSecs }),
  resumeProtection: () => call<AppStatus>("resume_protection"),

  getRecentEvents: (limit: number) =>
    call<TrafficEvent[]>("get_recent_events", { limit, domainFilter: null }),

  allowDomain: (domain: string) => call<void>("quick_allow_domain", { domain }),
  blockDomain: (domain: string) => call<void>("quick_block_domain", { domain }),
  setUserRules: (rules: UserRule[]) => call<void>("set_user_rules", { rules }),
  listBypassEntries: () => call<BypassEntry[]>("list_bypass_entries"),
  addBypassDomain: (domain: string) => call<void>("add_bypass_domain", { domain }),
  removeBypassDomain: (domain: string) => call<void>("remove_bypass_domain", { domain }),

  listAppProfiles: () => call<AppProfileState[]>("list_app_profiles"),
  setAppProfileEnabled: (id: string, enabled: boolean) =>
    call<void>("set_app_profile_enabled", { id, enabled }),

  toggleFilterList: (id: string, enabled: boolean) =>
    call<void>("toggle_filter_list", { id, enabled }),
  addCustomList: (name: string, url: string) => call<void>("add_custom_list", { name, url }),
  removeCustomList: (id: string) => call<void>("remove_custom_list", { id }),
  updateFilterLists: () => call<ListUpdateReport>("update_filter_lists"),

  installCa: () => call<CaStatus>("install_ca"),
  uninstallCa: () => call<CaStatus>("uninstall_ca"),
  resetSystemProxy: () => call<void>("reset_system_proxy"),
  updateSettings: (settings: AppSettings) => call<AppConfig>("update_settings", { settings }),
  getAutostartEnabled: () => call<boolean>("get_autostart_enabled"),
  setAutostartEnabled: (enabled: boolean) => call<boolean>("set_autostart_enabled", { enabled }),

  getChromeStatus: () => call<ChromeIntegrationStatus>("get_chrome_integration_status"),
  installChromeExtension: () =>
    call<ChromeInstallLaunchResult>("install_chrome_extension", { extensionId: null }),
  registerChromeExtension: (extensionId: string) =>
    call<ChromeIntegrationStatus>("register_chrome_extension", {
      extensionId: extensionId.trim() || null,
    }),

  getUpdaterConfig: () => call<UpdaterConfig>("get_updater_config"),
  setUpdaterConfig: (config: UpdaterConfig) => call<UpdaterConfig>("set_updater_config", { config }),
  checkAppUpdate: () => call<UpdateCheckResult>("check_app_update"),
  installAppUpdate: () => call<UpdateInstallResult>("install_app_update"),

  onTrafficEvent: (cb: (event: TrafficEvent) => void) => subscribe("traffic-event", cb),
  onStatusChanged: (cb: (status: AppStatus) => void) => subscribe("status-changed", cb),
  onListsUpdated: (cb: (report: ListUpdateReport) => void) => subscribe("filter-lists-updated", cb),
};

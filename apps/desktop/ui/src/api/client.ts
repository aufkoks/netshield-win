import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppConfig,
  AppSettings,
  AppStatus,
  BypassEntry,
  CaStatus,
  ChromeInstallLaunchResult,
  ChromeIntegrationStatus,
  DomainStats,
  FilterListEntry,
  ListUpdateReport,
  TrafficEvent,
  UpdateCheckResult,
  UpdateInstallResult,
  UpdaterConfig,
  UserRule,
} from "../types/contracts";
import { mockBackend } from "./mockBackend";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export const desktopApi = {
  getStatus: (): Promise<AppStatus> =>
    isTauriRuntime() ? invoke<AppStatus>("get_status") : mockBackend.getStatus(),

  getConfig: (): Promise<AppConfig> =>
    isTauriRuntime() ? invoke<AppConfig>("get_config") : mockBackend.getConfig(),

  startProtection: (): Promise<AppStatus> =>
    isTauriRuntime() ? invoke<AppStatus>("start_protection") : mockBackend.startProtection(),

  stopProtection: (): Promise<AppStatus> =>
    isTauriRuntime() ? invoke<AppStatus>("stop_protection") : mockBackend.stopProtection(),

  pauseProtection: (durationSecs: number): Promise<AppStatus> =>
    isTauriRuntime()
      ? invoke<AppStatus>("pause_protection", { durationSecs })
      : mockBackend.pauseProtection(durationSecs),

  resumeProtection: (): Promise<AppStatus> =>
    isTauriRuntime() ? invoke<AppStatus>("resume_protection") : mockBackend.resumeProtection(),

  getRecentEvents: (limit: number, domainFilter?: string | null): Promise<TrafficEvent[]> =>
    isTauriRuntime()
      ? invoke<TrafficEvent[]>("get_recent_events", {
          limit,
          domainFilter: domainFilter ?? null,
        })
      : mockBackend.getRecentEvents(limit, domainFilter),

  getDomainStats: (domain: string): Promise<DomainStats> =>
    isTauriRuntime()
      ? invoke<DomainStats>("get_domain_stats", { domain })
      : mockBackend.getDomainStats(domain),

  quickAllowDomain: (domain: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("quick_allow_domain", { domain })
      : mockBackend.quickAllowDomain(domain),

  quickBlockDomain: (domain: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("quick_block_domain", { domain })
      : mockBackend.quickBlockDomain(domain),

  removeDomainRules: (domain: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("remove_domain_rules", { domain })
      : mockBackend.removeDomainRules(domain),

  setDomainCosmeticDisabled: (domain: string, disabled: boolean): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("set_domain_cosmetic_disabled", { domain, disabled })
      : mockBackend.setDomainCosmeticDisabled(domain, disabled),

  setUserRules: (rules: UserRule[]): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("set_user_rules", { rules })
      : mockBackend.setUserRules(rules),

  addBypassDomain: (domain: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("add_bypass_domain", { domain })
      : mockBackend.addBypassDomain(domain),

  removeBypassDomain: (domain: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("remove_bypass_domain", { domain })
      : mockBackend.removeBypassDomain(domain),

  listBypassEntries: (): Promise<BypassEntry[]> =>
    isTauriRuntime()
      ? invoke<BypassEntry[]>("list_bypass_entries")
      : mockBackend.listBypassEntries(),

  listFilterLists: (): Promise<FilterListEntry[]> =>
    isTauriRuntime()
      ? invoke<FilterListEntry[]>("list_filter_lists")
      : mockBackend.listFilterLists(),

  toggleFilterList: (id: string, enabled: boolean): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("toggle_filter_list", { id, enabled })
      : mockBackend.toggleFilterList(id, enabled),

  addCustomList: (name: string, url: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("add_custom_list", { name, url })
      : mockBackend.addCustomList(name, url),

  updateFilterLists: (): Promise<ListUpdateReport> =>
    isTauriRuntime()
      ? invoke<ListUpdateReport>("update_filter_lists")
      : mockBackend.updateFilterLists(),

  installCa: (): Promise<CaStatus> =>
    isTauriRuntime() ? invoke<CaStatus>("install_ca") : mockBackend.installCa(),

  uninstallCa: (): Promise<CaStatus> =>
    isTauriRuntime() ? invoke<CaStatus>("uninstall_ca") : mockBackend.uninstallCa(),

  resetSystemProxy: (): Promise<void> =>
    isTauriRuntime() ? invoke<void>("reset_system_proxy") : mockBackend.resetSystemProxy(),

  updateSettings: (settings: AppSettings): Promise<AppConfig> =>
    isTauriRuntime()
      ? invoke<AppConfig>("update_settings", { settings })
      : mockBackend.updateSettings(settings),

  getAutostartEnabled: (): Promise<boolean> =>
    isTauriRuntime()
      ? invoke<boolean>("get_autostart_enabled")
      : mockBackend.getAutostartEnabled(),

  setAutostartEnabled: (enabled: boolean): Promise<boolean> =>
    isTauriRuntime()
      ? invoke<boolean>("set_autostart_enabled", { enabled })
      : mockBackend.setAutostartEnabled(enabled),

  getChromeIntegrationStatus: (): Promise<ChromeIntegrationStatus> =>
    isTauriRuntime()
      ? invoke<ChromeIntegrationStatus>("get_chrome_integration_status")
      : mockBackend.getChromeIntegrationStatus(),

  registerChromeExtension: (extensionId?: string | null): Promise<ChromeIntegrationStatus> =>
    isTauriRuntime()
      ? invoke<ChromeIntegrationStatus>("register_chrome_extension", {
          extensionId: extensionId?.trim() || null,
        })
      : mockBackend.registerChromeExtension(extensionId),

  installChromeExtension: (extensionId?: string | null): Promise<ChromeInstallLaunchResult> =>
    isTauriRuntime()
      ? invoke<ChromeInstallLaunchResult>("install_chrome_extension", {
          extensionId: extensionId?.trim() || null,
        })
      : mockBackend.installChromeExtension(extensionId),

  getUpdaterConfig: (): Promise<UpdaterConfig> =>
    isTauriRuntime()
      ? invoke<UpdaterConfig>("get_updater_config")
      : mockBackend.getUpdaterConfig(),

  setUpdaterConfig: (config: UpdaterConfig): Promise<UpdaterConfig> =>
    isTauriRuntime()
      ? invoke<UpdaterConfig>("set_updater_config", { config })
      : mockBackend.setUpdaterConfig(config),

  checkAppUpdate: (): Promise<UpdateCheckResult> =>
    isTauriRuntime()
      ? invoke<UpdateCheckResult>("check_app_update")
      : mockBackend.checkAppUpdate(),

  installAppUpdate: (): Promise<UpdateInstallResult> =>
    isTauriRuntime()
      ? invoke<UpdateInstallResult>("install_app_update")
      : mockBackend.installAppUpdate(),

  onTrafficEvent: async (callback: (event: TrafficEvent) => void): Promise<() => void> => {
    if (isTauriRuntime()) {
      const unlisten = await listen<TrafficEvent>("traffic-event", (e) => {
        callback(e.payload);
      });
      return unlisten;
    }
    return mockBackend.subscribeEvents(callback);
  },

  onStatusChanged: async (callback: (status: AppStatus) => void): Promise<() => void> => {
    if (isTauriRuntime()) {
      const unlisten = await listen<AppStatus>("status-changed", (e) => {
        callback(e.payload);
      });
      return unlisten;
    }
    return mockBackend.subscribeStatus(callback);
  },

  onListsUpdated: async (callback: (report: ListUpdateReport) => void): Promise<() => void> => {
    if (isTauriRuntime()) {
      const unlisten = await listen<ListUpdateReport>("filter-lists-updated", (e) => {
        callback(e.payload);
      });
      return unlisten;
    }
    return () => {};
  },
};

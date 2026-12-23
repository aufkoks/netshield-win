import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AppConfig,
  AppProfile,
  AppSettings,
  AppStatus,
  BypassEntry,
  CaStatus,
  BrowserStatus,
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

/** Fensterknöpfe der eigenen Titelleiste; im Browser ohne Wirkung. */
export const appWindow = {
  minimize: () => withWindow((w) => w.minimize()),
  toggleMaximize: () => withWindow((w) => w.toggleMaximize()),
  /** Blendet das Fenster aus, der Schutz läuft neben der Uhr weiter. */
  close: () => withWindow((w) => w.close()),
  /** Meldet sofort und nach jeder Größenänderung, ob das Fenster maximiert ist. */
  onMaximizedChange(callback: (maximized: boolean) => void): () => void {
    if (!isTauriRuntime()) return () => {};
    const w = getCurrentWindow();
    const report = () => void w.isMaximized().then(callback);
    report();
    const stop = w.onResized(report);
    return () => void stop.then((off) => off());
  },
};

function withWindow(action: (w: ReturnType<typeof getCurrentWindow>) => Promise<void>): void {
  if (isTauriRuntime()) void action(getCurrentWindow());
}

export const desktopApi = {
  /** Sprache des Tray-Menüs */
  setLanguage: (language: string) => call<void>("set_language", { language }),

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

  listAppProfiles: () => call<AppProfile[]>("list_app_profiles"),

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

  listBrowsers: () => call<BrowserStatus[]>("list_browsers"),
  /** Meldet Nopane beim Browser an und öffnet ihn samt Erweiterungsordner. */
  installExtension: (browser: string) => call<void>("install_extension", { browser }),
  getUpdaterConfig: () => call<UpdaterConfig>("get_updater_config"),
  setUpdaterConfig: (config: UpdaterConfig) => call<UpdaterConfig>("set_updater_config", { config }),
  checkAppUpdate: () => call<UpdateCheckResult>("check_app_update"),
  installAppUpdate: () => call<UpdateInstallResult>("install_app_update"),

  onTrafficEvent: (cb: (event: TrafficEvent) => void) => subscribe("traffic-event", cb),
  onStatusChanged: (cb: (status: AppStatus) => void) => subscribe("status-changed", cb),
  onListsUpdated: (cb: (report: ListUpdateReport) => void) => subscribe("filter-lists-updated", cb),
};

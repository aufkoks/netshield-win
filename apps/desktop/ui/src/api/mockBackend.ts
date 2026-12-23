// Vorschau-Backend: läuft nur im normalen Browser, nie in der installierten App.
import catalog from "../../../../../crates/contracts/data/app_profiles.json";
import {
  DEFAULT_CHROME_EXTENSION_ID,
  type AppConfig,
  type AppProfileState,
  type AppSettings,
  type AppStatus,
  type BypassEntry,
  type ChromeIntegrationStatus,
  type FilterListEntry,
  type TrafficDisposition,
  type TrafficEvent,
  type UpdaterConfig,
  type UserRule,
} from "@/types/contracts";

type Args = Record<string, any>;

const LISTS: [string, string, string, string, number][] = [
  ["easylist", "EasyList", "https://easylist.to/easylist/easylist.txt", "adblock", 68420],
  ["easyprivacy", "EasyPrivacy", "https://easylist.to/easylist/easyprivacy.txt", "adblock", 42180],
  ["easylist-germany", "EasyList Germany", "https://easylist.to/easylistgermany/easylistgermany.txt", "adblock", 9340],
  ["hagezi-light", "HaGeZi Multi Light", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/hosts/light.txt", "hosts", 0],
  ["oisd-big", "OISD Big", "https://big.oisd.nl/", "auto", 0],
  ["ublock-filters", "uBlock Origin – Filters", "https://ublockorigin.github.io/uAssetsCDN/filters/filters.min.txt", "adblock", 0],
  ["ublock-privacy", "uBlock Origin – Privacy", "https://ublockorigin.github.io/uAssetsCDN/filters/privacy.min.txt", "adblock", 0],
  ["ublock-badware", "uBlock Origin – Badware Risks", "https://ublockorigin.github.io/uAssetsCDN/filters/badware.min.txt", "adblock", 0],
  ["ublock-annoyances", "uBlock Origin – Annoyances (Cookies & Popups)", "https://ublockorigin.github.io/uAssetsCDN/filters/annoyances.min.txt", "adblock", 0],
  ["adguard-base", "AdGuard Base Filter", "https://filters.adtidy.org/extension/ublock/filters/2.txt", "adblock", 0],
  ["adguard-tracking", "AdGuard Tracking Protection", "https://filters.adtidy.org/extension/ublock/filters/3.txt", "adblock", 0],
  ["adguard-annoyances", "AdGuard Annoyances (Cookies & Overlays)", "https://filters.adtidy.org/extension/ublock/filters/14.txt", "adblock", 0],
  ["adguard-german", "AdGuard German Filter", "https://filters.adtidy.org/extension/ublock/filters/6.txt", "adblock", 0],
  ["easylist-cookie", "EasyList Cookie Notices (Fanboy)", "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt", "adblock", 0],
  ["fanboy-annoyance", "Fanboy's Annoyance List", "https://easylist.to/easylist/fanboy-annoyance.txt", "adblock", 0],
  ["peter-lowe", "Peter Lowe's Ad & Tracking List", "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext", "adblock", 0],
  ["hagezi-pro", "HaGeZi Multi PRO (Adblock)", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/pro.txt", "adblock", 0],
  ["hagezi-ultimate", "HaGeZi Multi ULTIMATE (Aggressiv)", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/ultimate.txt", "adblock", 0],
  ["hagezi-tif", "HaGeZi Threat Intelligence (Malware/Phishing)", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/tif.txt", "adblock", 0],
  ["stevenblack-hosts", "StevenBlack Unified Hosts (Adware + Malware)", "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts", "hosts", 0],
];

/** Programm, Host, Pfad, Ergebnis, Grund, Liste */
const SAMPLES: [string, string, string, TrafficDisposition, string | null, string | null][] = [
  ["chrome.exe", "googleads.g.doubleclick.net", "/pagead/ads", "blocked", "||doubleclick.net^", "easylist"],
  ["chrome.exe", "pagead2.googlesyndication.com", "/pagead/js/adsbygoogle.js", "blocked", "||googlesyndication.com^", "easylist"],
  ["chrome.exe", "www.spiegel.de", "/politik/", "allowed", null, null],
  ["chrome.exe", "www.heise.de", "/newsticker/", "allowed", null, null],
  ["chrome.exe", "www.google-analytics.com", "/g/collect", "blocked", "||google-analytics.com^", "easyprivacy"],
  ["chrome.exe", "static.twitchcdn.net", "/assets/player.js", "allowed", null, null],
  ["chatterino.exe", "irc.chat.twitch.tv", "/", "bypassed", "app:Twitch", null],
  ["bsglauncher.exe", "launcher.escapefromtarkov.com", "/", "bypassed", "app:Escape from Tarkov", null],
  ["discord.exe", "gateway.discord.gg", "/", "bypassed", "app:Discord", null],
  ["firefox.exe", "www.sparkasse.de", "/", "bypassed", "bypass_rule:sparkasse.de", null],
  ["firefox.exe", "script.ioam.de", "/iam.js", "blocked", "||ioam.de^", "easylist-germany"],
  ["firefox.exe", "de.wikipedia.org", "/wiki/Netz", "allowed", null, null],
  ["wetterwidget.exe", "ads.example-werbung.net", "/", "blocked", "||example-werbung.net^", "easylist"],
  ["wetterwidget.exe", "api.example-wetter.de", "/", "allowed", "not_a_browser", null],
];

const DEFAULTS: AppSettings = {
  proxy_port: 8888,
  manage_system_proxy: true,
  auto_start_windows: false,
  cosmetic_filtering_enabled: true,
  https_inspection_enabled: true,
  browser_only_inspection: true,
  ca_store_scope: "local_machine_root",
  list_update_interval_hours: 24,
  control_pipe_name: "\\\\.\\pipe\\NetShieldWin-Control",
  proxy_override: "",
};

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const trafficListeners = new Set<(ev: TrafficEvent) => void>();
const statusListeners = new Set<(status: AppStatus) => void>();

const config: AppConfig = {
  schema_version: 6,
  settings: DEFAULTS,
  filter_lists: LISTS.map(([id, name, url, format, rules]) => ({
    id,
    name,
    url,
    format: format as FilterListEntry["format"],
    enabled: rules > 0,
    builtin: true,
    rule_count: rules,
    last_updated: rules > 0 ? new Date(Date.now() - 3 * 3600_000).toISOString() : null,
    etag: null,
    last_error: null,
  })),
  user_rules: [
    { id: "r1", kind: "allow_domain", value: "heise.de", enabled: true, note: null },
    { id: "r2", kind: "block_domain", value: "telemetrie.example.com", enabled: true, note: null },
  ],
  bypass_entries: [],
  disabled_app_profiles: [],
};

const status: AppStatus = {
  mode: { state: "running" },
  bind_addr: 8888,
  system_proxy_active: true,
  cosmetic_filtering_enabled: true,
  https_inspection_enabled: true,
  recovered_stale_proxy: false,
  proxy_stats: {
    total_requests: 0,
    blocked_requests: 0,
    allowed_requests: 0,
    bypassed_connections: 0,
    paused_allowed_requests: 0,
    error_requests: 0,
  },
  filter_stats: { active_rules: 0, active_lists: 0, cosmetic_enabled: true, engine_name: "Vorschau" },
  ca_status: {
    initialized: true,
    installed_in_store: false,
    store_scope: "local_machine_root",
    subject: "CN=NetShieldWin Local Root CA",
    thumbprint_sha256: "A7:3F:9C:12:E4:80:5B:19",
    cert_path: "C:\\Users\\Demo\\AppData\\Local\\NetShieldWin\\ca\\netshield-root-ca.cer",
    not_after: null,
    requires_uac_for_store_ops: true,
  },
};

let chrome: ChromeIntegrationStatus = {
  registered: false,
  registered_browsers: [],
  manifest_path: null,
  host_binary_path: null,
  helper_script_path: null,
  extension_dir_path: "C:\\Programme\\NetShieldWin\\chrome-extension",
  extension_id: null,
  default_extension_id: DEFAULT_CHROME_EXTENSION_ID,
  message: "",
};
let updater: UpdaterConfig = { source_kind: "github_release", remote_url: "", local_dir: "" };
let events: TrafficEvent[] = [];
let nextId = 1;
let pauseTimer: ReturnType<typeof setTimeout> | undefined;

function record(at: number): TrafficEvent {
  const [process, host, path, wanted, rule, list] =
    SAMPLES[Math.floor(Math.random() * SAMPLES.length)];
  const paused = status.mode.state === "paused";
  const disposition = paused && wanted !== "bypassed" ? "paused_allow" : wanted;
  const ev: TrafficEvent = {
    id: nextId++,
    timestamp: new Date(at).toISOString(),
    method: disposition === "bypassed" ? "CONNECT" : "GET",
    host,
    url: `https://${host}${path}`,
    is_https: true,
    disposition,
    matched_rule: paused ? null : rule,
    list_id: paused ? null : list,
    status_code: disposition === "blocked" ? 403 : 200,
    cosmetic_applied: false,
    process,
  };
  events = [...events, ev].slice(-1000);
  const s = status.proxy_stats;
  s.total_requests++;
  if (disposition === "blocked") s.blocked_requests++;
  else if (disposition === "bypassed") s.bypassed_connections++;
  else if (disposition === "paused_allow") s.paused_allowed_requests++;
  else s.allowed_requests++;
  return ev;
}

function changed(): AppStatus {
  const active = config.filter_lists.filter((l) => l.enabled);
  status.filter_stats.active_lists = active.length;
  status.filter_stats.active_rules = active.reduce((sum, l) => sum + l.rule_count, 0);
  statusListeners.forEach((fn) => fn(structuredClone(status)));
  return status;
}

for (let i = 420; i > 0; i--) record(Date.now() - i * 4000 - Math.random() * 3000);
changed();
if (typeof window !== "undefined") {
  setInterval(() => {
    if (status.mode.state === "stopped") return;
    const ev = record(Date.now());
    trafficListeners.forEach((fn) => fn(ev));
  }, 700);
}

function bypassEntries(): BypassEntry[] {
  const own = new Set(config.bypass_entries.map((e) => e.pattern));
  const builtin = catalog.profiles
    .filter((p) => !config.disabled_app_profiles.includes(p.id))
    .flatMap((p) =>
      p.domains
        .filter((d) => !own.has(d))
        .map((pattern): BypassEntry => ({
          pattern,
          category: "app",
          enabled: true,
          builtin: true,
          note: p.name,
        }))
    );
  return [...config.bypass_entries, ...builtin];
}

function setDomainRule(domain: string, kind: UserRule["kind"]) {
  config.user_rules = config.user_rules.filter((r) => r.value !== domain);
  config.user_rules.push({ id: crypto.randomUUID(), kind, value: domain, enabled: true, note: null });
}

const isCatalogDomain = (d: string) => catalog.profiles.some((p) => p.domains.includes(d));

const commands: Record<string, (a: Args) => unknown> = {
  get_status: () => status,
  get_config: () => config,
  start_protection: () => {
    clearTimeout(pauseTimer);
    status.mode = { state: "running" };
    status.bind_addr = config.settings.proxy_port;
    status.system_proxy_active = true;
    return changed();
  },
  stop_protection: () => {
    clearTimeout(pauseTimer);
    status.mode = { state: "stopped" };
    status.bind_addr = null;
    status.system_proxy_active = false;
    return changed();
  },
  pause_protection: ({ durationSecs }) => {
    clearTimeout(pauseTimer);
    status.mode = {
      state: "paused",
      until: new Date(Date.now() + durationSecs * 1000).toISOString(),
    };
    pauseTimer = setTimeout(() => commands.resume_protection({}), durationSecs * 1000);
    return changed();
  },
  resume_protection: () => {
    clearTimeout(pauseTimer);
    status.mode = { state: "running" };
    return changed();
  },
  get_recent_events: ({ limit }) => events.slice(-limit).reverse(),
  quick_allow_domain: ({ domain }) => setDomainRule(domain, "allow_domain"),
  quick_block_domain: ({ domain }) => setDomainRule(domain, "block_domain"),
  set_user_rules: ({ rules }) => {
    config.user_rules = rules;
  },
  add_bypass_domain: ({ domain }) => {
    config.bypass_entries = config.bypass_entries.filter((e) => e.pattern !== domain);
    if (!isCatalogDomain(domain)) {
      config.bypass_entries.push({
        pattern: domain,
        category: "user_custom",
        enabled: true,
        builtin: false,
        note: null,
      });
    }
  },
  remove_bypass_domain: ({ domain }) => {
    config.bypass_entries = config.bypass_entries.filter((e) => e.pattern !== domain);
    if (isCatalogDomain(domain)) {
      config.bypass_entries.push({
        pattern: domain,
        category: "user_custom",
        enabled: false,
        builtin: true,
        note: null,
      });
    }
  },
  list_bypass_entries: bypassEntries,
  list_app_profiles: () =>
    catalog.profiles.map(
      (p): AppProfileState => ({ ...p, enabled: !config.disabled_app_profiles.includes(p.id) })
    ),
  set_app_profile_enabled: ({ id, enabled }) => {
    config.disabled_app_profiles = config.disabled_app_profiles.filter((p) => p !== id);
    if (!enabled) config.disabled_app_profiles.push(id);
  },
  toggle_filter_list: async ({ id, enabled }) => {
    await wait(400);
    const list = config.filter_lists.find((l) => l.id === id)!;
    list.enabled = enabled;
    if (enabled && !list.rule_count) {
      list.rule_count = 14850;
      list.last_updated = new Date().toISOString();
    }
    changed();
  },
  add_custom_list: async ({ name, url }) => {
    await wait(400);
    config.filter_lists.push({
      id: `custom-${Date.now()}`,
      name,
      url,
      format: "auto",
      enabled: true,
      builtin: false,
      rule_count: 0,
      last_updated: null,
      etag: null,
      last_error: "Server nicht erreichbar",
    });
    changed();
  },
  remove_custom_list: ({ id }) => {
    config.filter_lists = config.filter_lists.filter((l) => l.id !== id);
    changed();
  },
  update_filter_lists: async () => {
    await wait(900);
    config.filter_lists
      .filter((l) => l.enabled)
      .forEach((l) => (l.last_updated = new Date().toISOString()));
    return { items: [], total_active_rules: changed().filter_stats.active_rules };
  },
  install_ca: async () => {
    await wait(600);
    status.ca_status.installed_in_store = true;
    changed();
    return status.ca_status;
  },
  uninstall_ca: () => {
    status.ca_status.installed_in_store = false;
    changed();
    return status.ca_status;
  },
  reset_system_proxy: () => void commands.stop_protection({}),
  update_settings: ({ settings }) => {
    config.settings = settings;
    status.https_inspection_enabled = settings.https_inspection_enabled;
    status.cosmetic_filtering_enabled = settings.cosmetic_filtering_enabled;
    changed();
    return config;
  },
  get_autostart_enabled: () => config.settings.auto_start_windows,
  set_autostart_enabled: ({ enabled }) => (config.settings.auto_start_windows = enabled),
  get_chrome_integration_status: () => chrome,
  install_chrome_extension: async () => {
    await wait(400);
    chrome = { ...chrome, registered: true, registered_browsers: ["Google Chrome", "Microsoft Edge"] };
    return {
      extension_id: DEFAULT_CHROME_EXTENSION_ID,
      extension_dir_path: chrome.extension_dir_path,
      explorer_opened: true,
      chrome_opened: true,
      status: chrome,
      message: "",
    };
  },
  register_chrome_extension: () => (chrome = { ...chrome, registered: true }),
  get_updater_config: () => updater,
  set_updater_config: (a) => (updater = a.config),
  check_app_update: async () => {
    await wait(500);
    const version = process.env.NEXT_PUBLIC_APP_VERSION!;
    return {
      current_version: version,
      latest_version: version,
      update_available: false,
      source_configured: true,
      source_kind: updater.source_kind,
      asset_name: null,
      asset_url_or_path: null,
      is_local_file: false,
      expected_sha256: null,
      release_notes: null,
      message: "NetShieldWin ist auf dem neuesten Stand.",
    };
  },
  install_app_update: () => {
    throw new Error("In der Vorschau nicht verfügbar");
  },
};

export async function callMock(command: string, args: Args = {}): Promise<unknown> {
  return structuredClone(await commands[command](structuredClone(args)));
}

export function subscribeMock(event: string, callback: (payload: any) => void): () => void {
  const target: Set<(payload: any) => void> | null =
    event === "traffic-event"
      ? trafficListeners
      : event === "status-changed"
        ? statusListeners
        : null;
  target?.add(callback);
  return () => void target?.delete(callback);
}

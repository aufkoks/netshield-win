import {
  DEFAULT_CHROME_EXTENSION_ID,
  type AppConfig,
  type AppSettings,
  type AppStatus,
  type BypassEntry,
  type CaStatus,
  type ChromeInstallLaunchResult,
  type ChromeIntegrationStatus,
  type DomainStats,
  type FilterListEntry,
  type ListUpdateReport,
  type TrafficDisposition,
  type TrafficEvent,
  type UpdateCheckResult,
  type UpdateInstallResult,
  type UpdaterConfig,
  type UserRule,
} from "../types/contracts";

type EventListener = (event: TrafficEvent) => void;
type StatusListener = (status: AppStatus) => void;

const SAMPLE_TRAFFIC: Array<{
  host: string;
  path: string;
  disposition: TrafficDisposition;
  rule: string | null;
  listId: string | null;
  https: boolean;
  cosmetic?: boolean;
}> = [
  {
    host: "doubleclick.net",
    path: "/pagead/ads?client=ca-pub-9182",
    disposition: "blocked",
    rule: "||doubleclick.net^",
    listId: "easylist",
    https: true,
  },
  {
    host: "pagead2.googlesyndication.com",
    path: "/pagead/js/adsbygoogle.js",
    disposition: "blocked",
    rule: "||googlesyndication.com^",
    listId: "easylist",
    https: true,
  },
  {
    host: "www.spiegel.de",
    path: "/politik/deutschland/",
    disposition: "allowed",
    rule: null,
    listId: null,
    https: true,
    cosmetic: true,
  },
  {
    host: "analytics.google.com",
    path: "/g/collect?v=2&tid=G-XXXX",
    disposition: "blocked",
    rule: "||analytics.google.com^",
    listId: "easyprivacy",
    https: true,
  },
  {
    host: "www.sparkasse.de",
    path: "/banking/login",
    disposition: "bypassed",
    rule: "bypass:*.sparkasse.de",
    listId: null,
    https: true,
  },
  {
    host: "adservice.google.de",
    path: "/adsid/integrator.js",
    disposition: "blocked",
    rule: "||adservice.google.de^",
    listId: "easylist-germany",
    https: true,
  },
  {
    host: "www.heise.de",
    path: "/newsticker/",
    disposition: "allowed",
    rule: null,
    listId: null,
    https: true,
    cosmetic: true,
  },
  {
    host: "connect.facebook.net",
    path: "/de_DE/fbevents.js",
    disposition: "blocked",
    rule: "||connect.facebook.net^",
    listId: "easyprivacy",
    https: true,
  },
  {
    host: "www.paypal.com",
    path: "/checkoutnow",
    disposition: "bypassed",
    rule: "bypass:*.paypal.com",
    listId: null,
    https: true,
  },
  {
    host: "cdn.taboola.com",
    path: "/libtrc/publisher/loader.js",
    disposition: "blocked",
    rule: "||taboola.com^",
    listId: "easylist",
    https: true,
  },
  {
    host: "github.com",
    path: "/homarr-labs/homarr",
    disposition: "allowed",
    rule: null,
    listId: null,
    https: true,
  },
  {
    host: "login.microsoftonline.com",
    path: "/common/oauth2/v2.0/token",
    disposition: "bypassed",
    rule: "bypass:login.microsoftonline.com",
    listId: null,
    https: true,
  },
];

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

class MockDesktopBackend {
  private eventSeq = 100;
  private eventListeners = new Set<EventListener>();
  private statusListeners = new Set<StatusListener>();
  private pauseTimer: ReturnType<typeof setTimeout> | null = null;
  private ticker: ReturnType<typeof setInterval> | null = null;

  private config: AppConfig = {
    schema_version: 1,
    settings: {
      proxy_port: 8888,
      auto_start_windows: false,
      manage_system_proxy: true,
      cosmetic_filtering_enabled: true,
      https_inspection_enabled: true,
      ca_store_scope: "local_machine_root",
      list_update_interval_hours: 24,
      control_pipe_name: "\\\\.\\pipe\\NetShieldWin-Control",
      proxy_override: "localhost;127.0.0.1;::1;<local>",
    },
    filter_lists: [
      {
        id: "easylist",
        name: "EasyList",
        url: "https://easylist.to/easylist/easylist.txt",
        format: "adblock",
        enabled: true,
        builtin: true,
        rule_count: 68420,
        last_updated: new Date(Date.now() - 3600_000 * 3).toISOString(),
        etag: '"el-2026"',
        last_error: null,
      },
      {
        id: "easyprivacy",
        name: "EasyPrivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        format: "adblock",
        enabled: true,
        builtin: true,
        rule_count: 42180,
        last_updated: new Date(Date.now() - 3600_000 * 3).toISOString(),
        etag: '"ep-2026"',
        last_error: null,
      },
      {
        id: "easylist-germany",
        name: "EasyList Germany",
        url: "https://easylist.to/easylistgermany/easylistgermany.txt",
        format: "adblock",
        enabled: true,
        builtin: true,
        rule_count: 9340,
        last_updated: new Date(Date.now() - 3600_000 * 3).toISOString(),
        etag: '"elg-2026"',
        last_error: null,
      },
      {
        id: "hagezi-light",
        name: "HaGeZi Multi Light",
        url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/hosts/light.txt",
        format: "hosts",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "oisd-big",
        name: "OISD Big",
        url: "https://big.oisd.nl/",
        format: "auto",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "ublock-filters",
        name: "uBlock Origin – Filters",
        url: "https://ublockorigin.github.io/uAssetsCDN/filters/filters.min.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "ublock-privacy",
        name: "uBlock Origin – Privacy",
        url: "https://ublockorigin.github.io/uAssetsCDN/filters/privacy.min.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "ublock-badware",
        name: "uBlock Origin – Badware Risks",
        url: "https://ublockorigin.github.io/uAssetsCDN/filters/badware.min.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "ublock-annoyances",
        name: "uBlock Origin – Annoyances (Cookies & Popups)",
        url: "https://ublockorigin.github.io/uAssetsCDN/filters/annoyances.min.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "adguard-base",
        name: "AdGuard Base Filter",
        url: "https://filters.adtidy.org/extension/ublock/filters/2.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "adguard-tracking",
        name: "AdGuard Tracking Protection",
        url: "https://filters.adtidy.org/extension/ublock/filters/3.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "adguard-annoyances",
        name: "AdGuard Annoyances (Cookies & Overlays)",
        url: "https://filters.adtidy.org/extension/ublock/filters/14.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "adguard-german",
        name: "AdGuard German Filter",
        url: "https://filters.adtidy.org/extension/ublock/filters/6.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "easylist-cookie",
        name: "EasyList Cookie Notices (Fanboy)",
        url: "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "fanboy-annoyance",
        name: "Fanboy's Annoyance List",
        url: "https://easylist.to/easylist/fanboy-annoyance.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "peter-lowe",
        name: "Peter Lowe's Ad & Tracking List",
        url: "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "hagezi-pro",
        name: "HaGeZi Multi PRO (Adblock)",
        url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/pro.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "hagezi-ultimate",
        name: "HaGeZi Multi ULTIMATE (Aggressiv)",
        url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/ultimate.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "hagezi-tif",
        name: "HaGeZi Threat Intelligence (Malware/Phishing)",
        url: "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/tif.txt",
        format: "adblock",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
      {
        id: "stevenblack-hosts",
        name: "StevenBlack Unified Hosts (Adware + Malware)",
        url: "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts",
        format: "hosts",
        enabled: false,
        builtin: true,
        rule_count: 0,
        last_updated: null,
        etag: null,
        last_error: null,
      },
    ],
    user_rules: [
      {
        id: "demo-1",
        kind: "allow_domain",
        value: "heise.de",
        enabled: true,
        note: "Unterstützte Redaktion",
      },
      {
        id: "demo-2",
        kind: "block_domain",
        value: "telemetry.example-tracker.test",
        enabled: true,
        note: "Manuell gesperrt",
      },
    ],
    bypass_entries: [
      { pattern: "*.sparkasse.de", category: "banking", enabled: true, builtin: true, note: "Online-Banking" },
      { pattern: "*.deutsche-bank.de", category: "banking", enabled: true, builtin: true, note: "Online-Banking" },
      { pattern: "*.ing.de", category: "banking", enabled: true, builtin: true, note: "Online-Banking" },
      { pattern: "*.dkb.de", category: "banking", enabled: true, builtin: true, note: "Online-Banking" },
      { pattern: "*.paypal.com", category: "payment", enabled: true, builtin: true, note: "Zahlungsanbieter" },
      { pattern: "*.stripe.com", category: "payment", enabled: true, builtin: true, note: "Zahlungsanbieter" },
      { pattern: "*.klarna.com", category: "payment", enabled: true, builtin: true, note: "Zahlungsanbieter" },
      { pattern: "*.windowsupdate.com", category: "windows_update", enabled: true, builtin: true, note: "Windows Update" },
      { pattern: "*.update.microsoft.com", category: "windows_update", enabled: true, builtin: true, note: "Windows Update" },
      { pattern: "login.microsoftonline.com", category: "auth", enabled: true, builtin: true, note: "Microsoft Auth" },
      { pattern: "accounts.google.com", category: "auth", enabled: true, builtin: true, note: "Google Auth" },
      { pattern: "*.steampowered.com", category: "gaming_anti_cheat", enabled: true, builtin: true, note: "Steam" },
      { pattern: "*.easyanticheat.net", category: "gaming_anti_cheat", enabled: true, builtin: true, note: "Anti-Cheat" },
      { pattern: "pinning-demo.app.internal", category: "auto_pinning_fallback", enabled: true, builtin: false, note: "Automatisch nach TLS-Pinning-Fehler" },
    ],
  };

  private status: AppStatus = {
    mode: { state: "running" },
    bind_addr: 8888,
    system_proxy_active: true,
    cosmetic_filtering_enabled: true,
    https_inspection_enabled: true,
    recovered_stale_proxy: false,
    proxy_stats: {
      total_requests: 1482,
      blocked_requests: 418,
      allowed_requests: 996,
      bypassed_connections: 68,
      paused_allowed_requests: 0,
      error_requests: 0,
    },
    filter_stats: {
      active_rules: 119940,
      active_lists: 3,
      cosmetic_enabled: true,
      engine_name: "Brave Adblock Engine (Vorschau)",
    },
    ca_status: {
      initialized: true,
      installed_in_store: true,
      store_scope: "local_machine_root",
      subject: "CN=NetShieldWin Local Root CA",
      thumbprint_sha256: "A7:3F:9C:12:E4:80:5B:19:D2:41:6C:8E:F0:2A:11:9B",
      cert_path: "C:\\Users\\Demo\\AppData\\Local\\NetShieldWin\\ca\\netshield-root-ca.cer",
      not_after: new Date(Date.now() + 86400_000 * 365 * 5).toISOString(),
      requires_uac_for_store_ops: true,
    },
  };

  private chromeStatus: ChromeIntegrationStatus = {
    registered: false,
    registered_browsers: [],
    manifest_path: null,
    host_binary_path: "netshield-native-host.exe",
    helper_script_path: "apps/native-messaging-host/register-native-host.ps1",
    extension_dir_path: "C:\\NetShieldWin\\chrome-extension",
    extension_id: null,
    default_extension_id: DEFAULT_CHROME_EXTENSION_ID,
    message: "Bereit zur 1-Klick-Installation (HKCU, ohne Admin-Rechte).",
  };

  private updaterConfig: UpdaterConfig = {
    source_kind: "github_release",
    remote_url: "https://api.github.com/repos/aufkoks/netshield-win/releases/latest",
    local_dir: "",
  };

  private events: TrafficEvent[] = [];

  constructor() {
    const now = Date.now();
    this.events = SAMPLE_TRAFFIC.slice(0, 10).map((sample, idx) => ({
      id: idx + 1,
      timestamp: new Date(now - (10 - idx) * 4200).toISOString(),
      method: sample.disposition === "bypassed" ? "CONNECT" : "GET",
      host: sample.host,
      url: `${sample.https ? "https" : "http"}://${sample.host}${sample.path}`,
      is_https: sample.https,
      disposition: sample.disposition,
      matched_rule: sample.rule,
      list_id: sample.listId,
      status_code: sample.disposition === "blocked" ? 204 : 200,
      cosmetic_applied: Boolean(sample.cosmetic),
    }));
  }

  private ensureTicker() {
    if (this.ticker !== null) return;
    this.ticker = setInterval(() => {
      if (this.status.mode.state === "stopped") return;
      const sample = SAMPLE_TRAFFIC[Math.floor(Math.random() * SAMPLE_TRAFFIC.length)];
      const isPaused = this.status.mode.state === "paused";
      const disposition: TrafficDisposition =
        isPaused && sample.disposition === "blocked" ? "paused_allow" : sample.disposition;
      const ev: TrafficEvent = {
        id: ++this.eventSeq,
        timestamp: new Date().toISOString(),
        method: disposition === "bypassed" ? "CONNECT" : "GET",
        host: sample.host,
        url: `${sample.https ? "https" : "http"}://${sample.host}${sample.path}`,
        is_https: sample.https,
        disposition,
        matched_rule: isPaused ? null : sample.rule,
        list_id: isPaused ? null : sample.listId,
        status_code: disposition === "blocked" ? 204 : 200,
        cosmetic_applied: !isPaused && this.config.settings.cosmetic_filtering_enabled && Boolean(sample.cosmetic),
      };
      this.events.push(ev);
      if (this.events.length > 250) {
        this.events.shift();
      }
      this.status.proxy_stats.total_requests += 1;
      if (disposition === "blocked") this.status.proxy_stats.blocked_requests += 1;
      else if (disposition === "allowed") this.status.proxy_stats.allowed_requests += 1;
      else if (disposition === "bypassed") this.status.proxy_stats.bypassed_connections += 1;
      else if (disposition === "paused_allow") this.status.proxy_stats.paused_allowed_requests += 1;

      this.eventListeners.forEach((fn) => fn(clone(ev)));
    }, 2800);
  }

  private emitStatus() {
    const snap = clone(this.status);
    this.statusListeners.forEach((fn) => fn(snap));
  }

  private recalcFilterStats() {
    const active = this.config.filter_lists.filter((l) => l.enabled);
    this.status.filter_stats.active_lists = active.length;
    this.status.filter_stats.active_rules =
      active.reduce((sum, l) => sum + (l.rule_count || 12000), 0) +
      this.config.user_rules.filter((r) => r.enabled).length;
    this.status.filter_stats.cosmetic_enabled = this.config.settings.cosmetic_filtering_enabled;
  }

  subscribeEvents(cb: EventListener): () => void {
    this.ensureTicker();
    this.eventListeners.add(cb);
    return () => {
      this.eventListeners.delete(cb);
    };
  }

  subscribeStatus(cb: StatusListener): () => void {
    this.statusListeners.add(cb);
    return () => {
      this.statusListeners.delete(cb);
    };
  }

  async getStatus(): Promise<AppStatus> {
    return clone(this.status);
  }

  async getConfig(): Promise<AppConfig> {
    return clone(this.config);
  }

  async startProtection(): Promise<AppStatus> {
    if (this.pauseTimer) clearTimeout(this.pauseTimer);
    this.status.mode = { state: "running" };
    this.status.bind_addr = this.config.settings.proxy_port;
    this.status.system_proxy_active = this.config.settings.manage_system_proxy;
    this.emitStatus();
    return clone(this.status);
  }

  async stopProtection(): Promise<AppStatus> {
    if (this.pauseTimer) clearTimeout(this.pauseTimer);
    this.status.mode = { state: "stopped" };
    this.status.bind_addr = null;
    this.status.system_proxy_active = false;
    this.emitStatus();
    return clone(this.status);
  }

  async pauseProtection(durationSecs: number): Promise<AppStatus> {
    if (this.pauseTimer) clearTimeout(this.pauseTimer);
    const until = new Date(Date.now() + durationSecs * 1000).toISOString();
    this.status.mode = { state: "paused", until };
    this.pauseTimer = setTimeout(() => {
      if (this.status.mode.state === "paused") {
        this.status.mode = { state: "running" };
        this.emitStatus();
      }
    }, durationSecs * 1000);
    this.emitStatus();
    return clone(this.status);
  }

  async resumeProtection(): Promise<AppStatus> {
    if (this.pauseTimer) clearTimeout(this.pauseTimer);
    this.status.mode = { state: "running" };
    this.emitStatus();
    return clone(this.status);
  }

  async getRecentEvents(limit: number, domainFilter?: string | null): Promise<TrafficEvent[]> {
    const filter = domainFilter?.trim().toLowerCase();
    const filtered = filter
      ? this.events.filter((e) => e.host.toLowerCase().includes(filter))
      : this.events;
    return clone(filtered.slice(-limit).reverse());
  }

  async getDomainStats(domain: string): Promise<DomainStats> {
    const norm = domain.trim().toLowerCase();
    const matching = this.events.filter((e) => e.host.toLowerCase() === norm);
    return {
      domain: norm,
      total_requests: matching.length,
      blocked_requests: matching.filter((e) => e.disposition === "blocked").length,
      allowed_requests: matching.filter((e) => e.disposition === "allowed").length,
      bypassed_connections: matching.filter((e) => e.disposition === "bypassed").length,
      is_whitelisted: this.config.user_rules.some((r) => r.enabled && r.kind === "allow_domain" && r.value === norm),
      is_blocked_by_user: this.config.user_rules.some((r) => r.enabled && r.kind === "block_domain" && r.value === norm),
      is_bypassed: this.config.bypass_entries.some((b) => b.enabled && b.pattern.includes(norm)),
      cosmetic_disabled: this.config.user_rules.some(
        (r) => r.enabled && r.kind === "disable_cosmetic_domain" && r.value === norm
      ),
    };
  }

  async quickAllowDomain(domain: string): Promise<void> {
    const norm = domain.trim().toLowerCase();
    this.config.user_rules = this.config.user_rules.filter(
      (r) => !(r.value === norm && (r.kind === "allow_domain" || r.kind === "block_domain"))
    );
    this.config.user_rules.push({
      id: `rule-${Date.now()}`,
      kind: "allow_domain",
      value: norm,
      enabled: true,
      note: "1-Klick-Whitelist",
    });
    this.recalcFilterStats();
  }

  async quickBlockDomain(domain: string): Promise<void> {
    const norm = domain.trim().toLowerCase();
    this.config.user_rules = this.config.user_rules.filter(
      (r) => !(r.value === norm && (r.kind === "allow_domain" || r.kind === "block_domain"))
    );
    this.config.user_rules.push({
      id: `rule-${Date.now()}`,
      kind: "block_domain",
      value: norm,
      enabled: true,
      note: "1-Klick-Block",
    });
    this.recalcFilterStats();
  }

  async removeDomainRules(domain: string): Promise<void> {
    const norm = domain.trim().toLowerCase();
    this.config.user_rules = this.config.user_rules.filter((r) => r.value !== norm);
    this.recalcFilterStats();
  }

  async setDomainCosmeticDisabled(domain: string, disabled: boolean): Promise<void> {
    const norm = domain.trim().toLowerCase();
    this.config.user_rules = this.config.user_rules.filter(
      (r) => !(r.kind === "disable_cosmetic_domain" && r.value === norm)
    );
    if (disabled) {
      this.config.user_rules.push({
        id: `cos-${Date.now()}`,
        kind: "disable_cosmetic_domain",
        value: norm,
        enabled: true,
        note: "Kosmetisches Filtern deaktiviert",
      });
    }
    this.recalcFilterStats();
  }

  async setUserRules(rules: UserRule[]): Promise<void> {
    this.config.user_rules = clone(rules);
    this.recalcFilterStats();
  }

  async addBypassDomain(domain: string): Promise<void> {
    const norm = domain.trim().toLowerCase();
    if (!this.config.bypass_entries.some((e) => e.pattern.toLowerCase() === norm)) {
      this.config.bypass_entries.push({
        pattern: norm,
        category: "user_custom",
        enabled: true,
        builtin: false,
        note: "Manuell hinzugefügt",
      });
    }
  }

  async removeBypassDomain(domain: string): Promise<void> {
    const norm = domain.trim().toLowerCase();
    this.config.bypass_entries = this.config.bypass_entries.filter(
      (e) => e.pattern.toLowerCase() !== norm
    );
  }

  async listBypassEntries(): Promise<BypassEntry[]> {
    return clone(this.config.bypass_entries);
  }

  async listFilterLists(): Promise<FilterListEntry[]> {
    return clone(this.config.filter_lists);
  }

  async toggleFilterList(id: string, enabled: boolean): Promise<void> {
    const list = this.config.filter_lists.find((l) => l.id === id);
    if (list) {
      list.enabled = enabled;
      if (enabled && list.rule_count === 0) {
        list.rule_count = 14850;
      }
      this.recalcFilterStats();
      this.emitStatus();
    }
  }

  async addCustomList(name: string, url: string): Promise<void> {
    this.config.filter_lists.push({
      id: `custom-${Date.now()}`,
      name: name.trim(),
      url: url.trim(),
      format: "auto",
      enabled: true,
      builtin: false,
      rule_count: 0,
      last_updated: null,
      etag: null,
      last_error: null,
    });
    this.recalcFilterStats();
    this.emitStatus();
  }

  async updateFilterLists(): Promise<ListUpdateReport> {
    await new Promise((r) => setTimeout(r, 650));
    const now = new Date().toISOString();
    const items = this.config.filter_lists
      .filter((l) => l.enabled)
      .map((l) => {
        const nextCount = l.rule_count > 0 ? l.rule_count + Math.floor(Math.random() * 120) : 18420;
        l.rule_count = nextCount;
        l.last_updated = now;
        l.last_error = null;
        return {
          id: l.id,
          name: l.name,
          updated: true,
          not_modified: false,
          rule_count: nextCount,
          error: null,
        };
      });
    this.recalcFilterStats();
    this.emitStatus();
    return {
      items,
      total_active_rules: this.status.filter_stats.active_rules,
    };
  }

  async installCa(): Promise<CaStatus> {
    await new Promise((r) => setTimeout(r, 450));
    this.status.ca_status.initialized = true;
    this.status.ca_status.installed_in_store = true;
    this.emitStatus();
    return clone(this.status.ca_status);
  }

  async uninstallCa(): Promise<CaStatus> {
    await new Promise((r) => setTimeout(r, 350));
    this.status.ca_status.installed_in_store = false;
    this.emitStatus();
    return clone(this.status.ca_status);
  }

  async resetSystemProxy(): Promise<void> {
    this.status.system_proxy_active = false;
    this.emitStatus();
  }

  async updateSettings(settings: AppSettings): Promise<AppConfig> {
    this.config.settings = clone(settings);
    this.status.cosmetic_filtering_enabled = settings.cosmetic_filtering_enabled;
    this.status.https_inspection_enabled = settings.https_inspection_enabled;
    this.status.filter_stats.cosmetic_enabled = settings.cosmetic_filtering_enabled;
    this.emitStatus();
    return clone(this.config);
  }

  async getAutostartEnabled(): Promise<boolean> {
    return this.config.settings.auto_start_windows;
  }

  async setAutostartEnabled(enabled: boolean): Promise<boolean> {
    this.config.settings.auto_start_windows = enabled;
    return enabled;
  }

  async getChromeIntegrationStatus(): Promise<ChromeIntegrationStatus> {
    return clone(this.chromeStatus);
  }

  async registerChromeExtension(extensionId?: string | null): Promise<ChromeIntegrationStatus> {
    await new Promise((r) => setTimeout(r, 300));
    const resolvedId = extensionId?.trim() || DEFAULT_CHROME_EXTENSION_ID;
    this.chromeStatus = {
      registered: true,
      registered_browsers: ["Google Chrome", "Microsoft Edge", "Brave"],
      manifest_path: "C:\\Users\\Demo\\AppData\\Local\\NetShieldWin\\native-messaging\\com.netshield.win.json",
      host_binary_path: "C:\\Users\\Demo\\AppData\\Local\\NetShieldWin\\netshield-native-host.exe",
      helper_script_path: "apps/native-messaging-host/register-native-host.ps1",
      extension_dir_path: "C:\\NetShieldWin\\chrome-extension",
      extension_id: resolvedId,
      default_extension_id: DEFAULT_CHROME_EXTENSION_ID,
      message: "Native Messaging Host erfolgreich im HKCU-Benutzerprofil registriert (Vorschau).",
    };
    return clone(this.chromeStatus);
  }

  async installChromeExtension(extensionId?: string | null): Promise<ChromeInstallLaunchResult> {
    const status = await this.registerChromeExtension(extensionId);
    return {
      extension_id: status.extension_id ?? DEFAULT_CHROME_EXTENSION_ID,
      extension_dir_path: status.extension_dir_path,
      explorer_opened: true,
      chrome_opened: true,
      status,
      message:
        "HKCU-Host registriert, Extension-Ordner im Explorer und chrome://extensions in Chrome geöffnet (Vorschau).",
    };
  }

  async getUpdaterConfig(): Promise<UpdaterConfig> {
    return clone(this.updaterConfig);
  }

  async setUpdaterConfig(config: UpdaterConfig): Promise<UpdaterConfig> {
    this.updaterConfig = clone(config);
    return clone(this.updaterConfig);
  }

  async checkAppUpdate(): Promise<UpdateCheckResult> {
    await new Promise((r) => setTimeout(r, 300));
    const configured =
      this.updaterConfig.source_kind === "local_dir"
        ? Boolean(this.updaterConfig.local_dir.trim())
        : Boolean(this.updaterConfig.remote_url.trim());
    if (!configured) {
      return {
        current_version: "0.1.0",
        latest_version: null,
        update_available: false,
        source_configured: false,
        source_kind: this.updaterConfig.source_kind,
        asset_name: null,
        asset_url_or_path: null,
        is_local_file: this.updaterConfig.source_kind === "local_dir",
        expected_sha256: null,
        release_notes: null,
        message: "Noch keine Update-Quelle konfiguriert. Trage eine GitHub-Releases-URL oder einen lokalen Release-Ordner ein.",
      };
    }
    return {
      current_version: "0.1.0",
      latest_version: "0.1.0",
      update_available: false,
      source_configured: true,
      source_kind: this.updaterConfig.source_kind,
      asset_name: "NetShieldWin_0.1.0_x64-setup.exe",
      asset_url_or_path: null,
      is_local_file: this.updaterConfig.source_kind === "local_dir",
      expected_sha256: null,
      release_notes: null,
      message: "Aktuell — installierte Version v0.1.0 ist auf dem neuesten Stand (Vorschau).",
    };
  }

  async installAppUpdate(): Promise<UpdateInstallResult> {
    throw new Error("Im Browser-Demo-Modus nicht verfügbar.");
  }
}

export const mockBackend = new MockDesktopBackend();

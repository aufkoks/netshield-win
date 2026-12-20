"use client";

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PropsWithChildren,
} from "react";
import { MantineProvider } from "@mantine/core";
import { Notifications, notifications } from "@mantine/notifications";
import { desktopApi, isTauriRuntime } from "@/api/client";
import { buildHomarrTheme, type HomarrAccentColor } from "@/theme/homarrTheme";
import type {
  AppConfig,
  AppSettings,
  AppStatus,
  BypassEntry,
  ChromeInstallLaunchResult,
  ChromeIntegrationStatus,
  ListUpdateReport,
  TrafficEvent,
  UserRule,
} from "@/types/contracts";

const MAX_LOG_EVENTS = 400;

export interface TrafficBucket {
  label: string;
  blockiert: number;
  erlaubt: number;
  bypassed: number;
}

interface NetShieldContextValue {
  status: AppStatus | null;
  config: AppConfig | null;
  bypassEntries: BypassEntry[];
  events: TrafficEvent[];
  trafficHistory: TrafficBucket[];
  streamPaused: boolean;
  autostartEnabled: boolean;
  chromeStatus: ChromeIntegrationStatus | null;
  accentColor: HomarrAccentColor;
  isTauri: boolean;
  busyAction: string | null;
  updatingLists: boolean;
  lastUpdateReport: ListUpdateReport | null;
  sidebarOpen: boolean;

  setSidebarOpen: (open: boolean | ((prev: boolean) => boolean)) => void;
  setAccentColor: (color: HomarrAccentColor) => void;
  toggleStreamPaused: () => void;
  clearEventsView: () => void;
  refreshAll: () => Promise<void>;

  toggleProtection: () => Promise<void>;
  pause5Min: () => Promise<void>;
  resumeProtection: () => Promise<void>;
  quickAllowDomain: (domain: string) => Promise<void>;
  quickBlockDomain: (domain: string) => Promise<void>;
  addBypassDomain: (domain: string) => Promise<void>;
  removeBypassDomain: (domain: string) => Promise<void>;
  saveUserRules: (rules: UserRule[]) => Promise<void>;
  toggleFilterList: (id: string, enabled: boolean) => Promise<void>;
  addCustomList: (name: string, url: string) => Promise<void>;
  updateFilterListsNow: () => Promise<void>;
  saveSettings: (settings: AppSettings) => Promise<void>;
  toggleAutostart: (enabled: boolean) => Promise<void>;
  installCa: () => Promise<void>;
  uninstallCa: () => Promise<void>;
  resetSystemProxy: () => Promise<void>;
  installChromeExtension: (extensionId?: string | null) => Promise<ChromeInstallLaunchResult | null>;
  registerChromeExtension: (extensionId?: string | null) => Promise<void>;
}

const NetShieldContext = createContext<NetShieldContextValue | null>(null);

function seedHistory(): TrafficBucket[] {
  const now = Date.now();
  return Array.from({ length: 10 }, (_, idx) => {
    const dt = new Date(now - (10 - idx) * 60_000);
    const label = dt.toLocaleTimeString("de-DE", { hour: "2-digit", minute: "2-digit" });
    return {
      label,
      blockiert: 18 + Math.round(Math.sin(idx * 0.9) * 8 + (idx % 3) * 4),
      erlaubt: 44 + Math.round(Math.cos(idx * 0.7) * 10 + (idx % 4) * 5),
      bypassed: 3 + (idx % 3),
    };
  });
}

function currentMinuteLabel(): string {
  return new Date().toLocaleTimeString("de-DE", { hour: "2-digit", minute: "2-digit" });
}

export function NetShieldProvider({ children }: PropsWithChildren) {
  const [accentColor, setAccentColorState] = useState<HomarrAccentColor>("red");
  const [sidebarOpen, setSidebarOpen] = useState(true);

  const [status, setStatus] = useState<AppStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [bypassEntries, setBypassEntries] = useState<BypassEntry[]>([]);
  const [events, setEvents] = useState<TrafficEvent[]>([]);
  const [trafficHistory, setTrafficHistory] = useState<TrafficBucket[]>(() => seedHistory());
  const [streamPaused, setStreamPaused] = useState(false);
  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [chromeStatus, setChromeStatus] = useState<ChromeIntegrationStatus | null>(null);
  const [isTauri, setIsTauri] = useState(true);

  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [updatingLists, setUpdatingLists] = useState(false);
  const [lastUpdateReport, setLastUpdateReport] = useState<ListUpdateReport | null>(null);

  const streamPausedRef = useRef(streamPaused);
  streamPausedRef.current = streamPaused;

  useEffect(() => {
    setIsTauri(isTauriRuntime());
    try {
      const stored = window.localStorage.getItem("netshield-accent") as HomarrAccentColor | null;
      if (stored && ["red", "orange", "teal", "blue", "grape"].includes(stored)) {
        setAccentColorState(stored);
      }
    } catch {
      // ignore storage errors in restricted webviews
    }
  }, []);

  const setAccentColor = useCallback((color: HomarrAccentColor) => {
    setAccentColorState(color);
    try {
      window.localStorage.setItem("netshield-accent", color);
    } catch {
      // ignore
    }
  }, []);

  const theme = useMemo(() => buildHomarrTheme(accentColor), [accentColor]);

  const notifyOk = useCallback((title: string, message: string) => {
    notifications.show({ title, message, color: "teal" });
  }, []);

  const notifyErr = useCallback((title: string, err: unknown) => {
    notifications.show({
      title,
      message: err instanceof Error ? err.message : String(err),
      color: "red",
    });
  }, []);

  const refreshAll = useCallback(async () => {
    try {
      const [nextStatus, nextConfig, nextBypass, nextEvents, nextAutostart, nextChrome] =
        await Promise.all([
          desktopApi.getStatus(),
          desktopApi.getConfig(),
          desktopApi.listBypassEntries(),
          desktopApi.getRecentEvents(150),
          desktopApi.getAutostartEnabled(),
          desktopApi.getChromeIntegrationStatus(),
        ]);
      setStatus(nextStatus);
      setConfig(nextConfig);
      setBypassEntries(nextBypass);
      setEvents(nextEvents);
      setAutostartEnabled(nextAutostart);
      setChromeStatus(nextChrome);
    } catch (err) {
      notifyErr("Initialisierung fehlgeschlagen", err);
    }
  }, [notifyErr]);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  useEffect(() => {
    let unlistenEvents: (() => void) | null = null;
    let unlistenStatus: (() => void) | null = null;
    let unlistenLists: (() => void) | null = null;
    let cancelled = false;

    void desktopApi
      .onTrafficEvent((ev) => {
        if (cancelled || streamPausedRef.current) return;
        setEvents((prev) => [ev, ...prev].slice(0, MAX_LOG_EVENTS));
        setStatus((prev) => {
          if (!prev) return prev;
          const ps = { ...prev.proxy_stats };
          ps.total_requests += 1;
          if (ev.disposition === "blocked") ps.blocked_requests += 1;
          else if (ev.disposition === "allowed") ps.allowed_requests += 1;
          else if (ev.disposition === "bypassed") ps.bypassed_connections += 1;
          else if (ev.disposition === "paused_allow") ps.paused_allowed_requests += 1;
          else if (ev.disposition === "error") ps.error_requests += 1;
          return { ...prev, proxy_stats: ps };
        });

        const bucketLabel = currentMinuteLabel();
        setTrafficHistory((prev) => {
          const next = [...prev];
          const last = next[next.length - 1];
          if (last && last.label === bucketLabel) {
            const updated: TrafficBucket = { ...last };
            if (ev.disposition === "blocked") updated.blockiert += 1;
            else if (ev.disposition === "bypassed") updated.bypassed += 1;
            else updated.erlaubt += 1;
            next[next.length - 1] = updated;
            return next;
          }
          next.push({
            label: bucketLabel,
            blockiert: ev.disposition === "blocked" ? 1 : 0,
            erlaubt: ev.disposition === "allowed" || ev.disposition === "paused_allow" ? 1 : 0,
            bypassed: ev.disposition === "bypassed" ? 1 : 0,
          });
          return next.slice(-12);
        });
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlistenEvents = fn;
      });

    void desktopApi
      .onStatusChanged((nextStatus) => {
        if (!cancelled) setStatus(nextStatus);
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlistenStatus = fn;
      });

    void desktopApi
      .onListsUpdated((report) => {
        if (cancelled) return;
        setLastUpdateReport(report);
        const updatedCount = report.items.filter((i) => i.updated).length;
        if (updatedCount > 0) {
          notifyOk(
            "Filterlisten automatisch aktualisiert",
            `${updatedCount} Liste(n) aktualisiert — ${report.total_active_rules.toLocaleString("de-DE")} aktive Regeln.`
          );
        }
        void Promise.all([desktopApi.getConfig(), desktopApi.getStatus()]).then(
          ([nextConfig, nextStatus]) => {
            if (!cancelled) {
              setConfig(nextConfig);
              setStatus(nextStatus);
            }
          }
        );
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlistenLists = fn;
      });

    const pollId = setInterval(() => {
      void desktopApi.getStatus().then((next) => {
        if (!cancelled) setStatus(next);
      });
    }, 5000);

    return () => {
      cancelled = true;
      clearInterval(pollId);
      unlistenEvents?.();
      unlistenStatus?.();
      unlistenLists?.();
    };
  }, [notifyOk]);

  const toggleProtection = useCallback(async () => {
    setBusyAction("toggle");
    try {
      const next =
        status?.mode.state === "stopped"
          ? await desktopApi.startProtection()
          : await desktopApi.stopProtection();
      setStatus(next);
      notifyOk(
        next.mode.state === "stopped" ? "Schutz ausgeschaltet" : "Schutz eingeschaltet",
        next.mode.state === "stopped"
          ? "Der lokale Proxy wurde gestoppt und der Windows-Systemproxy wiederhergestellt."
          : `Filter-Proxy aktiv auf 127.0.0.1:${next.bind_addr ?? 8888}.`
      );
    } catch (err) {
      notifyErr("Schutz-Umschaltung fehlgeschlagen", err);
    } finally {
      setBusyAction(null);
    }
  }, [notifyErr, notifyOk, status?.mode.state]);

  const pause5Min = useCallback(async () => {
    setBusyAction("pause");
    try {
      const next = await desktopApi.pauseProtection(300);
      setStatus(next);
      notifyOk("Schutz pausiert", "Filterung für 5 Minuten ausgesetzt.");
    } catch (err) {
      notifyErr("Pausieren fehlgeschlagen", err);
    } finally {
      setBusyAction(null);
    }
  }, [notifyErr, notifyOk]);

  const resumeProtection = useCallback(async () => {
    setBusyAction("resume");
    try {
      const next = await desktopApi.resumeProtection();
      setStatus(next);
      notifyOk("Schutz fortgesetzt", "Die Filterung ist wieder aktiv.");
    } catch (err) {
      notifyErr("Fortsetzen fehlgeschlagen", err);
    } finally {
      setBusyAction(null);
    }
  }, [notifyErr, notifyOk]);

  const quickAllowDomain = useCallback(
    async (domain: string) => {
      try {
        await desktopApi.quickAllowDomain(domain);
        setConfig(await desktopApi.getConfig());
        notifyOk("Domain zugelassen", `${domain} wurde zur Whitelist hinzugefügt.`);
      } catch (err) {
        notifyErr("Whitelist-Fehler", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const quickBlockDomain = useCallback(
    async (domain: string) => {
      try {
        await desktopApi.quickBlockDomain(domain);
        setConfig(await desktopApi.getConfig());
        notifyOk("Domain blockiert", `${domain} wurde zur Blacklist hinzugefügt.`);
      } catch (err) {
        notifyErr("Blacklist-Fehler", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const addBypassDomain = useCallback(
    async (domain: string) => {
      try {
        await desktopApi.addBypassDomain(domain);
        const [nextBypass, nextConfig] = await Promise.all([
          desktopApi.listBypassEntries(),
          desktopApi.getConfig(),
        ]);
        setBypassEntries(nextBypass);
        setConfig(nextConfig);
        notifyOk("HTTPS-Bypass aktiv", `${domain} wird künftig direkt durchgeleitet.`);
      } catch (err) {
        notifyErr("Bypass-Fehler", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const removeBypassDomain = useCallback(
    async (domain: string) => {
      try {
        await desktopApi.removeBypassDomain(domain);
        const [nextBypass, nextConfig] = await Promise.all([
          desktopApi.listBypassEntries(),
          desktopApi.getConfig(),
        ]);
        setBypassEntries(nextBypass);
        setConfig(nextConfig);
        notifyOk("Bypass entfernt", `${domain} wurde aus der HTTPS-Bypass-Liste entfernt.`);
      } catch (err) {
        notifyErr("Bypass-Fehler", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const saveUserRules = useCallback(
    async (rules: UserRule[]) => {
      try {
        await desktopApi.setUserRules(rules);
        const [nextConfig, nextStatus] = await Promise.all([
          desktopApi.getConfig(),
          desktopApi.getStatus(),
        ]);
        setConfig(nextConfig);
        setStatus(nextStatus);
        notifyOk("Regeln gespeichert", "Deine benutzerdefinierten Regeln sind sofort aktiv.");
      } catch (err) {
        notifyErr("Regeln konnten nicht gespeichert werden", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const toggleFilterList = useCallback(
    async (id: string, enabled: boolean) => {
      try {
        await desktopApi.toggleFilterList(id, enabled);
        const [nextConfig, nextStatus] = await Promise.all([
          desktopApi.getConfig(),
          desktopApi.getStatus(),
        ]);
        setConfig(nextConfig);
        setStatus(nextStatus);
      } catch (err) {
        notifyErr("Filterliste konnte nicht umgeschaltet werden", err);
      }
    },
    [notifyErr]
  );

  const addCustomList = useCallback(
    async (name: string, url: string) => {
      try {
        await desktopApi.addCustomList(name, url);
        const [nextConfig, nextStatus] = await Promise.all([
          desktopApi.getConfig(),
          desktopApi.getStatus(),
        ]);
        setConfig(nextConfig);
        setStatus(nextStatus);
        notifyOk("Filterliste hinzugefügt", `${name} wurde gespeichert und aktiviert.`);
      } catch (err) {
        notifyErr("Liste konnte nicht hinzugefügt werden", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const updateFilterListsNow = useCallback(async () => {
    setUpdatingLists(true);
    try {
      const report = await desktopApi.updateFilterLists();
      setLastUpdateReport(report);
      const [nextConfig, nextStatus] = await Promise.all([
        desktopApi.getConfig(),
        desktopApi.getStatus(),
      ]);
      setConfig(nextConfig);
      setStatus(nextStatus);
      notifyOk(
        "Filterlisten aktualisiert",
        `${report.total_active_rules.toLocaleString("de-DE")} aktive Filterregeln geladen.`
      );
    } catch (err) {
      notifyErr("Listen-Update fehlgeschlagen", err);
    } finally {
      setUpdatingLists(false);
    }
  }, [notifyErr, notifyOk]);

  const saveSettings = useCallback(
    async (settings: AppSettings) => {
      try {
        const nextConfig = await desktopApi.updateSettings(settings);
        setConfig(nextConfig);
        setStatus(await desktopApi.getStatus());
        notifyOk("Einstellungen gespeichert", "Änderungen wurden erfolgreich übernommen.");
      } catch (err) {
        notifyErr("Speichern fehlgeschlagen", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const toggleAutostart = useCallback(
    async (enabled: boolean) => {
      try {
        const result = await desktopApi.setAutostartEnabled(enabled);
        setAutostartEnabled(result);
        notifyOk(
          result ? "Autostart aktiviert" : "Autostart deaktiviert",
          result
            ? "NetShieldWin startet künftig automatisch mit Windows."
            : "HKCU-Autostart-Eintrag wurde entfernt."
        );
      } catch (err) {
        notifyErr("Autostart-Fehler", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const installCa = useCallback(async () => {
    try {
      const ca = await desktopApi.installCa();
      setStatus((prev) => (prev ? { ...prev, ca_status: ca } : prev));
      notifyOk(
        "Root-CA installiert",
        "Das öffentliche Zertifikat wurde in LocalMachine\\ROOT eingetragen."
      );
    } catch (err) {
      notifyErr("Root-CA-Installation fehlgeschlagen", err);
    }
  }, [notifyErr, notifyOk]);

  const uninstallCa = useCallback(async () => {
    try {
      const ca = await desktopApi.uninstallCa();
      setStatus((prev) => (prev ? { ...prev, ca_status: ca } : prev));
      notifyOk("Root-CA entfernt", "Das Zertifikat wurde aus LocalMachine\\ROOT entfernt.");
    } catch (err) {
      notifyErr("Root-CA-Entfernung fehlgeschlagen", err);
    }
  }, [notifyErr, notifyOk]);

  const resetSystemProxy = useCallback(async () => {
    try {
      await desktopApi.resetSystemProxy();
      setStatus(await desktopApi.getStatus());
      notifyOk(
        "Systemproxy zurückgesetzt",
        "Der Windows-Systemproxy wurde sofort deaktiviert und bereinigt."
      );
    } catch (err) {
      notifyErr("Notfall-Reset fehlgeschlagen", err);
    }
  }, [notifyErr, notifyOk]);

  const installChromeExtension = useCallback(
    async (extensionId?: string | null): Promise<ChromeInstallLaunchResult | null> => {
      try {
        const result = await desktopApi.installChromeExtension(extensionId);
        setChromeStatus(result.status);
        notifyOk("Chrome-Extension vorbereitet", result.message);
        return result;
      } catch (err) {
        notifyErr("Chrome-Installation fehlgeschlagen", err);
        return null;
      }
    },
    [notifyErr, notifyOk]
  );

  const registerChromeExtension = useCallback(
    async (extensionId?: string | null) => {
      try {
        const next = await desktopApi.registerChromeExtension(extensionId);
        setChromeStatus(next);
        notifyOk("Chrome-Extension verbunden", next.message);
      } catch (err) {
        notifyErr("Chrome-Registrierung fehlgeschlagen", err);
      }
    },
    [notifyErr, notifyOk]
  );

  const value = useMemo<NetShieldContextValue>(
    () => ({
      status,
      config,
      bypassEntries,
      events,
      trafficHistory,
      streamPaused,
      autostartEnabled,
      chromeStatus,
      accentColor,
      isTauri,
      busyAction,
      updatingLists,
      lastUpdateReport,
      sidebarOpen,
      setSidebarOpen,
      setAccentColor,
      toggleStreamPaused: () => setStreamPaused((p) => !p),
      clearEventsView: () => setEvents([]),
      refreshAll,
      toggleProtection,
      pause5Min,
      resumeProtection,
      quickAllowDomain,
      quickBlockDomain,
      addBypassDomain,
      removeBypassDomain,
      saveUserRules,
      toggleFilterList,
      addCustomList,
      updateFilterListsNow,
      saveSettings,
      toggleAutostart,
      installCa,
      uninstallCa,
      resetSystemProxy,
      installChromeExtension,
      registerChromeExtension,
    }),
    [
      status,
      config,
      bypassEntries,
      events,
      trafficHistory,
      streamPaused,
      autostartEnabled,
      chromeStatus,
      accentColor,
      isTauri,
      busyAction,
      updatingLists,
      lastUpdateReport,
      sidebarOpen,
      setAccentColor,
      refreshAll,
      toggleProtection,
      pause5Min,
      resumeProtection,
      quickAllowDomain,
      quickBlockDomain,
      addBypassDomain,
      removeBypassDomain,
      saveUserRules,
      toggleFilterList,
      addCustomList,
      updateFilterListsNow,
      saveSettings,
      toggleAutostart,
      installCa,
      uninstallCa,
      resetSystemProxy,
      installChromeExtension,
      registerChromeExtension,
    ]
  );

  return (
    <MantineProvider theme={theme} defaultColorScheme="dark">
      <Notifications position="bottom-right" zIndex={2000} />
      <NetShieldContext.Provider value={value}>{children}</NetShieldContext.Provider>
    </MantineProvider>
  );
}

export function useNetShield(): NetShieldContextValue {
  const ctx = useContext(NetShieldContext);
  if (!ctx) {
    throw new Error("useNetShield must be used inside <NetShieldProvider>");
  }
  return ctx;
}

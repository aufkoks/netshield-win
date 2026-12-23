"use client";

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type PropsWithChildren,
} from "react";
import { notifications } from "@mantine/notifications";
import { desktopApi, isTauriRuntime } from "@/api/client";
import { companyOf } from "@/components/companies";
import { useI18n, type Texts } from "@/i18n";
import type {
  AppConfig,
  AppProfile,
  AppSettings,
  AppStatus,
  BypassEntry,
  BrowserStatus,
  TrafficEvent,
} from "@/types/contracts";

/** So viele Anfragen merkt sich auch die Desktop-App. */
const MAX_EVENTS = 500;
/** Neue Anfragen werden gebündelt übernommen, damit viel Verkehr die Oberfläche nicht bremst. */
const FLUSH_MS = 300;
export const HISTORY_MINUTES = 30;

export interface Minute {
  /** Minuten seit 1970 */
  at: number;
  caught: number;
  passed: number;
}

interface NetShield {
  status: AppStatus;
  config: AppConfig;
  profiles: AppProfile[];
  bypass: BypassEntry[];
  events: TrafficEvent[];
  history: Minute[];
  /** Blockierte Anfragen je bekannter Firma, seit die Oberfläche läuft. */
  companies: Map<string, number>;
  autostart: boolean;
  browsers: BrowserStatus[];
  isPreview: boolean;
  /** Dateiname zu Programmname, aus dem App-Katalog. */
  programNames: Map<string, string>;
  /** Führt eine Aktion aus, lädt den Zustand neu und meldet Erfolg oder Fehler. */
  run: (action: () => Promise<unknown>, done?: string) => Promise<boolean>;
  saveSettings: (patch: Partial<AppSettings>, done?: string) => Promise<boolean>;
}

const Context = createContext<NetShield | null>(null);

const minuteOf = (ev: TrafficEvent) => Math.floor(new Date(ev.timestamp).getTime() / 60_000);

function addToHistory(history: Minute[], batch: TrafficEvent[]): Minute[] {
  const minutes = new Map(history.map((m) => [m.at, { ...m }]));
  for (const ev of batch) {
    const at = minuteOf(ev);
    const minute = minutes.get(at) ?? { at, caught: 0, passed: 0 };
    if (ev.disposition === "blocked") minute.caught++;
    else if (ev.disposition !== "error") minute.passed++;
    minutes.set(at, minute);
  }
  const oldest = Math.floor(Date.now() / 60_000) - HISTORY_MINUTES;
  return [...minutes.values()].filter((m) => m.at > oldest).sort((a, b) => a.at - b.at);
}

function addToCompanies(totals: Map<string, number>, batch: TrafficEvent[]): Map<string, number> {
  const next = new Map(totals);
  for (const ev of batch) {
    const company = ev.disposition === "blocked" && companyOf(ev.host);
    if (company) next.set(company, (next.get(company) ?? 0) + 1);
  }
  return next;
}

type Loaded = Pick<NetShield, "status" | "config" | "profiles" | "bypass" | "autostart" | "browsers">;

async function load(): Promise<Loaded> {
  const [status, config, profiles, bypass, autostart, browsers] = await Promise.all([
    desktopApi.getStatus(),
    desktopApi.getConfig(),
    desktopApi.listAppProfiles(),
    desktopApi.listBypassEntries(),
    desktopApi.getAutostartEnabled(),
    desktopApi.listBrowsers(),
  ]);
  return { status, config, profiles, bypass, autostart, browsers };
}

const text = (err: unknown) => (err instanceof Error ? err.message : String(err));

/** Häufige Meldungen der Desktop-App in verständlichen Worten; alles andere bleibt, wie es ist. */
function explain(message: string, t: Texts): string {
  if (/nicht erreichbar/i.test(message)) return t.errors.offline;
  if (/Root-CA|certutil|Zertifikat/i.test(message)) return t.errors.cert;
  if (/nicht pausiert/i.test(message)) return t.errors.notPausable;
  if (/Kein neueres Update/i.test(message)) return t.errors.noUpdate;
  return message;
}

export function NetShieldProvider({
  children,
  fallback,
}: PropsWithChildren<{ fallback: (error: string | null, retry: () => void) => React.ReactNode }>) {
  const [data, setData] = useState<Loaded | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [events, setEvents] = useState<TrafficEvent[]>([]);
  const [history, setHistory] = useState<Minute[]>([]);
  const [companies, setCompanies] = useState(new Map<string, number>());
  const { t } = useI18n();

  const start = useCallback(async () => {
    setError(null);
    try {
      const [loaded, recent] = await Promise.all([load(), desktopApi.getRecentEvents(MAX_EVENTS)]);
      setData(loaded);
      setEvents(recent);
      setCompanies(addToCompanies(new Map(), recent));
      // Ist der Speicher voll, fehlen in der ältesten Minute Einträge: lieber weglassen.
      const cut = recent.length >= MAX_EVENTS ? minuteOf(recent[recent.length - 1]) : 0;
      setHistory(addToHistory([], recent.filter((ev) => minuteOf(ev) > cut)));
    } catch (err) {
      setError(text(err));
    }
  }, []);

  useEffect(() => {
    void start();
  }, [start]);

  useEffect(() => {
    let active = true;
    let buffer: TrafficEvent[] = [];
    const patchStatus = (status: AppStatus) => {
      if (active) setData((prev) => (prev ? { ...prev, status } : prev));
    };
    const subscriptions = [
      desktopApi.onTrafficEvent((ev) => void buffer.push(ev)),
      desktopApi.onStatusChanged(patchStatus),
      desktopApi.onListsUpdated(() => {
        void load().then((next) => active && setData(next)).catch(() => undefined);
      }),
    ];
    const flush = setInterval(() => {
      if (!buffer.length) return;
      const batch = buffer;
      buffer = [];
      setEvents((prev) => [...batch.slice().reverse(), ...prev].slice(0, MAX_EVENTS));
      setHistory((prev) => addToHistory(prev, batch));
      setCompanies((prev) => addToCompanies(prev, batch));
    }, FLUSH_MS);
    const poll = setInterval(() => {
      void desktopApi.getStatus().then(patchStatus).catch(() => undefined);
    }, 3000);
    return () => {
      active = false;
      clearInterval(flush);
      clearInterval(poll);
      subscriptions.forEach((s) => void s.then((stop) => stop()));
    };
  }, []);

  const run = useCallback(async (action: () => Promise<unknown>, done?: string) => {
    let ok = true;
    try {
      await action();
      if (done) notifications.show({ message: done, color: "mint", closeButtonProps: { "aria-label": t.close } });
    } catch (err) {
      ok = false;
      notifications.show({
        title: t.failed,
        message: explain(text(err), t),
        color: "coral",
        autoClose: 9000,
        closeButtonProps: { "aria-label": t.close },
      });
    }
    try {
      setData(await load());
    } catch {
      // Der nächste Status-Abruf holt den Stand nach.
    }
    return ok;
  }, [t]);

  const value = useMemo<NetShield | null>(() => {
    if (!data) return null;
    return {
      ...data,
      events,
      history,
      companies,
      isPreview: !isTauriRuntime(),
      programNames: new Map(data.profiles.flatMap((p) => p.processes.map((exe) => [exe, p.name]))),
      run,
      saveSettings: (patch, done) =>
        run(
          () =>
            desktopApi.updateSettings({
              ...data.config.settings,
              auto_start_windows: data.autostart,
              ...patch,
            }),
          done
        ),
    };
  }, [data, events, history, companies, run]);

  if (!value) return fallback(error, () => void start());
  return <Context.Provider value={value}>{children}</Context.Provider>;
}

export function useNetShield(): NetShield {
  const value = useContext(Context);
  if (!value) throw new Error("useNetShield braucht <NetShieldProvider>");
  return value;
}


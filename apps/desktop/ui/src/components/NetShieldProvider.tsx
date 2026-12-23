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
import { notifications } from "@mantine/notifications";
import { desktopApi, isTauriRuntime } from "@/api/client";
import type {
  AppConfig,
  AppProfileState,
  AppSettings,
  AppStatus,
  BypassEntry,
  ChromeIntegrationStatus,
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

type TrafficListener = (batch: TrafficEvent[]) => void;

interface NetShield {
  status: AppStatus;
  config: AppConfig;
  profiles: AppProfileState[];
  bypass: BypassEntry[];
  events: TrafficEvent[];
  history: Minute[];
  autostart: boolean;
  chrome: ChromeIntegrationStatus;
  isPreview: boolean;
  /** Dateiname zu Programmname, aus dem App-Katalog. */
  programNames: Map<string, string>;
  onTraffic: (listener: TrafficListener) => () => void;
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

type Loaded = Pick<NetShield, "status" | "config" | "profiles" | "bypass" | "autostart" | "chrome">;

async function load(): Promise<Loaded> {
  const [status, config, profiles, bypass, autostart, chrome] = await Promise.all([
    desktopApi.getStatus(),
    desktopApi.getConfig(),
    desktopApi.listAppProfiles(),
    desktopApi.listBypassEntries(),
    desktopApi.getAutostartEnabled(),
    desktopApi.getChromeStatus(),
  ]);
  return { status, config, profiles, bypass, autostart, chrome };
}

const text = (err: unknown) => (err instanceof Error ? err.message : String(err));

export function NetShieldProvider({
  children,
  fallback,
}: PropsWithChildren<{ fallback: (error: string | null, retry: () => void) => React.ReactNode }>) {
  const [data, setData] = useState<Loaded | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [events, setEvents] = useState<TrafficEvent[]>([]);
  const [history, setHistory] = useState<Minute[]>([]);
  const listeners = useRef(new Set<TrafficListener>());

  const start = useCallback(async () => {
    setError(null);
    try {
      const [loaded, recent] = await Promise.all([load(), desktopApi.getRecentEvents(MAX_EVENTS)]);
      setData(loaded);
      setEvents(recent);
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
      listeners.current.forEach((fn) => fn(batch));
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
      if (done) notifications.show({ message: done, color: "mint" });
    } catch (err) {
      ok = false;
      notifications.show({
        title: "Das hat nicht geklappt",
        message: text(err),
        color: "coral",
        autoClose: 9000,
      });
    }
    try {
      setData(await load());
    } catch {
      // Der nächste Status-Abruf holt den Stand nach.
    }
    return ok;
  }, []);

  const value = useMemo<NetShield | null>(() => {
    if (!data) return null;
    return {
      ...data,
      events,
      history,
      isPreview: !isTauriRuntime(),
      programNames: new Map(data.profiles.flatMap((p) => p.processes.map((exe) => [exe, p.name]))),
      onTraffic: (listener) => {
        listeners.current.add(listener);
        return () => void listeners.current.delete(listener);
      },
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
  }, [data, events, history, run]);

  if (!value) return fallback(error, () => void start());
  return <Context.Provider value={value}>{children}</Context.Provider>;
}

export function useNetShield(): NetShield {
  const value = useContext(Context);
  if (!value) throw new Error("useNetShield braucht <NetShieldProvider>");
  return value;
}


import type { Texts } from "@/i18n";
import type { FilterListEntry, TrafficEvent } from "@/types/contracts";

/** Bekannte Browser, damit überall ein lesbarer Name statt eines Dateinamens steht. */
const BROWSERS: Record<string, string> = {
  "chrome.exe": "Google Chrome",
  "msedge.exe": "Microsoft Edge",
  "msedgewebview2.exe": "Edge WebView",
  "firefox.exe": "Firefox",
  "brave.exe": "Brave",
  "opera.exe": "Opera",
  "vivaldi.exe": "Vivaldi",
};

/** Lesbarer Name; ohne bekanntes Programm bleibt der Dateiname, ohne Dateiname `null`. */
export function programName(process: string | null, names: Map<string, string>): string | null {
  if (!process) return null;
  return BROWSERS[process] ?? names.get(process) ?? process;
}

/** Übersetzt den technischen Grund in einen Satz, den man ohne Vorwissen versteht. */
export function reason(ev: TrafficEvent, lists: FilterListEntry[], t: Texts["reason"]): string {
  const rule = ev.matched_rule ?? "";
  if (ev.disposition === "blocked") {
    if (ev.list_id?.startsWith("user-")) return t.userBlocked;
    const list = lists.find((l) => l.id === ev.list_id)?.name;
    return list ? t.list(list) : t.someList;
  }
  if (ev.disposition === "error") return t.error;
  if (ev.disposition === "paused_allow") return t.paused;
  if (rule.startsWith("app:")) return t.app(rule.slice(4));
  if (ev.disposition === "bypassed") return t.exception;
  switch (rule) {
    case "not_a_browser":
      return t.notBrowser;
    case "ca_missing":
      return t.noCert;
    case "inspection_off":
      return t.inspectionOff;
    case "auto_pinning_fallback":
      return t.ownCheck;
    case "not_tls":
      return t.notWeb;
  }
  if (ev.list_id?.startsWith("user-")) return t.userAllowed;
  return ev.cosmetic_applied ? t.cleaned : t.clean;
}

/** Macht aus Eingaben wie `https://www.Beispiel.de/pfad` die reine Adresse. */
export function cleanDomain(input: string): string {
  return input
    .trim()
    .toLowerCase()
    .replace(/^[a-z]+:\/\//, "")
    .replace(/[/?#].*$/, "")
    .replace(/:\d+$/, "")
    .replace(/^\*\./, "");
}

export const isDomain = (value: string) => /^[a-z0-9äöüß-]+(\.[a-z0-9äöüß-]+)+$/.test(value);

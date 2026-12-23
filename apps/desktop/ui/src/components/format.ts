import type { FilterListEntry, TrafficDisposition, TrafficEvent } from "@/types/contracts";

export const num = (n: number) => n.toLocaleString("de-DE");

export const time = (iso: string, seconds = false) =>
  new Date(iso).toLocaleTimeString("de-DE", {
    hour: "2-digit",
    minute: "2-digit",
    second: seconds ? "2-digit" : undefined,
  });

export function ago(iso: string): string {
  const minutes = Math.round((Date.now() - new Date(iso).getTime()) / 60_000);
  if (minutes < 1) return "gerade eben";
  if (minutes < 60) return `vor ${minutes} Min.`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `vor ${hours} Std.`;
  const days = Math.round(hours / 24);
  return days === 1 ? "gestern" : `vor ${days} Tagen`;
}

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

export function programName(process: string | null, names: Map<string, string>): string {
  if (!process) return "Unbekanntes Programm";
  return BROWSERS[process] ?? names.get(process) ?? process;
}

export const OUTCOME: Record<TrafficDisposition, { label: string; color: string }> = {
  blocked: { label: "Abgefangen", color: "coral" },
  allowed: { label: "Durchgelassen", color: "iris" },
  bypassed: { label: "Nicht angetastet", color: "gray" },
  paused_allow: { label: "Pause", color: "honey" },
  error: { label: "Fehlgeschlagen", color: "gray" },
};

/** Übersetzt den technischen Grund in einen Satz, den man ohne Vorwissen versteht. */
export function reason(ev: TrafficEvent, lists: FilterListEntry[]): string {
  const rule = ev.matched_rule ?? "";
  if (ev.disposition === "blocked") {
    if (ev.list_id?.startsWith("user-")) return "Du hast diese Adresse gesperrt.";
    const list = lists.find((l) => l.id === ev.list_id)?.name;
    return list ? `Steht auf der Filterliste „${list}“.` : "Steht auf einer Filterliste.";
  }
  if (ev.disposition === "error") return "Der Server war nicht erreichbar.";
  if (ev.disposition === "paused_allow") return "Der Schutz war in diesem Moment pausiert.";
  if (rule.startsWith("app:")) return `Gehört zu „${rule.slice(4)}“ und wird in Ruhe gelassen.`;
  if (ev.disposition === "bypassed") return "Für diese Adresse gilt eine Ausnahme.";
  switch (rule) {
    case "not_a_browser":
      return "Kein Browser: Adresse geprüft, Inhalt nicht angesehen.";
    case "ca_missing":
      return "Nur die Adresse geprüft, weil das Zertifikat noch fehlt.";
    case "inspection_off":
      return "Nur die Adresse geprüft, weil die HTTPS-Prüfung aus ist.";
    case "auto_pinning_fallback":
      return "Das Programm prüft Zertifikate selbst, deshalb nur die Adresse geprüft.";
    case "not_tls":
      return "Keine verschlüsselte Webverbindung, unverändert durchgeleitet.";
  }
  if (ev.list_id?.startsWith("user-")) return "Du hast diese Adresse erlaubt.";
  return ev.cosmetic_applied
    ? "Keine Werbung erkannt, leere Werbeflächen ausgeblendet."
    : "Keine Werbung und kein Tracking erkannt.";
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

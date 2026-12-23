"use client";

import { createContext, useContext, useEffect, useMemo, useState, type PropsWithChildren } from "react";
import { desktopApi } from "@/api/client";
import { de, type Texts } from "./de";
import { en } from "./en";
import { es } from "./es";
import { fr } from "./fr";
import { pl } from "./pl";
import { tr } from "./tr";

export type { Texts };

/** Reihenfolge und Eigennamen für die Sprachauswahl. */
export const LANGUAGES = { de: "Deutsch", en: "English", fr: "Français", es: "Español", pl: "Polski", tr: "Türkçe" };
export type Language = keyof typeof LANGUAGES;

const TEXTS: Record<Language, Texts> = { de, en, fr, es, pl, tr };
const STORAGE_KEY = "netshield-language";
const isLanguage = (value: string | null): value is Language => !!value && value in LANGUAGES;

/** Gespeicherte Wahl, sonst die Sprache von Windows, sonst Englisch. */
function detect(): Language {
  const saved = localStorage.getItem(STORAGE_KEY);
  if (isLanguage(saved)) return saved;
  return navigator.languages.map((l) => l.slice(0, 2).toLowerCase()).find(isLanguage) ?? "en";
}

interface I18n {
  t: Texts;
  language: Language;
  setLanguage: (language: Language) => void;
  num: (n: number) => string;
  percent: (share: number) => string;
  time: (iso: string, seconds?: boolean) => string;
  ago: (iso: string) => string;
}

const Context = createContext<I18n | null>(null);

export function LanguageProvider({ children }: PropsWithChildren) {
  // Erst nach dem Laden bekannt; bis dahin bleibt die Seite leer statt kurz falsch beschriftet.
  const [language, setState] = useState<Language | null>(null);
  useEffect(() => setState(detect()), []);
  useEffect(() => {
    if (!language) return;
    document.documentElement.lang = language;
    void desktopApi.setLanguage(language).catch(() => undefined);
  }, [language]);

  const value = useMemo<I18n | null>(() => {
    if (!language) return null;
    const relative = new Intl.RelativeTimeFormat(language, { numeric: "auto", style: "short" });
    return {
      t: TEXTS[language],
      language,
      setLanguage: (next) => {
        localStorage.setItem(STORAGE_KEY, next);
        setState(next);
      },
      num: (n) => n.toLocaleString(language),
      percent: (share) => share.toLocaleString(language, { style: "percent", maximumFractionDigits: 0 }),
      time: (iso, seconds = false) =>
        new Date(iso).toLocaleTimeString(language, {
          hour: "2-digit",
          minute: "2-digit",
          second: seconds ? "2-digit" : undefined,
        }),
      ago: (iso) => {
        const minutes = Math.round((Date.now() - new Date(iso).getTime()) / 60_000);
        if (minutes < 60) return relative.format(-minutes, "minute");
        const hours = Math.round(minutes / 60);
        return hours < 24 ? relative.format(-hours, "hour") : relative.format(-Math.round(hours / 24), "day");
      },
    };
  }, [language]);

  return value && <Context.Provider value={value}>{children}</Context.Provider>;
}

export function useI18n(): I18n {
  const value = useContext(Context);
  if (!value) throw new Error("useI18n braucht <LanguageProvider>");
  return value;
}

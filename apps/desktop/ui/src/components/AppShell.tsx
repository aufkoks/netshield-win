"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import type { PropsWithChildren } from "react";
import { Button, Kbd, Loader, Text, Title, UnstyledButton } from "@mantine/core";
import { Spotlight, spotlight } from "@mantine/spotlight";
import {
  IconActivity,
  IconApps,
  IconFilter,
  IconHome,
  IconRoadSign,
  IconSearch,
  IconSettings,
} from "@tabler/icons-react";
import { NetShieldLogo } from "@/components/NetShieldLogo";
import { NetShieldProvider, useNetShield } from "@/components/NetShieldProvider";
import classes from "./AppShell.module.css";

const NAV = [
  { href: "/", label: "Übersicht", hint: "Schutz an, aus oder pausieren", icon: IconHome },
  { href: "/programme/", label: "Programme", hint: "Spiele, Chats und Launcher ausnehmen", icon: IconApps },
  { href: "/aktivitaet/", label: "Aktivität", hint: "Alle Anfragen live ansehen", icon: IconActivity },
  { href: "/filterlisten/", label: "Filterlisten", hint: "Was abgefangen wird", icon: IconFilter },
  { href: "/regeln/", label: "Eigene Regeln", hint: "Adressen erlauben oder sperren", icon: IconRoadSign },
  { href: "/einstellungen/", label: "Einstellungen", hint: "Zertifikat, Browser, Updates, Hilfe", icon: IconSettings },
];

const STATE = {
  running: { label: "Schutz ist an", color: "var(--mantine-color-mint-5)" },
  paused: { label: "Schutz pausiert", color: "var(--mantine-color-honey-4)" },
  stopped: { label: "Schutz ist aus", color: "var(--mantine-color-gray-6)" },
};

function Frame({ children }: PropsWithChildren) {
  const { status, profiles, isPreview } = useNetShield();
  const path = usePathname();
  const router = useRouter();
  const state = STATE[status.mode.state];

  return (
    <div className={classes.shell}>
      <a href="#inhalt" className={classes.skip}>
        Zum Inhalt springen
      </a>
      <aside className={classes.side}>
        <div className={classes.brand}>
          <NetShieldLogo size={30} />
          <span>NetShieldWin</span>
        </div>
        <UnstyledButton className={classes.search} onClick={spotlight.open}>
          <IconSearch size={17} aria-hidden />
          <span>Suchen</span>
          <Kbd size="xs">Strg K</Kbd>
        </UnstyledButton>
        <nav aria-label="Hauptnavigation" className={classes.nav}>
          {NAV.map(({ href, label, icon: Icon }) => (
            <Link
              key={href}
              href={href}
              className={classes.link}
              aria-current={(href === "/" ? path === "/" : path.startsWith(href.slice(0, -1))) ? "page" : undefined}
            >
              <Icon size={20} stroke={1.8} aria-hidden />
              {label}
            </Link>
          ))}
        </nav>
        <div className={classes.foot}>
          <span className={classes.state} role="status">
            <span className={classes.dot} style={{ background: state.color }} />
            {state.label}
          </span>
          <Text size="xs" c="dimmed">
            Version {process.env.NEXT_PUBLIC_APP_VERSION}
            {isPreview && " (Vorschau mit Beispieldaten)"}
          </Text>
        </div>
      </aside>
      <main id="inhalt" className={classes.main} tabIndex={-1}>
        <div className={classes.content}>{children}</div>
      </main>
      <Spotlight
        limit={8}
        scrollable
        shortcut={["mod + K"]}
        nothingFound="Nichts gefunden"
        searchProps={{
          placeholder: "Seite oder Programm suchen",
          leftSection: <IconSearch size={18} />,
          "aria-label": "Suchen",
        }}
        actions={[
          ...NAV.map(({ href, label, hint, icon: Icon }) => ({
            id: href,
            label,
            description: hint,
            leftSection: <Icon size={20} />,
            onClick: () => router.push(href),
          })),
          ...profiles.map((p) => ({
            id: p.id,
            label: p.name,
            description: p.enabled ? "Wird in Ruhe gelassen" : "Wird gefiltert",
            leftSection: <IconApps size={20} />,
            onClick: () => router.push(`/programme/?q=${encodeURIComponent(p.name)}`),
          })),
        ]}
      />
    </div>
  );
}

function Start({ error, retry }: { error: string | null; retry: () => void }) {
  return (
    <div className={classes.start}>
      <NetShieldLogo size={64} />
      {error ? (
        <>
          <Title order={1}>NetShieldWin antwortet nicht</Title>
          <Text c="dimmed" maw={460}>
            Schließe das Programm über das Symbol neben der Uhr und starte es neu. Meldung: {error}
          </Text>
          <Button onClick={retry}>Erneut versuchen</Button>
        </>
      ) : (
        <Loader size="sm" aria-label="Wird geladen" />
      )}
    </div>
  );
}

export function AppShell({ children }: PropsWithChildren) {
  return (
    <NetShieldProvider fallback={(error, retry) => <Start error={error} retry={retry} />}>
      <Frame>{children}</Frame>
    </NetShieldProvider>
  );
}

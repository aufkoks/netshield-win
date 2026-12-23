"use client";

import { useSearchParams } from "next/navigation";
import { Suspense, useEffect, useMemo, useState } from "react";
import { Button, Chip, Group, Modal, Switch, Text, TextInput, Title, UnstyledButton } from "@mantine/core";
import {
  IconBriefcase,
  IconBuildingBank,
  IconCode,
  IconCreditCard,
  IconDeviceGamepad2,
  IconDeviceTv,
  IconDownload,
  IconKey,
  IconMessage,
  IconMusic,
  IconSearch,
  IconShieldCheck,
  IconBrandWindows,
  type Icon,
} from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { num, programName } from "@/components/format";
import { useNetShield } from "@/components/NetShieldProvider";
import { Empty, PageHead, Row, Rows, Section } from "@/components/ui";
import type { AppProfileState } from "@/types/contracts";
import classes from "./ProgramsView.module.css";

const CATEGORIES: [string, string, Icon][] = [
  ["games", "Spiele", IconDeviceGamepad2],
  ["anticheat", "Anti-Cheat", IconShieldCheck],
  ["launchers", "Spiele-Launcher", IconDownload],
  ["communication", "Chat und Telefonie", IconMessage],
  ["streaming", "Streaming", IconDeviceTv],
  ["music", "Musik", IconMusic],
  ["work", "Arbeit und Cloud", IconBriefcase],
  ["developer", "Entwicklung", IconCode],
  ["banking", "Banken", IconBuildingBank],
  ["payment", "Bezahlen", IconCreditCard],
  ["security", "Anmeldung und Sicherheit", IconKey],
  ["system", "Windows und Treiber", IconBrandWindows],
];

function matches(p: AppProfileState, query: string): boolean {
  return [p.name, ...p.processes, ...p.domains].some((v) => v.toLowerCase().includes(query));
}

/** Programme ohne Profil, von denen in letzter Zeit etwas abgefangen wurde. */
function Unknown() {
  const { events, profiles, programNames, bypass, run } = useNetShield();
  const [busy, setBusy] = useState<string | null>(null);
  const programs = useMemo(() => {
    const own = new Set(bypass.filter((b) => b.enabled).map((b) => b.pattern));
    const seen = new Map<string, Set<string>>();
    for (const ev of events) {
      if (ev.disposition !== "blocked" || !ev.process || own.has(ev.host)) continue;
      // Browser haben einen Klarnamen, bekannte Programme stehen im Katalog.
      if (programName(ev.process, programNames) !== ev.process) continue;
      seen.set(ev.process, (seen.get(ev.process) ?? new Set()).add(ev.host));
    }
    return [...seen].slice(0, 5);
  }, [events, bypass, programNames, profiles]);

  if (!programs.length) return null;
  return (
    <Section
      title="Macht eines davon Probleme?"
      hint="Bei diesen Programmen wurde gerade etwas abgefangen. Läuft alles, musst du nichts tun."
    >
      <Rows>
        {programs.map(([process, hosts]) => (
          <Row
            key={process}
            title={process}
            hint={`Abgefangen: ${[...hosts].slice(0, 3).join(", ")}${hosts.size > 3 ? ` und ${hosts.size - 3} weitere` : ""}`}
          >
            <Button
              variant="default"
              loading={busy === process}
              onClick={async () => {
                setBusy(process);
                await run(async () => {
                  for (const host of hosts) await desktopApi.addBypassDomain(host);
                }, `${process} darf diese Adressen jetzt laden`);
                setBusy(null);
              }}
            >
              Adressen freigeben
            </Button>
          </Row>
        ))}
      </Rows>
    </Section>
  );
}

function Programs() {
  const { profiles, run } = useNetShield();
  const params = useSearchParams().get("q") ?? "";
  const [query, setQuery] = useState(params);
  const [category, setCategory] = useState("all");
  const [open, setOpen] = useState<AppProfileState | null>(null);
  useEffect(() => setQuery(params), [params]);

  const needle = query.trim().toLowerCase();
  const found = profiles.filter(
    (p) => (category === "all" || p.category === category) && (!needle || matches(p, needle))
  );
  const active = profiles.filter((p) => p.enabled).length;

  const toggle = (p: AppProfileState, enabled: boolean) =>
    run(
      () => desktopApi.setAppProfileEnabled(p.id, enabled),
      enabled ? `${p.name} wird in Ruhe gelassen` : `${p.name} wird ab jetzt gefiltert`
    );

  return (
    <>
      <PageHead title="Programme">
        NetShieldWin filtert Browser vollständig. Die Programme hier lässt es komplett in Ruhe, damit Spiele,
        Chats und Banking ohne Störung laufen. {num(active)} von {num(profiles.length)} sind eingeschaltet.
      </PageHead>
      <div className={classes.filter}>
        <TextInput
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
          placeholder="Programm, Datei oder Adresse suchen"
          aria-label="Programme durchsuchen"
          leftSection={<IconSearch size={18} />}
          size="md"
        />
        <Chip.Group value={category} onChange={(v) => setCategory(v as string)}>
          <Group gap={8}>
            <Chip value="all">
              Alle
            </Chip>
            {CATEGORIES.map(([id, label]) => (
              <Chip key={id} value={id}>
                {label}
              </Chip>
            ))}
          </Group>
        </Chip.Group>
      </div>

      {!needle && category === "all" && <Unknown />}

      {CATEGORIES.map(([id, label, CategoryIcon]) => {
        const items = found.filter((p) => p.category === id);
        if (!items.length) return null;
        return (
          <Section
            key={id}
            title={label}
            hint={id === "anticheat" ? "Am besten eingeschaltet lassen: Diese Dienste beenden sonst dein Spiel." : undefined}
          >
            <div className={classes.grid}>
              {items.map((p) => (
                <div key={p.id} className={classes.app} data-off={!p.enabled || undefined}>
                  <UnstyledButton className={classes.name} onClick={() => setOpen(p)}>
                    <CategoryIcon size={20} stroke={1.7} aria-hidden />
                    <span>{p.name}</span>
                  </UnstyledButton>
                  <Switch
                    checked={p.enabled}
                    onChange={(e) => toggle(p, e.currentTarget.checked)}
                    aria-label={`${p.name} in Ruhe lassen`}
                  />
                </div>
              ))}
            </div>
          </Section>
        );
      })}
      {!found.length && (
        <Empty title="Dieses Programm kennt NetShieldWin noch nicht">
          Meistens läuft es trotzdem, denn außerhalb des Browsers werden nur bekannte Werbeadressen
          abgefangen. Fehlt doch etwas, nimm die Adresse unter „Eigene Regeln“ aus.
        </Empty>
      )}

      <Modal opened={!!open} onClose={() => setOpen(null)} title={<Title order={2}>{open?.name}</Title>} size="lg">
        {open && (
          <>
            <Text c="dimmed">
              Ist der Schalter an, verbinden sich diese Programme und Adressen so, als gäbe es
              NetShieldWin nicht.
            </Text>
            {open.processes.length > 0 && (
              <>
                <Title order={3} mt="lg" mb={4}>
                  Programmdateien
                </Title>
                <Text className={classes.values}>{open.processes.join(", ")}</Text>
              </>
            )}
            <Title order={3} mt="lg" mb={4}>
              Adressen mit allen Unteradressen
            </Title>
            <Text className={classes.values}>{open.domains.join(", ") || "Keine"}</Text>
          </>
        )}
      </Modal>
    </>
  );
}

export function ProgramsView() {
  return (
    <Suspense>
      <Programs />
    </Suspense>
  );
}

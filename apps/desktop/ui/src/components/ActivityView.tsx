"use client";

import { useSearchParams } from "next/navigation";
import { Suspense, useEffect, useMemo, useState } from "react";
import { Badge, Button, Drawer, Group, SegmentedControl, Stack, Text, TextInput, Title, UnstyledButton } from "@mantine/core";
import { IconBan, IconCheck, IconFeather, IconPlayerPause, IconPlayerPlay, IconSearch } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { num, OUTCOME, programName, reason, time } from "@/components/format";
import { useNetShield } from "@/components/NetShieldProvider";
import { Empty, PageHead } from "@/components/ui";
import type { TrafficDisposition, TrafficEvent } from "@/types/contracts";
import classes from "./ActivityView.module.css";

const FILTERS: { value: string; label: string; shows: TrafficDisposition[] }[] = [
  { value: "all", label: "Alle", shows: [] },
  { value: "blocked", label: "Abgefangen", shows: ["blocked"] },
  { value: "allowed", label: "Durchgelassen", shows: ["allowed", "paused_allow"] },
  { value: "bypassed", label: "Nicht angetastet", shows: ["bypassed"] },
  { value: "error", label: "Fehler", shows: ["error"] },
];
const VISIBLE = 150;

function Activity() {
  const { events: live, config, programNames, run } = useNetShield();
  const params = useSearchParams().get("q") ?? "";
  const [query, setQuery] = useState(params);
  const [filter, setFilter] = useState("all");
  const [frozen, setFrozen] = useState<TrafficEvent[] | null>(null);
  const [open, setOpen] = useState<TrafficEvent | null>(null);
  useEffect(() => setQuery(params), [params]);

  const events = frozen ?? live;
  const found = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const { shows } = FILTERS.find((f) => f.value === filter)!;
    return events.filter(
      (ev) =>
        (!shows.length || shows.includes(ev.disposition)) &&
        (!needle ||
          ev.url.toLowerCase().includes(needle) ||
          programName(ev.process, programNames).toLowerCase().includes(needle))
    );
  }, [events, query, filter, programNames]);

  const act = async (action: (host: string) => Promise<unknown>, done: string) => {
    if (open && (await run(() => action(open.host), `${open.host} ${done}`))) setOpen(null);
  };

  return (
    <>
      <PageHead
        title="Aktivität"
        action={
          <Button
            variant={frozen ? "filled" : "default"}
            leftSection={frozen ? <IconPlayerPlay size={18} /> : <IconPlayerPause size={18} />}
            onClick={() => setFrozen(frozen ? null : live)}
          >
            {frozen ? "Weiterlaufen lassen" : "Liste anhalten"}
          </Button>
        }
      >
        Die letzten Anfragen deines PCs. Nichts davon verlässt den Rechner, und nach einem Neustart ist die
        Liste leer.
      </PageHead>
      <Group gap={12} mb={16}>
        <TextInput
          flex="1 1 240px"
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
          placeholder="Adresse oder Programm suchen"
          aria-label="Aktivität durchsuchen"
          leftSection={<IconSearch size={18} />}
        />
        <SegmentedControl
          value={filter}
          onChange={setFilter}
          data={FILTERS.map(({ value, label }) => ({ value, label }))}
          aria-label="Nach Ergebnis filtern"
        />
      </Group>
      <div className={classes.list}>
        {found.slice(0, VISIBLE).map((ev) => (
          <UnstyledButton key={ev.id} className={classes.item} onClick={() => setOpen(ev)}>
            <span className={classes.time}>{time(ev.timestamp, true)}</span>
            <span className={classes.host}>{ev.host}</span>
            <span className={classes.program}>{programName(ev.process, programNames)}</span>
            <Badge variant="light" color={OUTCOME[ev.disposition].color} tt="none" className={classes.badge}>
              {OUTCOME[ev.disposition].label}
            </Badge>
          </UnstyledButton>
        ))}
        {!found.length && (
          <Empty title={events.length ? "Kein Treffer" : "Noch keine Anfragen"}>
            {events.length
              ? "Ändere den Suchbegriff oder zeige wieder alle Ergebnisse an."
              : "Öffne eine Webseite. Jede Anfrage erscheint sofort hier."}
          </Empty>
        )}
      </div>
      {found.length > VISIBLE && (
        <Text size="sm" c="dimmed" mt={12}>
          Die neuesten {VISIBLE} von {num(found.length)} Treffern. Suche genauer, um ältere zu finden.
        </Text>
      )}

      <Drawer
        opened={!!open}
        onClose={() => setOpen(null)}
        position="right"
        title={<Title order={2}>Anfrage im Detail</Title>}
      >
        {open && (
          <Stack gap="lg">
            <div>
              <Text fw={650} size="lg" className={classes.wrap}>
                {open.host}
              </Text>
              <Text mt={4}>{reason(open, config.filter_lists)}</Text>
            </div>
            <dl className={classes.facts}>
              <dt>Ergebnis</dt>
              <dd>{OUTCOME[open.disposition].label}</dd>
              <dt>Programm</dt>
              <dd>
                {programName(open.process, programNames)}
                {open.process && programName(open.process, programNames) !== open.process && ` (${open.process})`}
              </dd>
              <dt>Uhrzeit</dt>
              <dd>{time(open.timestamp, true)}</dd>
              <dt>Ganze Adresse</dt>
              <dd className={classes.wrap}>{open.url}</dd>
              {open.disposition === "blocked" && open.matched_rule && (
                <>
                  <dt>Filterregel</dt>
                  <dd className={classes.wrap}>{open.matched_rule}</dd>
                </>
              )}
            </dl>
            <Stack gap={8}>
              <Text fw={600}>Künftig bei dieser Adresse</Text>
              <Button
                variant="default"
                justify="flex-start"
                leftSection={<IconCheck size={18} />}
                onClick={() => act(desktopApi.allowDomain, "ist jetzt erlaubt")}
              >
                Immer erlauben
              </Button>
              <Button
                variant="default"
                justify="flex-start"
                leftSection={<IconBan size={18} />}
                onClick={() => act(desktopApi.blockDomain, "ist jetzt gesperrt")}
              >
                Immer sperren
              </Button>
              <Button
                variant="default"
                justify="flex-start"
                leftSection={<IconFeather size={18} />}
                onClick={() => act(desktopApi.addBypassDomain, "wird nicht mehr angetastet")}
              >
                Nicht antasten
              </Button>
              <Text size="sm" c="dimmed">
                „Nicht antasten“ hilft, wenn eine Seite oder ein Programm nicht richtig lädt. Es gilt ab der
                nächsten Verbindung.
              </Text>
            </Stack>
          </Stack>
        )}
      </Drawer>
    </>
  );
}

export function ActivityView() {
  return (
    <Suspense>
      <Activity />
    </Suspense>
  );
}

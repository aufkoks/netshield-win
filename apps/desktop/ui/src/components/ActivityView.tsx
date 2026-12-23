"use client";

import { useMemo, useState } from "react";
import { Button, Drawer, SegmentedControl, Stack, Text, TextInput, Title, UnstyledButton } from "@mantine/core";
import {
  IconAlertTriangle,
  IconArrowRight,
  IconBan,
  IconCheck,
  IconPlayerPause,
  IconPlayerPlay,
  IconSearch,
  type Icon,
} from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { programName, reason } from "@/components/format";
import { useNetShield } from "@/components/NetShieldProvider";
import { Card, Empty, PageHead } from "@/components/ui";
import { useI18n } from "@/i18n";
import type { TrafficDisposition, TrafficEvent } from "@/types/contracts";
import classes from "./ActivityView.module.css";

const FILTERS: Record<string, TrafficDisposition[]> = {
  all: ["blocked", "allowed", "paused_allow", "bypassed", "error"],
  blocked: ["blocked"],
  allowed: ["allowed", "paused_allow"],
  bypassed: ["bypassed"],
  error: ["error"],
};
const ICONS: Record<TrafficDisposition, Icon> = {
  blocked: IconBan,
  allowed: IconCheck,
  paused_allow: IconPlayerPause,
  bypassed: IconArrowRight,
  error: IconAlertTriangle,
};
const VISIBLE = 150;

function Outcome({ value }: { value: TrafficDisposition }) {
  const { t } = useI18n();
  const OutcomeIcon = ICONS[value];
  return (
    <span className={classes.outcome} data-outcome={value}>
      <OutcomeIcon size={18} stroke={2.1} aria-hidden />
      {t.outcome[value]}
    </span>
  );
}

export function ActivityView() {
  const { events: live, config, programNames, run } = useNetShield();
  const { t, num, time } = useI18n();
  const a = t.activity;
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState("all");
  const [frozen, setFrozen] = useState<TrafficEvent[] | null>(null);
  const [open, setOpen] = useState<TrafficEvent | null>(null);

  const events = frozen ?? live;
  const program = (ev: TrafficEvent) => programName(ev.process, programNames) ?? a.unknown;
  const found = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return events.filter(
      (ev) =>
        FILTERS[filter].includes(ev.disposition) &&
        (!needle ||
          ev.url.toLowerCase().includes(needle) ||
          programName(ev.process, programNames)?.toLowerCase().includes(needle))
    );
  }, [events, query, filter, programNames]);

  const act = async (action: (host: string) => Promise<unknown>, done: (host: string) => string) => {
    if (open && (await run(() => action(open.host), done(open.host)))) setOpen(null);
  };

  return (
    <>
      <PageHead
        title={t.nav.activity}
        action={
          <Button
            leftSection={frozen ? <IconPlayerPlay size={19} /> : <IconPlayerPause size={19} />}
            onClick={() => setFrozen(frozen ? null : live)}
          >
            {frozen ? a.unfreeze : a.freeze}
          </Button>
        }
      >
        {a.intro}
      </PageHead>
      <div className={classes.filter}>
        <TextInput
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
          placeholder={a.search}
          aria-label={a.search}
          leftSection={<IconSearch size={19} />}
        />
        <SegmentedControl
          value={filter}
          onChange={setFilter}
          aria-label={a.filter}
          data={[
            { value: "all", label: a.all },
            { value: "blocked", label: t.outcome.blocked },
            { value: "allowed", label: t.outcome.allowed },
            { value: "bypassed", label: t.outcome.bypassed },
            { value: "error", label: t.outcome.error },
          ]}
        />
      </div>
      <Card className={classes.list}>
        {found.slice(0, VISIBLE).map((ev) => (
          <UnstyledButton key={ev.id} className={classes.item} onClick={() => setOpen(ev)}>
            <span className={classes.quiet}>{time(ev.timestamp, true)}</span>
            <span className={classes.host}>{ev.host}</span>
            <span className={classes.quiet}>{program(ev)}</span>
            <Outcome value={ev.disposition} />
          </UnstyledButton>
        ))}
        {!found.length && (
          <Empty title={events.length ? a.noMatch : a.empty}>{events.length ? a.noMatchHint : a.emptyHint}</Empty>
        )}
      </Card>
      {found.length > VISIBLE && (
        <Text size="sm" c="dimmed" mt={12} mx={6}>
          {a.more(num(VISIBLE), num(found.length))}
        </Text>
      )}

      <Drawer
        opened={!!open}
        onClose={() => setOpen(null)}
        position="right"
        closeButtonProps={{ "aria-label": t.close }}
        title={<Title order={2}>{a.details}</Title>}
      >
        {open && (
          <Stack gap="lg">
            <div>
              <Text fw={700} size="lg" className={classes.wrap}>
                {open.host}
              </Text>
              <Text mt={4}>{reason(open, config.filter_lists, t.reason)}</Text>
            </div>
            <dl className={classes.facts}>
              <dt>{a.result}</dt>
              <dd>
                <Outcome value={open.disposition} />
              </dd>
              <dt>{a.program}</dt>
              <dd className={classes.wrap}>
                {program(open)}
                {open.process && program(open) !== open.process && ` (${open.process})`}
              </dd>
              <dt>{t.home.time}</dt>
              <dd>{time(open.timestamp, true)}</dd>
              <dt>{a.fullUrl}</dt>
              <dd className={classes.wrap}>{open.url}</dd>
              {open.disposition === "blocked" && open.matched_rule && (
                <>
                  <dt>{a.rule}</dt>
                  <dd className={classes.wrap}>{open.matched_rule}</dd>
                </>
              )}
            </dl>
            <Stack gap={8}>
              <Text fw={650}>{a.future}</Text>
              {(
                [
                  [IconCheck, a.allow, desktopApi.allowDomain, t.rules.allowed],
                  [IconBan, a.block, desktopApi.blockDomain, t.rules.blocked],
                  [IconArrowRight, t.rules.leave, desktopApi.addBypassDomain, t.rules.left],
                ] as const
              ).map(([ActionIcon, label, action, done]) => (
                <Button
                  key={label}
                  justify="flex-start"
                  leftSection={<ActionIcon size={19} />}
                  onClick={() => act(action, done)}
                >
                  {label}
                </Button>
              ))}
              <Text size="sm" c="dimmed">
                {a.leaveHint}
              </Text>
            </Stack>
          </Stack>
        )}
      </Drawer>
    </>
  );
}

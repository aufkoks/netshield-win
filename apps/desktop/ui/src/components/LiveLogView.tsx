"use client";

import { useEffect, useMemo, useState } from "react";
import {
  ActionIcon,
  Badge,
  Box,
  Button,
  Card,
  Center,
  Group,
  SegmentedControl,
  Stack,
  Table,
  Text,
  TextInput,
  Title,
  Tooltip,
} from "@mantine/core";
import {
  IconBan,
  IconCheck,
  IconLock,
  IconLockOpen,
  IconPlayerPause,
  IconPlayerPlay,
  IconSearch,
  IconSparkles,
  IconTrash,
} from "@tabler/icons-react";
import type { TrafficDisposition, TrafficEvent } from "@/types/contracts";
import layoutClasses from "@/styles/layout.module.css";

interface LiveLogViewProps {
  events: TrafficEvent[];
  initialQuery?: string;
  streamPaused: boolean;
  onToggleStreamPaused: () => void;
  onClearView: () => void;
  onQuickAllow: (domain: string) => Promise<void>;
  onQuickBlock: (domain: string) => Promise<void>;
  onAddBypass: (domain: string) => Promise<void>;
}

type FilterTab = "all" | "blocked" | "allowed" | "bypassed" | "other";

function formatTime(iso: string): string {
  try {
    return new Date(iso).toLocaleTimeString("de-DE", {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return iso;
  }
}

function dispositionBadge(d: TrafficDisposition) {
  const styles = {
    root: { flexShrink: 0, overflow: "visible" as const },
    label: { overflow: "visible" as const, textOverflow: "clip" as const },
  };
  switch (d) {
    case "blocked":
      return (
        <Badge color="red" variant="light" size="sm" styles={styles}>
          Blockiert
        </Badge>
      );
    case "allowed":
      return (
        <Badge color="teal" variant="light" size="sm" styles={styles}>
          Erlaubt
        </Badge>
      );
    case "bypassed":
      return (
        <Badge color="blue" variant="light" size="sm" styles={styles}>
          Bypassed
        </Badge>
      );
    case "paused_allow":
      return (
        <Badge color="yellow" variant="light" size="sm" styles={styles}>
          Pausiert
        </Badge>
      );
    case "error":
      return (
        <Badge color="orange" variant="light" size="sm" styles={styles}>
          Fehler
        </Badge>
      );
  }
}

export function LiveLogView({
  events,
  initialQuery = "",
  streamPaused,
  onToggleStreamPaused,
  onClearView,
  onQuickAllow,
  onQuickBlock,
  onAddBypass,
}: LiveLogViewProps) {
  const [search, setSearch] = useState(initialQuery);
  const [filter, setFilter] = useState<FilterTab>("all");
  const [busyRow, setBusyRow] = useState<string | null>(null);

  useEffect(() => {
    if (initialQuery) {
      setSearch(initialQuery);
    }
  }, [initialQuery]);

  const filteredEvents = useMemo(() => {
    const q = search.trim().toLowerCase();
    return events.filter((ev) => {
      if (filter === "blocked" && ev.disposition !== "blocked") return false;
      if (filter === "allowed" && ev.disposition !== "allowed") return false;
      if (filter === "bypassed" && ev.disposition !== "bypassed") return false;
      if (
        filter === "other" &&
        ev.disposition !== "paused_allow" &&
        ev.disposition !== "error"
      ) {
        return false;
      }
      if (!q) return true;
      return (
        ev.host.toLowerCase().includes(q) ||
        ev.url.toLowerCase().includes(q) ||
        (ev.matched_rule?.toLowerCase().includes(q) ?? false) ||
        (ev.list_id?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [events, filter, search]);

  const runAction = async (key: string, fn: () => Promise<void>) => {
    setBusyRow(key);
    try {
      await fn();
    } finally {
      setBusyRow(null);
    }
  };

  return (
    <div className={layoutClasses.viewportPage}>
      <Card p="md" style={{ flexShrink: 0 }}>
        <Group justify="space-between" align="center" wrap="wrap" gap="sm">
          <div>
            <Title order={2}>Live-Protokoll</Title>
            <Text size="sm" c="dimmed">
              Echtzeit-Datenstrom über 127.0.0.1 mit 1-Klick-Regeln pro Domain
            </Text>
          </div>

          <Group gap="xs">
            <Badge variant="default" className="tabular-nums">
              {filteredEvents.length} / {events.length} Einträge
            </Badge>
            <Button
              size="xs"
              variant={streamPaused ? "filled" : "light"}
              color={streamPaused ? "yellow" : "gray"}
              leftSection={streamPaused ? <IconPlayerPlay size={14} /> : <IconPlayerPause size={14} />}
              onClick={onToggleStreamPaused}
            >
              {streamPaused ? "Stream fortsetzen" : "Ansicht einfrieren"}
            </Button>
            <Button
              size="xs"
              variant="subtle"
              color="gray"
              leftSection={<IconTrash size={14} />}
              onClick={onClearView}
            >
              Ansicht leeren
            </Button>
          </Group>
        </Group>

        <Group mt="md" gap="sm" wrap="wrap">
          <TextInput
            placeholder="Nach Domain, URL oder Filterregel suchen..."
            leftSection={<IconSearch size={15} />}
            value={search}
            onChange={(e) => setSearch(e.currentTarget.value)}
            style={{ flex: 1, minWidth: 240 }}
          />
          <SegmentedControl
            value={filter}
            onChange={(v) => setFilter(v as FilterTab)}
            data={[
              { label: "Alle", value: "all" },
              { label: "Blockiert", value: "blocked" },
              { label: "Erlaubt", value: "allowed" },
              { label: "Bypassed", value: "bypassed" },
              { label: "Sonstige", value: "other" },
            ]}
          />
        </Group>
      </Card>

      <Card p={0} className={layoutClasses.flexTableCard}>
        {filteredEvents.length === 0 ? (
          <Center py={56}>
            <Stack align="center" gap={6}>
              <Text size="sm" fw={500}>
                Keine passenden Anfragen im Live-Protokoll
              </Text>
              <Text size="xs" c="dimmed">
                Passe den Suchfilter an oder warte auf neuen Netzwerkverkehr.
              </Text>
            </Stack>
          </Center>
        ) : (
          <Box
            data-testid="livelog-scroll-container"
            className={layoutClasses.flexScrollContainer}
          >
            <Table
              verticalSpacing="xs"
              horizontalSpacing="md"
              highlightOnHover
              layout="fixed"
            >
              <Table.Thead className={layoutClasses.stickyHead}>
                <Table.Tr>
                  <Table.Th w={88}>Zeit</Table.Th>
                  <Table.Th w={128}>Status</Table.Th>
                  <Table.Th>Domain &amp; Pfad</Table.Th>
                  <Table.Th w={205}>Regel / Liste</Table.Th>
                  <Table.Th w={132} ta="right" style={{ whiteSpace: "nowrap" }}>
                    Aktionen
                  </Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {filteredEvents.map((ev) => (
                  <Table.Tr key={ev.id}>
                    <Table.Td style={{ whiteSpace: "nowrap" }}>
                      <Text size="xs" c="dimmed" className="mono-text">
                        {formatTime(ev.timestamp)}
                      </Text>
                    </Table.Td>
                    <Table.Td style={{ whiteSpace: "nowrap" }}>
                      <Group gap={5} wrap="nowrap">
                        {dispositionBadge(ev.disposition)}
                        {ev.cosmetic_applied && (
                          <Tooltip label="Kosmetisches CSS-Filtern angewendet">
                            <IconSparkles
                              size={13}
                              color="var(--mantine-color-red-5)"
                              style={{ flexShrink: 0 }}
                            />
                          </Tooltip>
                        )}
                      </Group>
                    </Table.Td>
                    <Table.Td style={{ overflow: "hidden" }}>
                      <Stack gap={1}>
                        <Group gap={6} wrap="nowrap">
                          {ev.is_https && (
                            <IconLock
                              size={12}
                              color="var(--mantine-color-dimmed)"
                              style={{ flexShrink: 0 }}
                            />
                          )}
                          <Text size="xs" fw={600} className="mono-text" truncate>
                            {ev.host}
                          </Text>
                          <Badge
                            size="xs"
                            variant="default"
                            styles={{ root: { flexShrink: 0 } }}
                          >
                            {ev.method}
                          </Badge>
                        </Group>
                        <Tooltip label={ev.url} multiline maw={420}>
                          <Text size="xs" c="dimmed" className="mono-text" truncate>
                            {ev.url}
                          </Text>
                        </Tooltip>
                      </Stack>
                    </Table.Td>
                    <Table.Td>
                      <Stack gap={2}>
                        <Text size="xs" className="mono-text" truncate maw={195}>
                          {ev.matched_rule ?? "—"}
                        </Text>
                        {ev.list_id && (
                          <Badge size="xs" variant="dot" color="red">
                            {ev.list_id}
                          </Badge>
                        )}
                      </Stack>
                    </Table.Td>
                    <Table.Td>
                      <Group gap={6} justify="flex-end" wrap="nowrap">
                        <Tooltip label={`${ev.host} zulassen (Whitelist)`}>
                          <ActionIcon
                            size="sm"
                            variant="light"
                            color="teal"
                            loading={busyRow === `allow-${ev.id}`}
                            onClick={() =>
                              void runAction(`allow-${ev.id}`, () => onQuickAllow(ev.host))
                            }
                            aria-label="Zulassen"
                          >
                            <IconCheck size={14} />
                          </ActionIcon>
                        </Tooltip>

                        <Tooltip label={`${ev.host} blockieren (Blacklist)`}>
                          <ActionIcon
                            size="sm"
                            variant="light"
                            color="red"
                            loading={busyRow === `block-${ev.id}`}
                            onClick={() =>
                              void runAction(`block-${ev.id}`, () => onQuickBlock(ev.host))
                            }
                            aria-label="Blockieren"
                          >
                            <IconBan size={14} />
                          </ActionIcon>
                        </Tooltip>

                        <Tooltip label={`${ev.host} zum HTTPS-Bypass hinzufügen`}>
                          <ActionIcon
                            size="sm"
                            variant="light"
                            color="blue"
                            loading={busyRow === `bypass-${ev.id}`}
                            onClick={() =>
                              void runAction(`bypass-${ev.id}`, () => onAddBypass(ev.host))
                            }
                            aria-label="HTTPS-Bypass"
                          >
                            <IconLockOpen size={14} />
                          </ActionIcon>
                        </Tooltip>
                      </Group>
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Box>
        )}
      </Card>
    </div>
  );
}

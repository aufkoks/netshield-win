"use client";

import { useMemo, useState } from "react";
import {
  Alert,
  Badge,
  Button,
  Card,
  Divider,
  Group,
  SegmentedControl,
  Stack,
  Switch,
  Text,
  TextInput,
  ThemeIcon,
  Title,
} from "@mantine/core";
import {
  IconAlertCircle,
  IconCheck,
  IconFilter,
  IconPlus,
  IconRefresh,
  IconSearch,
  IconWorldWww,
} from "@tabler/icons-react";
import type { FilterListEntry, ListUpdateReport } from "@/types/contracts";
import layoutClasses from "@/styles/layout.module.css";

interface FilterListsViewProps {
  lists: FilterListEntry[];
  activeRules: number;
  updateIntervalHours: number;
  updating: boolean;
  lastReport: ListUpdateReport | null;
  onToggleList: (id: string, enabled: boolean) => Promise<void>;
  onAddCustomList: (name: string, url: string) => Promise<void>;
  onUpdateNow: () => Promise<void>;
}

function formatNumber(n: number): string {
  return new Intl.NumberFormat("de-DE").format(n);
}

function formatDateTime(iso: string | null): string {
  if (!iso) return "Noch nie aktualisiert";
  try {
    return new Date(iso).toLocaleString("de-DE", {
      day: "2-digit",
      month: "2-digit",
      year: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return iso;
  }
}

export function FilterListsView({
  lists,
  activeRules,
  updateIntervalHours,
  updating,
  lastReport,
  onToggleList,
  onAddCustomList,
  onUpdateNow,
}: FilterListsViewProps) {
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [search, setSearch] = useState("");
  const [stateFilter, setStateFilter] = useState<"all" | "enabled" | "disabled">("all");
  const [adding, setAdding] = useState(false);
  const [togglingId, setTogglingId] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);

  const enabledCount = lists.filter((l) => l.enabled).length;

  const filteredLists = useMemo(() => {
    const q = search.trim().toLowerCase();
    return lists.filter((list) => {
      if (stateFilter === "enabled" && !list.enabled) return false;
      if (stateFilter === "disabled" && list.enabled) return false;
      if (!q) return true;
      return (
        list.name.toLowerCase().includes(q) ||
        list.url.toLowerCase().includes(q) ||
        list.id.toLowerCase().includes(q)
      );
    });
  }, [lists, search, stateFilter]);

  const handleAdd = async () => {
    const trimmedName = name.trim();
    const trimmedUrl = url.trim();
    if (!trimmedName) {
      setFormError("Bitte einen Namen für die Filterliste angeben.");
      return;
    }
    if (!trimmedUrl.startsWith("https://") && !trimmedUrl.startsWith("http://")) {
      setFormError("Bitte eine gültige http:// oder https:// URL eingeben.");
      return;
    }
    setFormError(null);
    setAdding(true);
    try {
      await onAddCustomList(trimmedName, trimmedUrl);
      setName("");
      setUrl("");
    } finally {
      setAdding(false);
    }
  };

  return (
    <Stack gap="md">
      <Card p="md">
        <Group justify="space-between" align="center" wrap="wrap" gap="sm">
          <div>
            <Group gap="xs" align="center" wrap="wrap">
              <Title order={2}>Filterlisten</Title>
              <Badge size="sm" variant="light" color="teal">
                Auto-Update aktiv (beim Start &amp; alle {updateIntervalHours} Std.)
              </Badge>
            </Group>
            <Text size="sm" c="dimmed">
              {enabledCount} von {lists.length} Listen aktiv — insgesamt{" "}
              <strong className="tabular-nums">{formatNumber(activeRules)}</strong> aktive Regeln.
              Neu aktivierte Listen werden automatisch heruntergeladen.
            </Text>
          </div>

          <Button
            leftSection={<IconRefresh size={16} />}
            loading={updating}
            onClick={() => void onUpdateNow()}
          >
            Jetzt aktualisieren
          </Button>
        </Group>

        {lastReport && (
          <Alert
            mt="md"
            color={lastReport.items.some((i) => i.error) ? "yellow" : "teal"}
            variant="light"
            radius="md"
            icon={<IconCheck size={16} />}
            title={`Aktualisierung abgeschlossen — ${formatNumber(lastReport.total_active_rules)} aktive Regeln`}
          >
            <Group gap="xs" wrap="wrap" mt={4}>
              {lastReport.items.map((item) => (
                <Badge
                  key={item.id}
                  size="sm"
                  variant="light"
                  color={item.error ? "red" : item.updated ? "teal" : "gray"}
                >
                  {item.name}:{" "}
                  {item.error
                    ? "Fehler"
                    : item.not_modified
                      ? "Unverändert"
                      : `${formatNumber(item.rule_count)} Regeln`}
                </Badge>
              ))}
            </Group>
          </Alert>
        )}

        <Group mt="md" gap="sm" wrap="wrap">
          <TextInput
            placeholder="Filterlisten durchsuchen (z. B. uBlock, AdGuard, HaGeZi)..."
            leftSection={<IconSearch size={15} />}
            value={search}
            onChange={(e) => setSearch(e.currentTarget.value)}
            style={{ flex: 1, minWidth: 240 }}
          />
          <SegmentedControl
            size="xs"
            value={stateFilter}
            onChange={(v) => setStateFilter(v as "all" | "enabled" | "disabled")}
            data={[
              { label: `Alle (${lists.length})`, value: "all" },
              { label: `Aktiv (${enabledCount})`, value: "enabled" },
              { label: `Inaktiv (${lists.length - enabledCount})`, value: "disabled" },
            ]}
          />
        </Group>
      </Card>

      <div className={layoutClasses.twoColGrid}>
        {filteredLists.map((list) => (
          <Card key={list.id} p="md">
            <Stack gap="xs" justify="space-between" h="100%">
              <Group justify="space-between" align="flex-start" wrap="nowrap">
                <Group gap="xs" wrap="nowrap" style={{ minWidth: 0 }}>
                  <ThemeIcon
                    variant="light"
                    color={list.enabled ? "red" : "gray"}
                    size="md"
                  >
                    <IconFilter size={16} />
                  </ThemeIcon>
                  <div style={{ minWidth: 0 }}>
                    <Group gap={6} wrap="wrap">
                      <Text fw={600} size="sm">
                        {list.name}
                      </Text>
                      <Badge size="xs" variant="default" tt="uppercase">
                        {list.format}
                      </Badge>
                      {!list.builtin && (
                        <Badge size="xs" variant="light" color="blue">
                          Eigene Liste
                        </Badge>
                      )}
                    </Group>
                    <Text size="xs" c="dimmed" className="mono-text" truncate maw={360}>
                      {list.url}
                    </Text>
                  </div>
                </Group>

                <Switch
                  checked={list.enabled}
                  disabled={togglingId === list.id}
                  aria-label={`${list.name} umschalten`}
                  onChange={async (e) => {
                    const next = e.currentTarget.checked;
                    setTogglingId(list.id);
                    try {
                      await onToggleList(list.id, next);
                    } finally {
                      setTogglingId(null);
                    }
                  }}
                />
              </Group>

              {togglingId === list.id && (
                <Text size="xs" c="dimmed">
                  Liste wird aktualisiert und neu geladen...
                </Text>
              )}

              {list.last_error && (
                <Alert
                  color="red"
                  variant="light"
                  p="xs"
                  icon={<IconAlertCircle size={14} />}
                >
                  <Text size="xs">{list.last_error}</Text>
                </Alert>
              )}

              <Divider />
              <Group justify="space-between">
                <Text size="xs" c="dimmed" className="tabular-nums">
                  Regeln: <strong>{formatNumber(list.rule_count)}</strong>
                </Text>
                <Text size="xs" c="dimmed">
                  Stand: {formatDateTime(list.last_updated)}
                </Text>
              </Group>
            </Stack>
          </Card>
        ))}
      </div>

      <Card p="md">
        <Group gap="xs" mb="sm">
          <ThemeIcon variant="light" color="red">
            <IconWorldWww size={16} />
          </ThemeIcon>
          <Title order={4}>Eigene Filterliste hinzufügen</Title>
        </Group>

        <Group align="flex-end" wrap="wrap" gap="sm">
          <TextInput
            label="Listenname"
            placeholder="z. B. Firmen-Blockliste"
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
            style={{ flex: 1, minWidth: 200 }}
          />
          <TextInput
            label="Filterlisten-URL (Adblock / Hosts)"
            placeholder="https://example.org/filters.txt"
            value={url}
            onChange={(e) => setUrl(e.currentTarget.value)}
            style={{ flex: 2, minWidth: 280 }}
          />
          <Button
            leftSection={<IconPlus size={16} />}
            loading={adding}
            onClick={() => void handleAdd()}
          >
            Hinzufügen
          </Button>
        </Group>

        {formError && (
          <Text size="xs" c="red.5" mt="xs">
            {formError}
          </Text>
        )}
      </Card>
    </Stack>
  );
}

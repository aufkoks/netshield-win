"use client";

import { useMemo } from "react";
import Link from "next/link";
import {
  Alert,
  Badge,
  Box,
  Button,
  Card,
  Center,
  Divider,
  Group,
  Progress,
  RingProgress,
  Stack,
  Table,
  Text,
  ThemeIcon,
  Title,
  Tooltip,
} from "@mantine/core";
import {
  IconActivity,
  IconAlertTriangle,
  IconArrowRight,
  IconBrandChrome,
  IconCertificate,
  IconCheck,
  IconFilter,
  IconLock,
  IconShieldX,
  IconSparkles,
  IconWorld,
} from "@tabler/icons-react";
import { HeroBanner } from "@/components/HeroBanner";
import { TrafficAreaChart } from "@/components/TrafficAreaChart";
import type { TrafficBucket } from "@/components/providers/NetShieldProvider";
import type {
  AppStatus,
  ChromeIntegrationStatus,
  TrafficDisposition,
  TrafficEvent,
} from "@/types/contracts";
import layoutClasses from "@/styles/layout.module.css";

interface OverviewViewProps {
  status: AppStatus | null;
  events: TrafficEvent[];
  trafficHistory: TrafficBucket[];
  chromeStatus: ChromeIntegrationStatus | null;
  busyAction: string | null;
  onToggleProtection: () => Promise<void>;
  onPause5Min: () => Promise<void>;
  onResume: () => Promise<void>;
}

function formatNumber(val: number): string {
  return new Intl.NumberFormat("de-DE").format(val);
}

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
  switch (d) {
    case "blocked":
      return (
        <Badge color="red" variant="light" size="sm">
          Blockiert
        </Badge>
      );
    case "allowed":
      return (
        <Badge color="teal" variant="light" size="sm">
          Erlaubt
        </Badge>
      );
    case "bypassed":
      return (
        <Badge color="blue" variant="light" size="sm">
          Bypass
        </Badge>
      );
    case "paused_allow":
      return (
        <Badge color="yellow" variant="light" size="sm">
          Pausiert
        </Badge>
      );
    case "error":
      return (
        <Badge color="orange" variant="light" size="sm">
          Fehler
        </Badge>
      );
  }
}

export function OverviewView({
  status,
  events,
  trafficHistory,
  chromeStatus,
  busyAction,
  onToggleProtection,
  onPause5Min,
  onResume,
}: OverviewViewProps) {
  const stats = status?.proxy_stats ?? {
    total_requests: 0,
    blocked_requests: 0,
    allowed_requests: 0,
    bypassed_connections: 0,
    paused_allowed_requests: 0,
    error_requests: 0,
  };
  const filterStats = status?.filter_stats ?? {
    active_rules: 0,
    active_lists: 0,
    cosmetic_enabled: true,
    engine_name: "—",
  };
  const ca = status?.ca_status;

  const blockRate =
    stats.total_requests > 0
      ? Math.round((stats.blocked_requests / stats.total_requests) * 1000) / 10
      : 0;

  const topBlockedDomains = useMemo(() => {
    const counts = new Map<string, number>();
    for (const ev of events) {
      if (ev.disposition === "blocked") {
        counts.set(ev.host, (counts.get(ev.host) ?? 0) + 1);
      }
    }
    return Array.from(counts.entries())
      .sort((a, b) => b[1] - a[1])
      .slice(0, 5);
  }, [events]);

  const maxBlocked = topBlockedDomains[0]?.[1] ?? 1;

  return (
    <Stack gap="md">
      {status?.recovered_stale_proxy && (
        <Alert
          color="yellow"
          variant="light"
          radius="lg"
          icon={<IconAlertTriangle size={18} />}
          title="Systemproxy nach unerwartetem Absturz wiederhergestellt"
        >
          NetShieldWin hat beim Start eine verwaiste Proxy-Sicherung erkannt und den ursprünglichen
          Windows-Systemproxy automatisch bereinigt.
        </Alert>
      )}

      {/* Authentisches Homarr-Manage-Hero-Banner mit nahtloser Endlos-Marquee */}
      <HeroBanner
        status={status}
        busyAction={busyAction}
        onToggleProtection={onToggleProtection}
        onPause5Min={onPause5Min}
        onResume={onResume}
      />

      {/* Modulare 5-Spalten KPI-Kacheln (16px Gap) */}
      <div className={layoutClasses.kpiGrid}>
        <Card p="md">
          <Group justify="space-between" mb={6} wrap="nowrap">
            <Text size="xs" c="dimmed" fw={600} tt="uppercase">
              Blockiert
            </Text>
            <ThemeIcon size="sm" variant="light" color="red">
              <IconShieldX size={14} />
            </ThemeIcon>
          </Group>
          <Text fz={24} fw={700} c="red.5" className="tabular-nums" lh={1.1}>
            {formatNumber(stats.blocked_requests)}
          </Text>
          <Text size="xs" c="dimmed" mt={4}>
            von {formatNumber(stats.total_requests)} Anfragen
          </Text>
        </Card>

        <Card p="md">
          <Group justify="space-between" mb={6} wrap="nowrap">
            <Text size="xs" c="dimmed" fw={600} tt="uppercase">
              Erlaubt
            </Text>
            <ThemeIcon size="sm" variant="light" color="teal">
              <IconCheck size={14} />
            </ThemeIcon>
          </Group>
          <Text fz={24} fw={700} c="teal.5" className="tabular-nums" lh={1.1}>
            {formatNumber(stats.allowed_requests)}
          </Text>
          <Text size="xs" c="dimmed" mt={4}>
            Regulärer Verkehr
          </Text>
        </Card>

        <Card p="md">
          <Group justify="space-between" mb={6} wrap="nowrap">
            <Text size="xs" c="dimmed" fw={600} tt="uppercase">
              HTTPS-Bypass
            </Text>
            <ThemeIcon size="sm" variant="light" color="blue">
              <IconLock size={14} />
            </ThemeIcon>
          </Group>
          <Text fz={24} fw={700} c="blue.5" className="tabular-nums" lh={1.1}>
            {formatNumber(stats.bypassed_connections)}
          </Text>
          <Text size="xs" c="dimmed" mt={4}>
            Direkter Passthrough
          </Text>
        </Card>

        <Card p="md" component={Link} href="/filter-lists">
          <Group justify="space-between" mb={6} wrap="nowrap">
            <Text size="xs" c="dimmed" fw={600} tt="uppercase">
              Aktive Regeln
            </Text>
            <ThemeIcon size="sm" variant="light" color="orange">
              <IconFilter size={14} />
            </ThemeIcon>
          </Group>
          <Text fz={24} fw={700} className="tabular-nums" lh={1.1}>
            {formatNumber(filterStats.active_rules)}
          </Text>
          <Group justify="space-between" mt={4} wrap="nowrap">
            <Text size="xs" c="dimmed">
              {filterStats.active_lists} aktive Listen
            </Text>
            <IconArrowRight size={13} color="var(--mantine-color-dimmed)" />
          </Group>
        </Card>

        <Card p="md">
          <Group justify="space-between" align="center" wrap="nowrap" gap="xs">
            <Stack gap={2}>
              <Text size="xs" c="dimmed" fw={600} tt="uppercase">
                Block-Quote
              </Text>
              <Text fz={24} fw={700} className="tabular-nums" lh={1.1}>
                {blockRate.toFixed(1)}%
              </Text>
              <Text size="xs" c="dimmed">
                Trefferanteil
              </Text>
            </Stack>
            <RingProgress
              size={60}
              thickness={6}
              roundCaps
              sections={[{ value: Math.min(100, blockRate), color: "red" }]}
              label={
                <Center>
                  <Text size="xs" fw={700} className="tabular-nums">
                    {Math.round(blockRate)}%
                  </Text>
                </Center>
              }
            />
          </Group>
        </Card>
      </div>

      {/* 2-Spalten-Widget-Grid: Traffic-Chart + Systemstatus */}
      <div className={layoutClasses.overviewWidgetsGrid}>
        <div>
          <Card p="md" h="100%">
            <Stack gap="md" h="100%" justify="space-between">
              <div>
                <Group justify="space-between" mb="sm">
                  <Group gap="xs">
                    <ThemeIcon variant="light" color="red">
                      <IconActivity size={17} />
                    </ThemeIcon>
                    <div>
                      <Title order={4}>Live-Traffic-Verlauf</Title>
                      <Text size="xs" c="dimmed">
                        Blockierte, erlaubte &amp; umgangene Anfragen pro Minute
                      </Text>
                    </div>
                  </Group>
                  <Badge variant="outline" color="gray" size="sm">
                    Echtzeit
                  </Badge>
                </Group>

                <TrafficAreaChart data={trafficHistory} height={215} />
              </div>

              {topBlockedDomains.length > 0 && (
                <>
                  <Divider />
                  <Stack gap={8}>
                    <Text size="xs" fw={700} tt="uppercase" c="dimmed">
                      Häufigste blockierte Domains (aktuelle Sitzung)
                    </Text>
                    {topBlockedDomains.map(([host, count]) => (
                      <Stack key={host} gap={4}>
                        <Group justify="space-between" wrap="nowrap">
                          <Text size="xs" fw={500} className="mono-text" truncate>
                            {host}
                          </Text>
                          <Badge size="xs" color="red" variant="light" className="tabular-nums">
                            {count}×
                          </Badge>
                        </Group>
                        <Progress
                          value={(count / maxBlocked) * 100}
                          color="red"
                          size="xs"
                          radius="xl"
                        />
                      </Stack>
                    ))}
                  </Stack>
                </>
              )}
            </Stack>
          </Card>
        </div>

        <div>
          <Card p="md" h="100%">
            <Stack justify="space-between" h="100%" gap="md">
              <Stack gap="sm">
                <Group justify="space-between">
                  <Group gap="xs">
                    <ThemeIcon variant="light" color="teal">
                      <IconCertificate size={17} />
                    </ThemeIcon>
                    <Title order={4}>Systemstatus</Title>
                  </Group>
                  <Badge
                    variant="light"
                    color={ca?.installed_in_store ? "teal" : "yellow"}
                  >
                    {ca?.installed_in_store ? "Bereit" : "CA prüfen"}
                  </Badge>
                </Group>

                <Stack gap={10}>
                  <Group justify="space-between">
                    <Text size="sm" c="dimmed">
                      Proxy-Bindung
                    </Text>
                    <Badge variant="default" className="mono-text">
                      {status?.bind_addr ? `127.0.0.1:${status.bind_addr}` : "Gestoppt"}
                    </Badge>
                  </Group>

                  <Group justify="space-between">
                    <Text size="sm" c="dimmed">
                      Windows-Systemproxy
                    </Text>
                    <Badge variant="light" color={status?.system_proxy_active ? "teal" : "gray"}>
                      {status?.system_proxy_active ? "Aktiv" : "Inaktiv"}
                    </Badge>
                  </Group>

                  <Group justify="space-between">
                    <Text size="sm" c="dimmed">
                      Root-CA-Speicher
                    </Text>
                    <Badge variant="outline" color="gray" className="mono-text">
                      {ca?.store_scope === "current_user_root"
                        ? "CurrentUser\\ROOT"
                        : "LocalMachine\\ROOT"}
                    </Badge>
                  </Group>

                  <Group justify="space-between">
                    <Text size="sm" c="dimmed">
                      Root-CA-Vertrauen
                    </Text>
                    <Badge
                      variant="light"
                      color={ca?.installed_in_store ? "teal" : "yellow"}
                    >
                      {ca?.installed_in_store ? "Installiert" : "Nicht installiert"}
                    </Badge>
                  </Group>

                  <Group justify="space-between">
                    <Text size="sm" c="dimmed">
                      Kosmetisches Filtern
                    </Text>
                    <Badge
                      variant="light"
                      color={status?.cosmetic_filtering_enabled ? "red" : "gray"}
                      leftSection={<IconSparkles size={11} />}
                    >
                      {status?.cosmetic_filtering_enabled ? "EIN (Standard)" : "AUS"}
                    </Badge>
                  </Group>

                  <Group justify="space-between">
                    <Text size="sm" c="dimmed">
                      Chrome-Extension
                    </Text>
                    <Badge
                      variant="light"
                      color={chromeStatus?.registered ? "teal" : "gray"}
                      leftSection={<IconBrandChrome size={11} />}
                    >
                      {chromeStatus?.registered ? "Verbunden (HKCU)" : "Nicht verbunden"}
                    </Badge>
                  </Group>

                  <Group justify="space-between">
                    <Text size="sm" c="dimmed">
                      Filter-Engine
                    </Text>
                    <Text size="xs" fw={600} truncate maw={190}>
                      {filterStats.engine_name}
                    </Text>
                  </Group>

                  {ca?.thumbprint_sha256 && (
                    <>
                      <Divider my={2} />
                      <Tooltip label={ca.thumbprint_sha256}>
                        <Text size="xs" c="dimmed" className="mono-text" truncate>
                          CA SHA-256: {ca.thumbprint_sha256}
                        </Text>
                      </Tooltip>
                    </>
                  )}
                </Stack>
              </Stack>

              <Group grow gap="xs">
                <Button
                  component={Link}
                  href="/settings"
                  variant="light"
                  size="xs"
                  rightSection={<IconArrowRight size={14} />}
                >
                  Einstellungen
                </Button>
                <Button
                  component={Link}
                  href="/rules-bypass"
                  variant="default"
                  size="xs"
                >
                  Bypass-Liste
                </Button>
              </Group>
            </Stack>
          </Card>
        </div>
      </div>

      {/* Kompaktes Live-Mini-Protokoll */}
      <Card p="md">
        <Group justify="space-between" mb="sm">
          <Group gap="xs">
            <ThemeIcon variant="light" color="red">
              <IconWorld size={17} />
            </ThemeIcon>
            <Title order={4}>Letzte Aktivitäten</Title>
          </Group>
          <Button
            component={Link}
            href="/live-log"
            variant="subtle"
            size="xs"
            rightSection={<IconArrowRight size={14} />}
          >
            Vollständiges Live-Protokoll
          </Button>
        </Group>

        {events.length === 0 ? (
          <Center py="xl">
            <Text size="sm" c="dimmed">
              Noch keine Proxy-Anfragen aufgezeichnet.
            </Text>
          </Center>
        ) : (
          <Box style={{ overflowX: "auto" }}>
            <Table verticalSpacing={7} highlightOnHover>
              <Table.Thead className={layoutClasses.stickyHead}>
                <Table.Tr>
                  <Table.Th w={90}>Zeit</Table.Th>
                  <Table.Th w={128}>Status</Table.Th>
                  <Table.Th>Domain</Table.Th>
                  <Table.Th>Regel / Info</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {events.slice(0, 8).map((ev) => (
                  <Table.Tr key={ev.id}>
                    <Table.Td>
                      <Text size="xs" c="dimmed" className="mono-text">
                        {formatTime(ev.timestamp)}
                      </Text>
                    </Table.Td>
                    <Table.Td>{dispositionBadge(ev.disposition)}</Table.Td>
                    <Table.Td>
                      <Group gap={6} wrap="nowrap">
                        {ev.is_https && (
                          <Tooltip label="HTTPS">
                            <IconLock size={12} color="var(--mantine-color-dimmed)" />
                          </Tooltip>
                        )}
                        <Text size="xs" fw={500} className="mono-text" truncate maw={320}>
                          {ev.host}
                        </Text>
                      </Group>
                    </Table.Td>
                    <Table.Td>
                      <Text size="xs" c="dimmed" className="mono-text" truncate maw={320}>
                        {ev.matched_rule ??
                          (ev.cosmetic_applied ? "Kosmetik-CSS injiziert" : "—")}
                      </Text>
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </Box>
        )}
      </Card>
    </Stack>
  );
}

"use client";

import { useMemo, type PropsWithChildren } from "react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import {
  ActionIcon,
  AppShell,
  AppShellHeader,
  AppShellMain,
  AppShellNavbar,
  AppShellSection,
  Badge,
  Box,
  Burger,
  Divider,
  Group,
  Kbd,
  Menu,
  NavLink,
  ScrollArea,
  Stack,
  Text,
  ThemeIcon,
  Tooltip,
  UnstyledButton,
  useComputedColorScheme,
  useMantineColorScheme,
} from "@mantine/core";
import { Spotlight, spotlight, type SpotlightActionData } from "@mantine/spotlight";
import {
  IconActivity,
  IconBrandChrome,
  IconCertificate,
  IconClockPause,
  IconFilter,
  IconLayoutDashboard,
  IconMoon,
  IconPalette,
  IconPlayerPlay,
  IconPower,
  IconRefresh,
  IconRestore,
  IconSearch,
  IconSettings,
  IconShieldCheck,
  IconShieldLock,
  IconShieldOff,
  IconSun,
} from "@tabler/icons-react";
import { useNetShield } from "@/components/providers/NetShieldProvider";
import { NetShieldLogo } from "@/components/NetShieldLogo";
import {
  HOMARR_ACCENT_OPTIONS,
  type HomarrAccentColor,
} from "@/theme/homarrTheme";
import searchClasses from "./HeaderSearch.module.css";

interface NavItem {
  href: string;
  label: string;
  icon: typeof IconLayoutDashboard;
  badge?: string;
  badgeColor?: string;
}

function normalizePath(path: string): string {
  if (!path || path === "/") return "/";
  return path.endsWith("/") ? path.slice(0, -1) : path;
}

export function HomarrShell({ children }: PropsWithChildren) {
  const pathname = usePathname();
  const router = useRouter();
  const { setColorScheme } = useMantineColorScheme();
  const computedColorScheme = useComputedColorScheme("dark", {
    getInitialValueInEffect: true,
  });

  const {
    status,
    config,
    events,
    isTauri,
    accentColor,
    setAccentColor,
    sidebarOpen,
    setSidebarOpen,
    busyAction,
    toggleProtection,
    pause5Min,
    resumeProtection,
    updateFilterListsNow,
    installCa,
    resetSystemProxy,
    installChromeExtension,
  } = useNetShield();

  const currentPath = normalizePath(pathname);
  const isRunning = status?.mode.state === "running";
  const isPaused = status?.mode.state === "paused";
  const isStopped = !status || status.mode.state === "stopped";

  const stateColor = isRunning ? "teal" : isPaused ? "yellow" : "red";
  const stateLabel = isRunning ? "Schutz aktiv" : isPaused ? "Pausiert" : "Gestoppt";

  const blockedCount = status?.proxy_stats.blocked_requests ?? 0;
  const activeListsCount = config ? config.filter_lists.filter((l) => l.enabled).length : 0;

  const mainNavItems: NavItem[] = [
    { href: "/", label: "Übersicht", icon: IconLayoutDashboard },
    {
      href: "/live-log",
      label: "Live-Protokoll",
      icon: IconActivity,
      badge: blockedCount > 0 ? String(blockedCount) : events.length > 0 ? String(events.length) : undefined,
      badgeColor: "red",
    },
  ];

  const filterNavItems: NavItem[] = [
    {
      href: "/filter-lists",
      label: "Filterlisten",
      icon: IconFilter,
      badge: activeListsCount > 0 ? String(activeListsCount) : undefined,
      badgeColor: "gray",
    },
    {
      href: "/rules-bypass",
      label: "Regeln & Bypass",
      icon: IconShieldLock,
      badge: config?.user_rules.length ? String(config.user_rules.length) : undefined,
      badgeColor: "blue",
    },
  ];

  const systemNavItems: NavItem[] = [
    { href: "/settings", label: "Einstellungen", icon: IconSettings },
  ];

  const spotlightActions = useMemo<SpotlightActionData[]>(() => {
    const navActions: SpotlightActionData[] = [
      {
        id: "nav-overview",
        label: "Übersicht (Dashboard)",
        description: "Status, KPIs, Live-Traffic-Verlauf & Systemzustand",
        onClick: () => router.push("/"),
        leftSection: <IconLayoutDashboard size={18} stroke={1.6} />,
        group: "Navigation",
      },
      {
        id: "nav-live-log",
        label: "Live-Protokoll",
        description: "Echtzeit-Anfragen durchsuchen & 1-Klick-Regeln setzen",
        onClick: () => router.push("/live-log"),
        leftSection: <IconActivity size={18} stroke={1.6} />,
        group: "Navigation",
      },
      {
        id: "nav-filter-lists",
        label: "Filterlisten",
        description: "EasyList, uBlock, AdGuard, HaGeZi, OISD & eigene URLs",
        onClick: () => router.push("/filter-lists"),
        leftSection: <IconFilter size={18} stroke={1.6} />,
        group: "Navigation",
      },
      {
        id: "nav-rules-bypass",
        label: "Regeln & HTTPS-Bypass",
        description: "Whitelist, Blacklist, Adblock-Regeln & TLS-Passthrough",
        onClick: () => router.push("/rules-bypass"),
        leftSection: <IconShieldLock size={18} stroke={1.6} />,
        group: "Navigation",
      },
      {
        id: "nav-settings",
        label: "Einstellungen",
        description: "Autostart, Port, Root-CA, Updates, Chrome-Extension & Reset",
        onClick: () => router.push("/settings"),
        leftSection: <IconSettings size={18} stroke={1.6} />,
        group: "Navigation",
      },
    ];

    const quickActions: SpotlightActionData[] = [
      {
        id: "act-toggle-protection",
        label: isStopped ? "Schutz einschalten" : "Schutz ausschalten",
        description: isStopped
          ? "Lokalen Proxy starten und Systemproxy aktivieren"
          : "Proxy stoppen und Windows-Systemproxy wiederherstellen",
        onClick: () => void toggleProtection(),
        leftSection: <IconPower size={18} stroke={1.6} />,
        group: "Schnellaktionen",
      },
      isPaused
        ? {
            id: "act-resume",
            label: "Schutz fortsetzen",
            description: "Aktive Pause sofort beenden",
            onClick: () => void resumeProtection(),
            leftSection: <IconPlayerPlay size={18} stroke={1.6} />,
            group: "Schnellaktionen",
          }
        : {
            id: "act-pause-5m",
            label: "Für 5 Minuten pausieren",
            description: "Filterung temporär aussetzen",
            onClick: () => void pause5Min(),
            leftSection: <IconClockPause size={18} stroke={1.6} />,
            group: "Schnellaktionen",
          },
      {
        id: "act-update-lists",
        label: "Filterlisten jetzt aktualisieren",
        description: "Alle aktivierten Listen herunterladen & neu laden",
        onClick: () => void updateFilterListsNow(),
        leftSection: <IconRefresh size={18} stroke={1.6} />,
        group: "Schnellaktionen",
      },
      {
        id: "act-install-ca",
        label: "Root-CA installieren (LocalMachine\\ROOT)",
        description: "Öffentliches Zertifikat per UAC vertrauenswürdig machen",
        onClick: () => void installCa(),
        leftSection: <IconCertificate size={18} stroke={1.6} />,
        group: "Schnellaktionen",
      },
      {
        id: "act-install-chrome",
        label: "Chrome-Extension installieren",
        description: "1-Klick HKCU-Registrierung & Explorer/Chrome öffnen",
        onClick: () => {
          router.push("/settings");
          void installChromeExtension();
        },
        leftSection: <IconBrandChrome size={18} stroke={1.6} />,
        group: "Schnellaktionen",
      },
      {
        id: "act-emergency-reset",
        label: "Systemproxy sofort zurücksetzen (Notfall)",
        description: "Windows-Systemproxy deaktivieren & Backup bereinigen",
        onClick: () => void resetSystemProxy(),
        leftSection: <IconRestore size={18} stroke={1.6} />,
        group: "Schnellaktionen",
      },
    ];

    const seenHosts = new Set<string>();
    const domainActions: SpotlightActionData[] = [];
    for (const ev of events) {
      if (seenHosts.has(ev.host)) continue;
      seenHosts.add(ev.host);
      domainActions.push({
        id: `domain-${ev.host}`,
        label: ev.host,
        description: `Zuletzt: ${ev.disposition === "blocked" ? "Blockiert" : ev.disposition === "bypassed" ? "Bypassed" : "Erlaubt"} — im Live-Protokoll anzeigen`,
        onClick: () => router.push(`/live-log?q=${encodeURIComponent(ev.host)}`),
        leftSection: <IconSearch size={16} stroke={1.6} />,
        group: "Zuletzt gesehene Domains",
      });
      if (domainActions.length >= 12) break;
    }

    return [...quickActions, ...navActions, ...domainActions];
  }, [
    events,
    installCa,
    installChromeExtension,
    isPaused,
    isStopped,
    pause5Min,
    resetSystemProxy,
    resumeProtection,
    router,
    toggleProtection,
    updateFilterListsNow,
  ]);

  const renderNavGroup = (title: string, items: NavItem[]) => (
    <Stack gap={4}>
      <Text size="xs" fw={700} tt="uppercase" c="dimmed" px={10} mb={2} lts={0.5}>
        {title}
      </Text>
      {items.map((item) => {
        const Icon = item.icon;
        const active =
          item.href === "/" ? currentPath === "/" : currentPath.startsWith(item.href);
        return (
          <NavLink
            key={item.href}
            component={Link}
            href={item.href}
            active={active}
            color={accentColor}
            variant="light"
            label={item.label}
            leftSection={<Icon size={19} stroke={1.6} />}
            rightSection={
              item.badge ? (
                <Badge
                  size="xs"
                  variant={active ? "filled" : "light"}
                  color={active ? accentColor : item.badgeColor ?? "gray"}
                  className="tabular-nums"
                >
                  {item.badge}
                </Badge>
              ) : undefined
            }
            styles={{
              root: {
                borderRadius: 5,
                fontWeight: active ? 600 : 500,
              },
            }}
          />
        );
      })}
    </Stack>
  );

  return (
    <>
      <Spotlight
        actions={spotlightActions}
        nothingFound="Keine passende Aktion oder Domain gefunden..."
        highlightQuery
        limit={10}
        shortcut={["mod + K", "mod + P"]}
        searchProps={{
          leftSection: <IconSearch size={18} stroke={1.6} />,
          placeholder: "Ansichten, Domains oder Aktionen suchen...",
        }}
      />

      <AppShell
        header={{ height: 60 }}
        navbar={{
          width: 260,
          breakpoint: "sm",
          collapsed: { desktop: !sidebarOpen, mobile: !sidebarOpen },
        }}
        padding="md"
        transitionDuration={180}
      >
        <AppShellHeader zIndex={201}>
          <Group h="100%" px="md" justify="space-between" wrap="nowrap" gap="md">
            {/* Left: Burger + Homarr-style Logo */}
            <Group gap="sm" wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
              <Tooltip label={sidebarOpen ? "Seitenleiste einklappen" : "Seitenleiste anzeigen"}>
                <Burger
                  opened={sidebarOpen}
                  onClick={() => setSidebarOpen((open) => !open)}
                  size="sm"
                  aria-label="Navigation umschalten"
                />
              </Tooltip>

              <UnstyledButton component={Link} href="/">
                <Group gap="xs" wrap="nowrap">
                  <NetShieldLogo size={32} />
                  <Box visibleFrom="xs">
                    <Text fw={700} size="md" lh={1.1}>
                      NetShieldWin
                    </Text>
                    <Text size="xs" c="dimmed" lh={1.1}>
                      Ad- &amp; Tracker-Blocker
                    </Text>
                  </Box>
                </Group>
              </UnstyledButton>
            </Group>

            {/* Center: Authentic Homarr Spotlight Search Bar */}
            <UnstyledButton
              onClick={() => spotlight.open()}
              className={`${searchClasses.desktopSearch} ${searchClasses.searchButton}`}
              aria-label="Schnellsuche öffnen (Strg+K)"
            >
              <Group gap="xs" wrap="nowrap">
                <IconSearch size={16} stroke={1.6} />
                <Text size="sm" c="dimmed">
                  Suchen oder Aktion ausführen...
                </Text>
              </Group>
              <Kbd size="xs">Ctrl+K</Kbd>
            </UnstyledButton>

            {/* Right: Status Pill + Quick Toggle + Accent + Theme */}
            <Group gap="xs" justify="flex-end" wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
              <ActionIcon
                variant="default"
                size="lg"
                className={searchClasses.mobileSearch}
                onClick={() => spotlight.open()}
                aria-label="Suche"
              >
                <IconSearch size={18} stroke={1.6} />
              </ActionIcon>

              <Badge
                visibleFrom="md"
                variant="dot"
                color={stateColor}
                size="lg"
                radius="xl"
                tt="none"
              >
                {stateLabel}
              </Badge>

              <Tooltip label={isStopped ? "Schutz einschalten" : "Schutz ausschalten"}>
                <ActionIcon
                  variant={isStopped ? "filled" : "light"}
                  color={isStopped ? "teal" : "red"}
                  size="lg"
                  loading={busyAction === "toggle"}
                  onClick={() => void toggleProtection()}
                  aria-label={isStopped ? "Schutz einschalten" : "Schutz ausschalten"}
                >
                  <IconPower size={18} stroke={1.8} />
                </ActionIcon>
              </Tooltip>

              <Menu position="bottom-end" width={220}>
                <Menu.Target>
                  <Tooltip label="Akzentfarbe wechseln">
                    <ActionIcon variant="default" size="lg" aria-label="Akzentfarbe">
                      <IconPalette size={18} stroke={1.6} />
                    </ActionIcon>
                  </Tooltip>
                </Menu.Target>
                <Menu.Dropdown>
                  <Menu.Label>Homarr-Akzentfarbe</Menu.Label>
                  {HOMARR_ACCENT_OPTIONS.map((opt) => (
                    <Menu.Item
                      key={opt.value}
                      leftSection={
                        <Box
                          w={12}
                          h={12}
                          style={{
                            borderRadius: 999,
                            backgroundColor: opt.swatch,
                          }}
                        />
                      }
                      rightSection={
                        accentColor === opt.value ? (
                          <Badge size="xs" color={opt.value} variant="light">
                            Aktiv
                          </Badge>
                        ) : null
                      }
                      onClick={() => setAccentColor(opt.value as HomarrAccentColor)}
                    >
                      {opt.label}
                    </Menu.Item>
                  ))}
                </Menu.Dropdown>
              </Menu>

              <Tooltip
                label={
                  computedColorScheme === "dark"
                    ? "Helles Design aktivieren"
                    : "Dunkles Design aktivieren"
                }
              >
                <ActionIcon
                  variant="default"
                  size="lg"
                  onClick={() =>
                    setColorScheme(computedColorScheme === "dark" ? "light" : "dark")
                  }
                  aria-label="Farbschema umschalten"
                >
                  {computedColorScheme === "dark" ? (
                    <IconSun size={18} stroke={1.6} />
                  ) : (
                    <IconMoon size={18} stroke={1.6} />
                  )}
                </ActionIcon>
              </Tooltip>
            </Group>
          </Group>
        </AppShellHeader>

        <AppShellNavbar p="sm">
          <AppShellSection grow component={ScrollArea} scrollbarSize={6}>
            <Stack gap="lg">
              {renderNavGroup("Überwachung", mainNavItems)}
              {renderNavGroup("Schutz & Regeln", filterNavItems)}
              {renderNavGroup("System", systemNavItems)}
            </Stack>
          </AppShellSection>

          <AppShellSection pt="sm">
            <Divider mb="sm" />
            <Stack gap={6} px={6}>
              <Group justify="space-between" wrap="nowrap">
                <Group gap={6} wrap="nowrap">
                  <ThemeIcon size="xs" variant="light" color={stateColor}>
                    {isStopped ? <IconShieldOff size={12} /> : <IconShieldCheck size={12} />}
                  </ThemeIcon>
                  <Text size="xs" fw={600}>
                    Lokaler Proxy
                  </Text>
                </Group>
                <Text size="xs" c="dimmed" className="mono-text">
                  {status?.bind_addr ? `127.0.0.1:${status.bind_addr}` : "Inaktiv"}
                </Text>
              </Group>

              <Group justify="space-between" wrap="nowrap">
                <Text size="xs" c="dimmed">
                  Root-CA
                </Text>
                <Badge
                  size="xs"
                  variant="light"
                  color={status?.ca_status.installed_in_store ? "teal" : "yellow"}
                >
                  {status?.ca_status.installed_in_store ? "Vertrauenswürdig" : "Ausstehend"}
                </Badge>
              </Group>

              <Group justify="space-between" wrap="nowrap">
                <Text size="xs" c="dimmed">
                  Version
                </Text>
                <Text size="xs" c="dimmed" className="mono-text">
                  v0.1.0
                </Text>
              </Group>

              {!isTauri && (
                <Badge size="xs" variant="light" color="blue" fullWidth mt={4}>
                  Browser-Vorschau (Demo-Daten)
                </Badge>
              )}
            </Stack>
          </AppShellSection>
        </AppShellNavbar>

        <AppShellMain>
          <Box maw={1520} mx="auto" w="100%">
            {children}
          </Box>
        </AppShellMain>
      </AppShell>
    </>
  );
}

"use client";

import { useEffect, useState } from "react";
import {
  Alert,
  Badge,
  Button,
  Card,
  Collapse,
  Divider,
  Group,
  NumberInput,
  Paper,
  Select,
  Stack,
  Switch,
  Text,
  TextInput,
  ThemeIcon,
  Title,
} from "@mantine/core";
import {
  IconAlertTriangle,
  IconBrandChrome,
  IconCertificate,
  IconCheck,
  IconChevronDown,
  IconChevronUp,
  IconCopy,
  IconDeviceFloppy,
  IconFolderOpen,
  IconPalette,
  IconPlugConnected,
  IconRestore,
  IconSettings,
  IconShieldCheck,
  IconTrash,
} from "@tabler/icons-react";
import {
  HOMARR_ACCENT_OPTIONS,
  type HomarrAccentColor,
} from "@/theme/homarrTheme";
import {
  DEFAULT_CHROME_EXTENSION_ID,
  type AppSettings,
  type CaStatus,
  type ChromeInstallLaunchResult,
  type ChromeIntegrationStatus,
} from "@/types/contracts";
import { SoftwareUpdatesCard } from "@/components/SoftwareUpdatesCard";
import layoutClasses from "@/styles/layout.module.css";

interface SettingsViewProps {
  settings: AppSettings | null;
  caStatus: CaStatus | null;
  autostartEnabled: boolean;
  chromeStatus: ChromeIntegrationStatus | null;
  accentColor: HomarrAccentColor;
  onChangeAccentColor: (color: HomarrAccentColor) => void;
  onSaveSettings: (settings: AppSettings) => Promise<void>;
  onToggleAutostart: (enabled: boolean) => Promise<void>;
  onInstallCa: () => Promise<void>;
  onUninstallCa: () => Promise<void>;
  onResetSystemProxy: () => Promise<void>;
  onInstallChromeExtension: (
    extensionId?: string | null
  ) => Promise<ChromeInstallLaunchResult | null>;
  onRegisterChromeExtension: (extensionId?: string | null) => Promise<void>;
}

export function SettingsView({
  settings,
  caStatus,
  autostartEnabled,
  chromeStatus,
  accentColor,
  onChangeAccentColor,
  onSaveSettings,
  onToggleAutostart,
  onInstallCa,
  onUninstallCa,
  onResetSystemProxy,
  onInstallChromeExtension,
  onRegisterChromeExtension,
}: SettingsViewProps) {
  const [draft, setDraft] = useState<AppSettings | null>(settings);
  const [saving, setSaving] = useState(false);
  const [busyCa, setBusyCa] = useState<"install" | "uninstall" | null>(null);
  const [busyReset, setBusyReset] = useState(false);
  const [busyChromeInstall, setBusyChromeInstall] = useState(false);
  const [busyChromeRegister, setBusyChromeRegister] = useState(false);
  const [busyAutostart, setBusyAutostart] = useState(false);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [copiedPath, setCopiedPath] = useState(false);
  const [installResult, setInstallResult] = useState<ChromeInstallLaunchResult | null>(null);
  const [extensionId, setExtensionId] = useState(
    chromeStatus?.extension_id ??
      chromeStatus?.default_extension_id ??
      DEFAULT_CHROME_EXTENSION_ID
  );

  useEffect(() => {
    if (settings) {
      setDraft(settings);
    }
  }, [settings]);

  useEffect(() => {
    const resolved =
      chromeStatus?.extension_id ??
      chromeStatus?.default_extension_id ??
      DEFAULT_CHROME_EXTENSION_ID;
    setExtensionId((prev) => (prev ? prev : resolved));
  }, [chromeStatus?.extension_id, chromeStatus?.default_extension_id]);

  const copyExtensionDirPath = async (dirPath: string | null) => {
    if (!dirPath) return;
    try {
      await navigator.clipboard.writeText(dirPath);
      setCopiedPath(true);
      setTimeout(() => setCopiedPath(false), 2500);
    } catch {
      // silent fallback
    }
  };

  if (!draft) {
    return null;
  }

  const handleSave = async () => {
    setSaving(true);
    try {
      await onSaveSettings(draft);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Stack gap="md">
      <Card p="md">
        <Group justify="space-between" align="center" wrap="wrap">
          <div>
            <Title order={2}>Einstellungen</Title>
            <Text size="sm" c="dimmed">
              Systemstart, Proxy-Bindung (strikt 127.0.0.1), Root-CA, Chrome-Extension &amp;
              Notfall-Reset
            </Text>
          </div>
          <Button
            leftSection={<IconDeviceFloppy size={16} />}
            loading={saving}
            onClick={() => void handleSave()}
          >
            Einstellungen speichern
          </Button>
        </Group>
      </Card>

      <div className={layoutClasses.twoColGrid}>
        {/* Allgemein & Proxy */}
        <Card p="md">
          <Stack gap="md">
            <Group gap="xs">
              <ThemeIcon variant="light" color="red">
                <IconSettings size={17} />
              </ThemeIcon>
              <Title order={4}>Proxy &amp; Windows-Start</Title>
            </Group>

            <Switch
              label="Autostart mit Windows (HKCU)"
              description="Startet NetShieldWin automatisch beim Windows-Login im System-Tray (ohne Admin-Rechte)."
              checked={autostartEnabled}
              disabled={busyAutostart}
              onChange={async (e) => {
                const next = e.currentTarget.checked;
                setBusyAutostart(true);
                try {
                  await onToggleAutostart(next);
                  setDraft((prev) => (prev ? { ...prev, auto_start_windows: next } : prev));
                } finally {
                  setBusyAutostart(false);
                }
              }}
            />

            <Switch
              label="Windows-Systemproxy automatisch verwalten"
              description="Aktiviert beim Schutz-Start 127.0.0.1 und stellt beim Beenden den ursprünglichen Proxy wieder her."
              checked={draft.manage_system_proxy}
              onChange={(e) => {
                const checked = e.currentTarget.checked;
                setDraft((prev) => (prev ? { ...prev, manage_system_proxy: checked } : prev));
              }}
            />

            <Group grow align="flex-start">
              <NumberInput
                label="Lokaler Proxy-Port (127.0.0.1)"
                description="Wirksam nach Neustart des Schutzes"
                min={1024}
                max={65535}
                value={draft.proxy_port}
                onChange={(val) =>
                  setDraft((prev) =>
                    prev ? { ...prev, proxy_port: Number(val) || 8888 } : prev
                  )
                }
              />
              <Select
                label="Listen-Update-Intervall"
                description="Automatische Prüfung im Hintergrund"
                value={String(draft.list_update_interval_hours)}
                onChange={(val) =>
                  setDraft((prev) =>
                    prev ? { ...prev, list_update_interval_hours: Number(val) || 24 } : prev
                  )
                }
                data={[
                  { value: "6", label: "Alle 6 Stunden" },
                  { value: "12", label: "Alle 12 Stunden" },
                  { value: "24", label: "Alle 24 Stunden (Standard)" },
                  { value: "48", label: "Alle 48 Stunden" },
                ]}
              />
            </Group>

            <TextInput
              label="Windows Proxy-Ausnahmen (ProxyOverride)"
              classNames={{ input: "mono-text" }}
              value={draft.proxy_override}
              onChange={(e) => {
                const value = e.currentTarget.value;
                setDraft((prev) => (prev ? { ...prev, proxy_override: value } : prev));
              }}
            />
          </Stack>
        </Card>

        {/* Filterung, HTTPS & Darstellung */}
        <Card p="md">
          <Stack gap="md">
            <Group gap="xs">
              <ThemeIcon variant="light" color="red">
                <IconShieldCheck size={17} />
              </ThemeIcon>
              <Title order={4}>Filterung &amp; Darstellung</Title>
            </Group>

            <Switch
              label="Kosmetisches Filtern (CSS-Element-Hiding)"
              description="Standardmäßig EIN — entfernt leere Werbecontainer in HTML-Seiten (auf HTTPS-Bypass-Domains immer aus)."
              checked={draft.cosmetic_filtering_enabled}
              onChange={(e) => {
                const checked = e.currentTarget.checked;
                setDraft((prev) =>
                  prev ? { ...prev, cosmetic_filtering_enabled: checked } : prev
                );
              }}
            />

            <Switch
              label="HTTPS-Inspektion (lokaler MITM-Proxy)"
              description="Filtert Werbung & Tracker auch innerhalb von HTTPS-Verbindungen (erfordert installierte Root-CA)."
              checked={draft.https_inspection_enabled}
              onChange={(e) => {
                const checked = e.currentTarget.checked;
                setDraft((prev) =>
                  prev ? { ...prev, https_inspection_enabled: checked } : prev
                );
              }}
            />

            <Divider />

            <Group gap="xs" align="center">
              <IconPalette size={16} color="var(--mantine-color-dimmed)" />
              <Text size="sm" fw={600}>
                Homarr-Akzentfarbe
              </Text>
            </Group>

            <Select
              description="Oberflächen-Akzent im Stil des Homarr-Themes"
              value={accentColor}
              onChange={(val) => val && onChangeAccentColor(val as HomarrAccentColor)}
              data={HOMARR_ACCENT_OPTIONS.map((o) => ({ value: o.value, label: o.label }))}
            />
          </Stack>
        </Card>

        {/* Root-CA LocalMachine\ROOT */}
        <Card p="md">
          <Stack gap="sm" justify="space-between" h="100%">
            <Stack gap="sm">
              <Group justify="space-between">
                <Group gap="xs">
                  <ThemeIcon
                    variant="light"
                    color={caStatus?.installed_in_store ? "teal" : "yellow"}
                  >
                    <IconCertificate size={17} />
                  </ThemeIcon>
                  <Title order={4}>Root-CA (LocalMachine\ROOT)</Title>
                </Group>
                <Badge
                  color={caStatus?.installed_in_store ? "teal" : "yellow"}
                  variant="light"
                >
                  {caStatus?.installed_in_store ? "Installiert" : "Nicht installiert"}
                </Badge>
              </Group>

              <Text size="xs" c="dimmed">
                Nur das öffentliche Zertifikat wird per einmaliger UAC-Abfrage in{" "}
                <span className="mono-text">LocalMachine\ROOT</span> installiert. Der private
                Schlüssel verbleibt DPAPI-verschlüsselt im lokalen Benutzerprofil.
              </Text>

              {caStatus && (
                <Paper p="xs">
                  <Stack gap={4}>
                    <Text size="xs" className="mono-text" truncate>
                      Subject: {caStatus.subject}
                    </Text>
                    <Text size="xs" c="dimmed" className="mono-text" truncate>
                      SHA-256: {caStatus.thumbprint_sha256 ?? "Noch nicht initialisiert"}
                    </Text>
                    {caStatus.cert_path && (
                      <Text size="xs" c="dimmed" className="mono-text" truncate>
                        Datei: {caStatus.cert_path}
                      </Text>
                    )}
                  </Stack>
                </Paper>
              )}
            </Stack>

            <Group gap="sm">
              <Button
                color="teal"
                leftSection={<IconCertificate size={16} />}
                loading={busyCa === "install"}
                onClick={async () => {
                  setBusyCa("install");
                  try {
                    await onInstallCa();
                  } finally {
                    setBusyCa(null);
                  }
                }}
              >
                Root-CA installieren (1-Klick)
              </Button>
              <Button
                variant="light"
                color="red"
                leftSection={<IconTrash size={16} />}
                loading={busyCa === "uninstall"}
                onClick={async () => {
                  setBusyCa("uninstall");
                  try {
                    await onUninstallCa();
                  } finally {
                    setBusyCa(null);
                  }
                }}
              >
                Deinstallieren
              </Button>
            </Group>
          </Stack>
        </Card>

        {/* Chrome-Extension 1-Klick installieren */}
        <Card p="md">
          <Stack gap="sm" justify="space-between" h="100%">
            <Stack gap="sm">
              <Group justify="space-between">
                <Group gap="xs">
                  <ThemeIcon
                    variant="light"
                    color={chromeStatus?.registered ? "teal" : "red"}
                  >
                    <IconBrandChrome size={17} />
                  </ThemeIcon>
                  <Title order={4}>Chrome-Extension</Title>
                </Group>
                <Badge
                  color={chromeStatus?.registered ? "teal" : "gray"}
                  variant="light"
                >
                  {chromeStatus?.registered ? "Verbunden (HKCU)" : "Nicht verbunden"}
                </Badge>
              </Group>

              <Text size="xs" c="dimmed">
                Registriert den Native-Messaging-Host (<span className="mono-text">com.netshield.win</span>)
                automatisch mit fester Extension-ID ohne Admin-Rechte (Chrome, Edge, Brave), öffnet
                den Extension-Ordner und startet <span className="mono-text">chrome://extensions</span>.
              </Text>

              <Button
                leftSection={<IconBrandChrome size={17} />}
                loading={busyChromeInstall}
                onClick={async () => {
                  setBusyChromeInstall(true);
                  try {
                    const customId =
                      advancedOpen && extensionId.trim() !== DEFAULT_CHROME_EXTENSION_ID
                        ? extensionId.trim()
                        : null;
                    const res = await onInstallChromeExtension(customId);
                    if (res) {
                      setInstallResult(res);
                      await copyExtensionDirPath(res.extension_dir_path);
                    }
                  } finally {
                    setBusyChromeInstall(false);
                  }
                }}
              >
                Chrome-Extension installieren
              </Button>

              {installResult && (
                <Paper p="sm">
                  <Stack gap="xs">
                    <Group gap={6} wrap="wrap">
                      <Badge size="xs" variant="light" color="teal">
                        HKCU registriert
                      </Badge>
                      <Badge
                        size="xs"
                        variant="light"
                        color={installResult.explorer_opened ? "teal" : "yellow"}
                      >
                        {installResult.explorer_opened
                          ? "Explorer geöffnet"
                          : "Ordner manuell öffnen"}
                      </Badge>
                      <Badge
                        size="xs"
                        variant="light"
                        color={installResult.chrome_opened ? "teal" : "yellow"}
                      >
                        {installResult.chrome_opened
                          ? "chrome://extensions geöffnet"
                          : "Chrome nicht gefunden — bitte manuell öffnen"}
                      </Badge>
                    </Group>

                    <Text size="xs" fw={600}>
                      Fertigstellung in 2 Schritten:
                    </Text>
                    <Stack gap={4}>
                      <Text size="xs" c="dimmed">
                        1. In Chrome oben rechts <strong>Entwicklermodus</strong> aktivieren.
                      </Text>
                      <Text size="xs" c="dimmed">
                        2. Den geöffneten Ordner{" "}
                        <span className="mono-text">chrome-extension</span> per{" "}
                        <strong>Drag &amp; Drop</strong> ins Chrome-Fenster ziehen — die Verbindung
                        steht sofort automatisch.
                      </Text>
                    </Stack>

                    {installResult.extension_dir_path && (
                      <Group justify="space-between" gap="xs" wrap="nowrap">
                        <Text
                          size="xs"
                          c="dimmed"
                          className="mono-text"
                          truncate
                          style={{ flex: 1 }}
                        >
                          {installResult.extension_dir_path}
                        </Text>
                        <Button
                          size="compact-xs"
                          variant="light"
                          color={copiedPath ? "teal" : "gray"}
                          leftSection={
                            copiedPath ? <IconCheck size={12} /> : <IconCopy size={12} />
                          }
                          onClick={() =>
                            void copyExtensionDirPath(installResult.extension_dir_path)
                          }
                        >
                          {copiedPath ? "Kopiert" : "Ordner-Pfad kopieren"}
                        </Button>
                      </Group>
                    )}
                  </Stack>
                </Paper>
              )}

              {!installResult && chromeStatus && (
                <Group justify="space-between" gap="xs" wrap="wrap">
                  <Text size="xs" c="dimmed">
                    {chromeStatus.message}
                    {chromeStatus.registered_browsers.length > 0
                      ? ` (${chromeStatus.registered_browsers.join(", ")})`
                      : ""}
                  </Text>
                  {chromeStatus.extension_dir_path && (
                    <Button
                      size="compact-xs"
                      variant="subtle"
                      color="gray"
                      leftSection={
                        copiedPath ? <IconCheck size={12} /> : <IconFolderOpen size={12} />
                      }
                      onClick={() =>
                        void copyExtensionDirPath(chromeStatus.extension_dir_path)
                      }
                    >
                      {copiedPath ? "Pfad kopiert" : "Ordner-Pfad kopieren"}
                    </Button>
                  )}
                </Group>
              )}
            </Stack>

            <div>
              <Button
                variant="subtle"
                color="gray"
                size="xs"
                px={4}
                rightSection={
                  advancedOpen ? <IconChevronUp size={14} /> : <IconChevronDown size={14} />
                }
                onClick={() => setAdvancedOpen((o) => !o)}
              >
                Erweitert (z. B. eigene Chrome-Web-Store-ID)
              </Button>

              <Collapse in={advancedOpen}>
                <Paper p="xs" mt="xs">
                  <Stack gap="xs">
                    <TextInput
                      size="xs"
                      label="Extension-ID (Standard: feste NetShieldWin-ID)"
                      placeholder={DEFAULT_CHROME_EXTENSION_ID}
                      classNames={{ input: "mono-text" }}
                      value={extensionId}
                      onChange={(e) => setExtensionId(e.currentTarget.value)}
                    />
                    <Group justify="space-between" gap="xs" wrap="wrap">
                      <Text size="xs" c="dimmed" className="mono-text">
                        Standard: {DEFAULT_CHROME_EXTENSION_ID}
                      </Text>
                      <Button
                        size="xs"
                        variant="light"
                        color="blue"
                        leftSection={<IconPlugConnected size={14} />}
                        loading={busyChromeRegister}
                        onClick={async () => {
                          setBusyChromeRegister(true);
                          try {
                            await onRegisterChromeExtension(extensionId);
                          } finally {
                            setBusyChromeRegister(false);
                          }
                        }}
                      >
                        Nur HKCU-Host registrieren
                      </Button>
                    </Group>
                  </Stack>
                </Paper>
              </Collapse>
            </div>
          </Stack>
        </Card>
      </div>

      <SoftwareUpdatesCard />

      <Alert
        color="red"
        variant="light"
        radius="lg"
        icon={<IconAlertTriangle size={20} />}
        title="Notfall-Wiederherstellung — Windows-Systemproxy"
      >
        <Group justify="space-between" align="center" wrap="wrap" gap="sm">
          <Text size="sm">
            Falls nach einem ungewöhnlichen Systemereignis kein Internetzugriff möglich ist,
            deaktiviert dieser Button sofort den Windows-Systemproxy und löscht das aktive
            Proxy-Backup.
          </Text>
          <Button
            color="red"
            leftSection={<IconRestore size={16} />}
            loading={busyReset}
            onClick={async () => {
              setBusyReset(true);
              try {
                await onResetSystemProxy();
              } finally {
                setBusyReset(false);
              }
            }}
          >
            Systemproxy jetzt zurücksetzen
          </Button>
        </Group>
      </Alert>
    </Stack>
  );
}

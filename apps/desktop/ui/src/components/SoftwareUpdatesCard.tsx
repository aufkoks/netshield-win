"use client";

import { useEffect, useState } from "react";
import {
  Alert,
  Badge,
  Button,
  Card,
  Collapse,
  Group,
  Paper,
  SegmentedControl,
  Stack,
  Text,
  TextInput,
  ThemeIcon,
  Title,
} from "@mantine/core";
import {
  IconCheck,
  IconChevronDown,
  IconChevronUp,
  IconDeviceFloppy,
  IconDownload,
  IconRefresh,
  IconShieldCheck,
  IconAlertCircle,
} from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import type {
  UpdateCheckResult,
  UpdateSourceKind,
  UpdaterConfig,
} from "@/types/contracts";

export function SoftwareUpdatesCard() {
  const [config, setConfig] = useState<UpdaterConfig>({
    source_kind: "github_release",
    remote_url: "https://api.github.com/repos/aufkoks/netshield-win/releases/latest",
    local_dir: "",
  });
  const [checkResult, setCheckResult] = useState<UpdateCheckResult | null>(null);
  const [configOpen, setConfigOpen] = useState(false);
  const [checking, setChecking] = useState(false);
  const [savingCfg, setSavingCfg] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [feedback, setFeedback] = useState<{ color: string; text: string } | null>(null);

  useEffect(() => {
    void desktopApi
      .getUpdaterConfig()
      .then((cfg) => setConfig(cfg))
      .catch(() => {
        // ignore initial read error
      });
  }, []);

  const handleCheck = async () => {
    setChecking(true);
    setFeedback(null);
    try {
      const res = await desktopApi.checkAppUpdate();
      setCheckResult(res);
    } catch (err) {
      setFeedback({
        color: "red",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setChecking(false);
    }
  };

  const handleSaveConfig = async () => {
    setSavingCfg(true);
    setFeedback(null);
    try {
      const saved = await desktopApi.setUpdaterConfig(config);
      setConfig(saved);
      setFeedback({ color: "teal", text: "Update-Quelle gespeichert." });
    } catch (err) {
      setFeedback({
        color: "red",
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setSavingCfg(false);
    }
  };

  const handleInstall = async () => {
    setInstalling(true);
    setFeedback(null);
    try {
      const res = await desktopApi.installAppUpdate();
      setFeedback({ color: "teal", text: res.message });
    } catch (err) {
      setFeedback({
        color: "red",
        text: err instanceof Error ? err.message : String(err),
      });
      setInstalling(false);
    }
  };

  const badgeColor = checkResult?.update_available
    ? "teal"
    : checkResult?.source_configured
      ? "gray"
      : "yellow";

  const badgeLabel = checkResult?.update_available
    ? `Update v${checkResult.latest_version} verfügbar`
    : checkResult?.source_configured
      ? "Aktuell"
      : "Keine Quelle konfiguriert";

  return (
    <Card p="md" data-testid="software-updates-card">
      <Stack gap="sm">
        <Group justify="space-between" align="center" wrap="wrap" gap="sm">
          <Group gap="xs">
            <ThemeIcon variant="light" color={checkResult?.update_available ? "teal" : "red"}>
              <IconDownload size={17} />
            </ThemeIcon>
            <div>
              <Group gap="xs">
                <Title order={4}>Software-Updates</Title>
                <Badge size="xs" variant="default" className="mono-text">
                  v{checkResult?.current_version ?? "0.1.0"}
                </Badge>
                <Badge size="xs" variant="light" color={badgeColor}>
                  {badgeLabel}
                </Badge>
              </Group>
              <Text size="xs" c="dimmed">
                1-Klick-Prüfung &amp; Installation mit SHA-256-Verifikation und sicherem Proxy-Restore vor dem Neustart
              </Text>
            </div>
          </Group>

          <Group gap="xs">
            <Button
              size="xs"
              variant="light"
              leftSection={<IconRefresh size={14} />}
              loading={checking}
              onClick={() => void handleCheck()}
            >
              Nach Updates suchen
            </Button>
            {checkResult?.update_available && (
              <Button
                size="xs"
                color="teal"
                leftSection={<IconDownload size={14} />}
                loading={installing}
                onClick={() => void handleInstall()}
              >
                Update v{checkResult.latest_version} installieren &amp; neu starten
              </Button>
            )}
          </Group>
        </Group>

        {checkResult && (
          <Paper p="sm">
            <Stack gap={6}>
              <Group justify="space-between" wrap="wrap" gap="xs">
                <Text size="xs" fw={500}>
                  {checkResult.message}
                </Text>
                {checkResult.expected_sha256 && (
                  <Badge
                    size="xs"
                    variant="light"
                    color="teal"
                    leftSection={<IconShieldCheck size={11} />}
                  >
                    SHA-256 vorhanden
                  </Badge>
                )}
              </Group>

              {checkResult.asset_name && (
                <Text size="xs" c="dimmed" className="mono-text">
                  Installer: {checkResult.asset_name}
                </Text>
              )}

              {checkResult.release_notes && (
                <Text size="xs" c="dimmed" style={{ whiteSpace: "pre-wrap" }}>
                  {checkResult.release_notes}
                </Text>
              )}
            </Stack>
          </Paper>
        )}

        {feedback && (
          <Alert
            color={feedback.color}
            variant="light"
            p="xs"
            icon={
              feedback.color === "teal" ? (
                <IconCheck size={14} />
              ) : (
                <IconAlertCircle size={14} />
              )
            }
          >
            <Text size="xs">{feedback.text}</Text>
          </Alert>
        )}

        <div>
          <Button
            variant="subtle"
            color="gray"
            size="xs"
            px={4}
            rightSection={
              configOpen ? <IconChevronUp size={14} /> : <IconChevronDown size={14} />
            }
            onClick={() => setConfigOpen((o) => !o)}
          >
            Update-Quelle konfigurieren
          </Button>

          <Collapse in={configOpen}>
            <Paper p="sm" mt="xs">
              <Stack gap="sm">
                <SegmentedControl
                  size="xs"
                  value={config.source_kind}
                  onChange={(val) =>
                    setConfig((prev) => ({
                      ...prev,
                      source_kind: val as UpdateSourceKind,
                    }))
                  }
                  data={[
                    { value: "github_release", label: "GitHub Releases / JSON-Feed" },
                    { value: "local_dir", label: "Lokaler / Netzwerk-Ordner" },
                  ]}
                />

                {config.source_kind === "github_release" ? (
                  <TextInput
                    size="xs"
                    label="Release-API- oder Manifest-URL"
                    placeholder="https://api.github.com/repos/aufkoks/netshield-win/releases/latest"
                    classNames={{ input: "mono-text" }}
                    value={config.remote_url}
                    onChange={(e) => {
                      const v = e.currentTarget.value;
                      setConfig((prev) => ({ ...prev, remote_url: v }));
                    }}
                  />
                ) : (
                  <TextInput
                    size="xs"
                    label="Pfad zum Release-Ordner (z. B. dist\installers)"
                    placeholder="C:\Pfad\zu\dist\installers"
                    classNames={{ input: "mono-text" }}
                    value={config.local_dir}
                    onChange={(e) => {
                      const v = e.currentTarget.value;
                      setConfig((prev) => ({ ...prev, local_dir: v }));
                    }}
                  />
                )}

                <Group justify="flex-end">
                  <Button
                    size="xs"
                    variant="light"
                    leftSection={<IconDeviceFloppy size={14} />}
                    loading={savingCfg}
                    onClick={() => void handleSaveConfig()}
                  >
                    Quelle speichern
                  </Button>
                </Group>
              </Stack>
            </Paper>
          </Collapse>
        </div>
      </Stack>
    </Card>
  );
}

"use client";

import { useEffect, useState } from "react";
import {
  ActionIcon,
  Badge,
  Button,
  Code,
  CopyButton,
  Modal,
  NumberInput,
  SegmentedControl,
  Select,
  Stack,
  Switch,
  Text,
  TextInput,
  Title,
  useMantineColorScheme,
  type MantineColorScheme,
} from "@mantine/core";
import { IconCheck, IconCopy } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { useNetShield } from "@/components/NetShieldProvider";
import { PageHead, Row, Rows, Section } from "@/components/ui";
import type { AppSettings, UpdateCheckResult, UpdaterConfig } from "@/types/contracts";
import classes from "./SettingsView.module.css";

type BooleanSetting = {
  [K in keyof AppSettings]: AppSettings[K] extends boolean ? K : never;
}[keyof AppSettings];

function Toggle({ name, title, hint, disabled }: { name: BooleanSetting; title: string; hint: string; disabled?: boolean }) {
  const { config, saveSettings } = useNetShield();
  return (
    <Row title={title} hint={hint}>
      <Switch
        checked={config.settings[name]}
        disabled={disabled}
        aria-label={title}
        onChange={(e) => saveSettings({ [name]: e.currentTarget.checked })}
      />
    </Row>
  );
}

function Certificate() {
  const { status, run } = useNetShield();
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const installed = status.ca_status.installed_in_store;
  const act = async (action: () => Promise<unknown>, done: string) => {
    setConfirm(false);
    setBusy(true);
    await run(action, done);
    setBusy(false);
  };

  return (
    <>
      <Row
        title={
          <>
            Sicherheitszertifikat{" "}
            <Badge ml={6} variant="light" color={installed ? "mint" : "honey"} tt="none">
              {installed ? "Installiert" : "Fehlt"}
            </Badge>
          </>
        }
        hint="Damit kann NetShieldWin Werbung auch in verschlüsselten Webseiten entfernen. Es wurde auf deinem PC erzeugt, und der Schlüssel dazu verlässt ihn nie."
      >
        {installed ? (
          <Button variant="default" loading={busy} onClick={() => setConfirm(true)}>
            Entfernen
          </Button>
        ) : (
          <Button loading={busy} onClick={() => act(desktopApi.installCa, "Zertifikat installiert")}>
            Installieren
          </Button>
        )}
      </Row>
      <Modal opened={confirm} onClose={() => setConfirm(false)} title={<Title order={2}>Zertifikat entfernen?</Title>}>
        <Text>
          Danach werden nur noch ganze Werbeadressen gesperrt. Auf vielen Webseiten erscheint wieder Werbung.
          Du kannst es jederzeit neu installieren.
        </Text>
        <div className={classes.buttons}>
          <Button variant="default" onClick={() => setConfirm(false)}>
            Behalten
          </Button>
          <Button color="coral" onClick={() => act(desktopApi.uninstallCa, "Zertifikat entfernt")}>
            Zertifikat entfernen
          </Button>
        </div>
      </Modal>
    </>
  );
}

function Browser() {
  const { chrome, run } = useNetShield();
  const [busy, setBusy] = useState(false);
  const path = chrome.extension_dir_path;

  return (
    <Rows>
      <Row
        title={
          <>
            Verbindung zum Browser{" "}
            <Badge ml={6} variant="light" color={chrome.registered ? "mint" : "gray"} tt="none">
              {chrome.registered ? "Eingerichtet" : "Nicht eingerichtet"}
            </Badge>
          </>
        }
        hint={
          chrome.registered_browsers.length
            ? `Vorbereitet für ${chrome.registered_browsers.join(", ")}.`
            : "Steuert den Schutz pro Webseite. Für Chrome, Edge und Brave."
        }
      >
        <Button
          variant={chrome.registered ? "default" : "filled"}
          loading={busy}
          onClick={async () => {
            setBusy(true);
            await run(async () => {
              const result = await desktopApi.installChromeExtension();
              if (!result.chrome_opened) {
                throw new Error("Chrome wurde nicht gefunden. Öffne die Seite chrome://extensions von Hand.");
              }
            }, "Ordner und Browser geöffnet");
            setBusy(false);
          }}
        >
          {chrome.registered ? "Erneut öffnen" : "Einrichten"}
        </Button>
      </Row>
      <ol className={classes.steps}>
        <li>Klicke auf „Einrichten“. Es öffnen sich ein Ordner und die Erweiterungsseite deines Browsers.</li>
        <li>Schalte im Browser oben rechts den Entwicklermodus ein.</li>
        <li>Ziehe den Ordner in das Browserfenster.</li>
      </ol>
      {path && (
        <div className={classes.path}>
          <Code>{path}</Code>
          <CopyButton value={path}>
            {({ copied, copy }) => (
              <ActionIcon variant="subtle" color="gray" size={40} onClick={copy} aria-label="Ordnerpfad kopieren">
                {copied ? <IconCheck size={18} /> : <IconCopy size={18} />}
              </ActionIcon>
            )}
          </CopyButton>
        </div>
      )}
    </Rows>
  );
}

function Updates() {
  const { run } = useNetShield();
  const [result, setResult] = useState<UpdateCheckResult | null>(null);
  const [busy, setBusy] = useState(false);
  const act = async (action: () => Promise<unknown>) => {
    setBusy(true);
    await run(action);
    setBusy(false);
  };

  return (
    <Row
      title={`Version ${process.env.NEXT_PUBLIC_APP_VERSION}`}
      hint={result?.message ?? "Prüft, ob es eine neuere Version gibt."}
    >
      {result?.update_available ? (
        <Button loading={busy} onClick={() => act(desktopApi.installAppUpdate)}>
          Version {result.latest_version} installieren
        </Button>
      ) : (
        <Button
          variant="default"
          loading={busy}
          onClick={() => act(async () => setResult(await desktopApi.checkAppUpdate()))}
        >
          Nach Updates suchen
        </Button>
      )}
    </Row>
  );
}

function Advanced() {
  const { config, saveSettings, run } = useNetShield();
  const { settings } = config;
  const [port, setPort] = useState<number | string>(settings.proxy_port);
  const [override, setOverride] = useState(settings.proxy_override);
  const [updater, setUpdater] = useState<UpdaterConfig | null>(null);
  useEffect(() => setPort(settings.proxy_port), [settings.proxy_port]);
  useEffect(() => setOverride(settings.proxy_override), [settings.proxy_override]);
  useEffect(() => {
    void desktopApi.getUpdaterConfig().then(setUpdater).catch(() => undefined);
  }, []);

  const badPort = typeof port !== "number" || port < 1024 || port > 65535;
  const local = updater?.source_kind === "local_dir";

  return (
    <Rows>
      <Toggle
        name="manage_system_proxy"
        title="Windows automatisch einstellen"
        hint="Trägt NetShieldWin beim Einschalten in die Windows-Netzwerkeinstellungen ein und stellt sie beim Ausschalten wieder her."
      />
      <form
        className={classes.field}
        onSubmit={(e) => {
          e.preventDefault();
          if (!badPort) void saveSettings({ proxy_port: port }, "Port geändert");
        }}
      >
        <NumberInput
          label="Lokaler Port"
          description="Nur ändern, wenn ein anderes Programm den Port benutzt."
          value={port}
          onChange={setPort}
          allowDecimal={false}
          allowNegative={false}
          hideControls
          error={badPort && "Wähle eine Zahl zwischen 1024 und 65535."}
        />
        <Button type="submit" variant="default" disabled={badPort || port === settings.proxy_port}>
          Port speichern
        </Button>
      </form>
      <form
        className={classes.field}
        onSubmit={(e) => {
          e.preventDefault();
          void saveSettings({ proxy_override: override }, "Adressen gespeichert");
        }}
      >
        <TextInput
          label="Adressen, die Windows direkt verbindet"
          description="Zum Beispiel Geräte im Firmennetz, getrennt durch Semikolon."
          placeholder="intranet.firma.de;*.firma.lan"
          value={override}
          onChange={(e) => setOverride(e.currentTarget.value)}
        />
        <Button type="submit" variant="default" disabled={override === settings.proxy_override}>
          Adressen speichern
        </Button>
      </form>
      {updater && (
        <form
          className={classes.field}
          onSubmit={(e) => {
            e.preventDefault();
            void run(
              async () => setUpdater(await desktopApi.setUpdaterConfig(updater)),
              "Update-Quelle gespeichert"
            );
          }}
        >
          <Stack gap={10}>
            <Select
              label="Updates laden von"
              value={updater.source_kind}
              allowDeselect={false}
              data={[
                { value: "github_release", label: "Internet" },
                { value: "local_dir", label: "Ordner oder Netzlaufwerk" },
              ]}
              onChange={(v) => v && setUpdater({ ...updater, source_kind: v as UpdaterConfig["source_kind"] })}
            />
            <TextInput
              label={local ? "Pfad zum Ordner" : "Adresse"}
              value={local ? updater.local_dir : updater.remote_url}
              onChange={(e) =>
                setUpdater({ ...updater, [local ? "local_dir" : "remote_url"]: e.currentTarget.value })
              }
            />
          </Stack>
          <Button type="submit" variant="default">
            Quelle speichern
          </Button>
        </form>
      )}
    </Rows>
  );
}

export function SettingsView() {
  const { config, autostart, run, saveSettings } = useNetShield();
  const { colorScheme, setColorScheme } = useMantineColorScheme();
  const [resetting, setResetting] = useState(false);

  return (
    <>
      <PageHead title="Einstellungen">Änderungen gelten sofort.</PageHead>

      <Section title="Allgemein">
        <Rows>
          <Row title="Mit Windows starten" hint="NetShieldWin startet nach der Anmeldung unauffällig neben der Uhr.">
            <Switch
              checked={autostart}
              aria-label="Mit Windows starten"
              onChange={(e) => {
                const enabled = e.currentTarget.checked;
                void run(() => desktopApi.setAutostartEnabled(enabled));
              }}
            />
          </Row>
          <Row title="Aussehen">
            <SegmentedControl
              value={colorScheme}
              onChange={(v) => setColorScheme(v as MantineColorScheme)}
              aria-label="Aussehen"
              data={[
                { value: "dark", label: "Dunkel" },
                { value: "light", label: "Hell" },
                { value: "auto", label: "Wie Windows" },
              ]}
            />
          </Row>
        </Rows>
      </Section>

      <Section title="Schutz">
        <Rows>
          <Certificate />
          <Toggle
            name="https_inspection_enabled"
            title="Verschlüsselte Webseiten filtern"
            hint="Nötig für fast alle Webseiten. Banken und Programme aus dem Katalog sind immer ausgenommen."
          />
          <Toggle
            name="browser_only_inspection"
            title="Nur Browser genau prüfen"
            hint="Empfohlen. Bei anderen Programmen wird nur die Adresse geprüft, damit Spiele und Chats störungsfrei laufen."
            disabled={!config.settings.https_inspection_enabled}
          />
          <Toggle
            name="cosmetic_filtering_enabled"
            title="Leere Werbeflächen ausblenden"
            hint="Entfernt die Lücken, die nach dem Abfangen übrig bleiben."
          />
          <Row title="Filterlisten aktualisieren">
            <Select
              w={180}
              value={String(config.settings.list_update_interval_hours)}
              allowDeselect={false}
              aria-label="Filterlisten aktualisieren"
              data={[
                { value: "6", label: "Alle 6 Stunden" },
                { value: "12", label: "Alle 12 Stunden" },
                { value: "24", label: "Täglich" },
                { value: "48", label: "Alle 2 Tage" },
              ]}
              onChange={(v) => v && saveSettings({ list_update_interval_hours: Number(v) })}
            />
          </Row>
        </Rows>
      </Section>

      <div id="browser" className={classes.anchor}>
        <Section title="Browser-Erweiterung">
          <Browser />
        </Section>
      </div>

      <Section title="Hilfe">
        <Rows>
          <Updates />
          <Row
            title="Kein Internet mehr?"
            hint="Schaltet den Schutz aus und entfernt NetShieldWin aus den Windows-Netzwerkeinstellungen. Deine Regeln bleiben erhalten."
          >
            <Button
              color="coral"
              variant="light"
              loading={resetting}
              onClick={async () => {
                setResetting(true);
                await run(desktopApi.resetSystemProxy, "Verbindung zurückgesetzt, der Schutz ist aus");
                setResetting(false);
              }}
            >
              Verbindung reparieren
            </Button>
          </Row>
        </Rows>
      </Section>

      <Section title="Erweitert">
        <Advanced />
      </Section>
    </>
  );
}

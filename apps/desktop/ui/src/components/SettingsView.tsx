"use client";

import { useEffect, useMemo, useState } from "react";
import {
  ActionIcon,
  Button,
  Code,
  CopyButton,
  Modal,
  NumberInput,
  SegmentedControl,
  Select,
  Switch,
  Text,
  TextInput,
  Title,
  useMantineColorScheme,
  type MantineColorScheme,
} from "@mantine/core";
import { IconCheck, IconCopy } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { useCalm } from "@/components/AppShell";
import { programName } from "@/components/format";
import { useNetShield } from "@/components/NetShieldProvider";
import { Card, Empty, More, PageHead, Row, RowButton, Section } from "@/components/ui";
import ui from "@/components/ui.module.css";
import { LANGUAGES, useI18n, type Language } from "@/i18n";
import type { AppSettings, BrowserStatus, UpdateCheckResult, UpdaterConfig } from "@/types/contracts";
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

function General() {
  const { autostart, run } = useNetShield();
  const { t, language, setLanguage } = useI18n();
  const { colorScheme, setColorScheme } = useMantineColorScheme();
  const [calm, setCalm] = useCalm();
  const s = t.settings;

  return (
    <Section title={s.general}>
      <Row title={s.language}>
        <Select
          w={160}
          value={language}
          allowDeselect={false}
          aria-label={s.language}
          data={Object.entries(LANGUAGES).map(([value, label]) => ({ value, label }))}
          onChange={(v) => v && setLanguage(v as Language)}
        />
      </Row>
      <Row title={s.autostart} hint={s.autostartHint}>
        <Switch
          checked={autostart}
          aria-label={s.autostart}
          onChange={(e) => {
            const enabled = e.currentTarget.checked;
            void run(() => desktopApi.setAutostartEnabled(enabled));
          }}
        />
      </Row>
      <Row title={s.calm} hint={s.calmHint}>
        <Switch checked={calm} aria-label={s.calm} onChange={(e) => setCalm(e.currentTarget.checked)} />
      </Row>
      <Row title={s.look}>
        <SegmentedControl
          value={colorScheme}
          onChange={(v) => setColorScheme(v as MantineColorScheme)}
          aria-label={s.look}
          data={[
            { value: "dark", label: s.dark },
            { value: "light", label: s.light },
            { value: "auto", label: s.system },
          ]}
        />
      </Row>
    </Section>
  );
}

function Certificate() {
  const { status, run } = useNetShield();
  const { t } = useI18n();
  const s = t.settings;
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
      <Row title={s.cert} hint={installed ? s.certOn : s.certOff}>
        {installed ? (
          <Button loading={busy} onClick={() => setConfirm(true)}>
            {s.remove}
          </Button>
        ) : (
          <Button variant="filled" loading={busy} onClick={() => act(desktopApi.installCa, s.certInstalled)}>
            {s.install}
          </Button>
        )}
      </Row>
      <Modal
        opened={confirm}
        onClose={() => setConfirm(false)}
        closeButtonProps={{ "aria-label": t.close }}
        title={<Title order={2}>{s.certAsk}</Title>}
      >
        <Text>{s.certAskHint}</Text>
        <div className={classes.buttons}>
          <Button onClick={() => setConfirm(false)}>{s.keep}</Button>
          <Button variant="filled" data-danger onClick={() => act(desktopApi.uninstallCa, s.certRemoved)}>
            {s.remove}
          </Button>
        </div>
      </Modal>
    </>
  );
}

/** Programme außerhalb des Katalogs, von denen zuletzt etwas blockiert wurde. */
function Trouble() {
  const { events, programNames, bypass, run } = useNetShield();
  const { t, num } = useI18n();
  const s = t.settings;
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const programs = useMemo(() => {
    const free = new Set(bypass.filter((b) => b.enabled).map((b) => b.pattern));
    const seen = new Map<string, Set<string>>();
    for (const ev of events) {
      if (ev.disposition !== "blocked" || !ev.process || free.has(ev.host)) continue;
      // Browser und bekannte Programme haben einen Klarnamen und gehören nicht hierher.
      if (programName(ev.process, programNames) !== ev.process) continue;
      seen.set(ev.process, (seen.get(ev.process) ?? new Set()).add(ev.host));
    }
    return [...seen].slice(0, 8);
  }, [events, bypass, programNames]);

  return (
    <>
      <RowButton title={s.trouble} hint={s.troubleHint} onClick={() => setOpen(true)} />
      <Modal
        opened={open}
        onClose={() => setOpen(false)}
        closeButtonProps={{ "aria-label": t.close }}
        title={<Title order={2}>{s.trouble}</Title>}
      >
        {programs.length ? (
          <>
            <Text mb={12}>{s.troubleIntro}</Text>
            <div className={`${classes.list} ${ui.divided}`}>
              {programs.map(([process, hosts]) => (
                <Row
                  key={process}
                  title={process}
                  hint={`${[...hosts].slice(0, 3).join(", ")}${hosts.size > 3 ? ` ${s.and(num(hosts.size - 3))}` : ""}`}
                >
                  <Button
                    loading={busy === process}
                    onClick={async () => {
                      setBusy(process);
                      await run(async () => {
                        for (const host of hosts) await desktopApi.addBypassDomain(host);
                      }, s.unblocked(process));
                      setBusy(null);
                    }}
                  >
                    {s.unblock}
                  </Button>
                </Row>
              ))}
            </div>
          </>
        ) : (
          <Empty title={s.troubleNone}>{s.troubleNoneHint}</Empty>
        )}
      </Modal>
    </>
  );
}

function Repair() {
  const { run } = useNetShield();
  const { t } = useI18n();
  const [busy, setBusy] = useState(false);
  return (
    <Row title={t.settings.noNet} hint={t.settings.noNetHint}>
      <Button
        loading={busy}
        onClick={async () => {
          setBusy(true);
          await run(desktopApi.resetSystemProxy, t.settings.repaired);
          setBusy(false);
        }}
      >
        {t.settings.repair}
      </Button>
    </Row>
  );
}

function ExtensionSteps({ browser }: { browser: BrowserStatus }) {
  const { t } = useI18n();
  const s = t.settings;
  if (browser.one_click) return <Text>{s.extOneClick}</Text>;
  const firefox = browser.id === "firefox";

  return (
    <>
      <ol className={classes.steps}>
        <li>
          {s.extOpen(browser.name)}
          <div className={classes.path}>
            <Code>{browser.extensions_page}</Code>
            <CopyButton value={browser.extensions_page}>
              {({ copied, copy }) => (
                <ActionIcon variant="subtle" color="gray" size={44} onClick={copy} aria-label={s.copyAddress}>
                  {copied ? <IconCheck size={20} /> : <IconCopy size={20} />}
                </ActionIcon>
              )}
            </CopyButton>
          </div>
        </li>
        {!firefox && <li>{s.extDevMode}</li>}
        <li>{firefox ? s.extFirefox : s.extDrag}</li>
      </ol>
      {firefox && (
        <Text size="sm" c="dimmed">
          {s.extFirefoxNote}
        </Text>
      )}
    </>
  );
}

function Extension() {
  const { browsers, run } = useNetShield();
  const { t } = useI18n();
  const s = t.settings;
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [next, setNext] = useState<BrowserStatus | null>(null);
  const connected = browsers.filter((b) => b.connected).map((b) => b.name);
  const close = () => {
    setOpen(false);
    setNext(null);
  };

  return (
    <>
      <Row title={s.extension} hint={connected.length ? s.extensionOn(connected.join(", ")) : s.extensionHint}>
        <Button onClick={() => setOpen(true)}>{s.setUp}</Button>
      </Row>
      <Modal
        opened={open}
        onClose={close}
        closeButtonProps={{ "aria-label": t.close }}
        title={<Title order={2}>{next ? s.extNext : s.extension}</Title>}
      >
        {next ? (
          <>
            <ExtensionSteps browser={next} />
            <Button fullWidth variant="filled" mt={24} onClick={close}>
              {s.done}
            </Button>
          </>
        ) : (
          <>
            <Text mb={12}>{browsers.length ? s.extPick : s.extNone}</Text>
            <div className={`${classes.list} ${ui.divided}`}>
              {browsers.map((browser) => (
                <Row key={browser.id} title={browser.name} hint={browser.connected && s.extReady}>
                  <Button
                    aria-label={`${browser.name}: ${s.setUp}`}
                    loading={busy === browser.id}
                    onClick={async () => {
                      setBusy(browser.id);
                      if (await run(() => desktopApi.installExtension(browser.id))) setNext(browser);
                      setBusy(null);
                    }}
                  >
                    {s.setUp}
                  </Button>
                </Row>
              ))}
            </div>
          </>
        )}
      </Modal>
    </>
  );
}

function Updates() {
  const { run } = useNetShield();
  const { t } = useI18n();
  const s = t.settings;
  const [result, setResult] = useState<UpdateCheckResult | null>(null);
  const [busy, setBusy] = useState(false);
  const act = async (action: () => Promise<unknown>) => {
    setBusy(true);
    await run(action);
    setBusy(false);
  };

  let hint = s.updateHint;
  if (result?.update_available) hint = s.available(result.latest_version ?? "");
  else if (result) hint = result.source_configured ? s.upToDate : s.noSource;

  return (
    <Row title={s.version(process.env.NEXT_PUBLIC_APP_VERSION!)} hint={hint}>
      {result?.update_available ? (
        <Button variant="filled" loading={busy} onClick={() => act(desktopApi.installAppUpdate)}>
          {s.installUpdate}
        </Button>
      ) : (
        <Button loading={busy} onClick={() => act(async () => setResult(await desktopApi.checkAppUpdate()))}>
          {s.check}
        </Button>
      )}
    </Row>
  );
}

function Advanced() {
  const { config, saveSettings, run } = useNetShield();
  const { t } = useI18n();
  const s = t.settings;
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
    <div className={ui.divided}>
      <Toggle
        name="browser_only_inspection"
        title={s.browserOnly}
        hint={s.browserOnlyHint}
        disabled={!settings.https_inspection_enabled}
      />
      <Toggle name="manage_system_proxy" title={s.autoProxy} hint={s.autoProxyHint} />
      <Row title={s.interval}>
        <Select
          w={200}
          value={String(settings.list_update_interval_hours)}
          allowDeselect={false}
          aria-label={s.interval}
          data={[6, 12, 24, 48].map((n) => ({ value: String(n), label: s.hours(n) }))}
          onChange={(v) => v && saveSettings({ list_update_interval_hours: Number(v) })}
        />
      </Row>
      <form
        className={classes.field}
        onSubmit={(e) => {
          e.preventDefault();
          if (!badPort) void saveSettings({ proxy_port: port }, s.saved);
        }}
      >
        <NumberInput
          label={s.port}
          description={s.portHint}
          value={port}
          onChange={setPort}
          allowDecimal={false}
          allowNegative={false}
          hideControls
          error={badPort && s.portError}
        />
        <Button type="submit" disabled={badPort || port === settings.proxy_port}>
          {s.save}
        </Button>
      </form>
      <form
        className={classes.field}
        onSubmit={(e) => {
          e.preventDefault();
          void saveSettings({ proxy_override: override }, s.saved);
        }}
      >
        <TextInput
          label={s.direct}
          description={s.directHint}
          placeholder="intranet.example.com;*.example.lan"
          value={override}
          onChange={(e) => setOverride(e.currentTarget.value)}
        />
        <Button type="submit" disabled={override === settings.proxy_override}>
          {s.save}
        </Button>
      </form>
      {updater && (
        <form
          className={classes.field}
          onSubmit={(e) => {
            e.preventDefault();
            void run(async () => setUpdater(await desktopApi.setUpdaterConfig(updater)), s.saved);
          }}
        >
          <div className={classes.pair}>
            <Select
              label={s.source}
              value={updater.source_kind}
              allowDeselect={false}
              data={[
                { value: "github_release", label: s.internet },
                { value: "local_dir", label: s.folder },
              ]}
              onChange={(v) => v && setUpdater({ ...updater, source_kind: v as UpdaterConfig["source_kind"] })}
            />
            <TextInput
              label={local ? s.folderPath : t.rules.address}
              value={local ? updater.local_dir : updater.remote_url}
              onChange={(e) => setUpdater({ ...updater, [local ? "local_dir" : "remote_url"]: e.currentTarget.value })}
            />
          </div>
          <Button type="submit">{s.save}</Button>
        </form>
      )}
    </div>
  );
}

export function SettingsView() {
  const { t } = useI18n();
  const s = t.settings;

  return (
    <>
      <PageHead title={t.nav.settings}>{s.intro}</PageHead>
      <div className={ui.columns}>
        <div>
          <General />
          <Section title={s.help}>
            <Trouble />
            <Repair />
          </Section>
        </div>
        <div>
          <Section title={s.protection}>
            <Certificate />
            <Toggle name="https_inspection_enabled" title={s.https} hint={s.httpsHint} />
            <Toggle name="cosmetic_filtering_enabled" title={s.cosmetic} hint={s.cosmeticHint} />
          </Section>
          <Section title={s.app}>
            <Extension />
            <Updates />
          </Section>
        </div>
      </div>
      <Card className={classes.advanced}>
        <More title={s.advanced} hint={s.advancedHint}>
          <Advanced />
        </More>
      </Card>
    </>
  );
}

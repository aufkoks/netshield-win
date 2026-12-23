"use client";

import Link from "next/link";
import { useEffect, useMemo, useState } from "react";
import { Button, Menu, Text, Title, VisuallyHidden } from "@mantine/core";
import {
  IconBrandChrome,
  IconCertificate,
  IconChevronDown,
  IconPlayerPause,
  IconPlayerPlay,
  IconPower,
} from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { num, programName, time } from "@/components/format";
import { NetCanvas } from "@/components/NetCanvas";
import { HISTORY_MINUTES, useNetShield } from "@/components/NetShieldProvider";
import { Empty, Row, Rows, Section } from "@/components/ui";
import classes from "./OverviewView.module.css";

function Hero() {
  const { status, run } = useNetShield();
  const [busy, setBusy] = useState(false);
  const { mode, proxy_stats: stats } = status;

  const act = async (action: () => Promise<unknown>) => {
    setBusy(true);
    await run(action);
    setBusy(false);
  };

  const text = {
    running: {
      title: "Dein PC ist geschützt",
      body: stats.blocked_requests
        ? `${num(stats.blocked_requests)} von ${num(stats.total_requests)} Anfragen sind seit dem Start im Netz hängen geblieben.`
        : "Sobald Werbung oder Tracker geladen werden sollen, bleiben sie hier im Netz hängen.",
    },
    paused: {
      title: "Kurze Pause",
      body: `Bis ${mode.state === "paused" ? time(mode.until) : ""} Uhr kommt alles durch. Danach schaltet sich der Schutz von selbst wieder ein.`,
    },
    stopped: {
      title: "Der Schutz ist aus",
      body: "Werbung und Tracker kommen ungehindert durch. Deine Internetverbindung funktioniert ganz normal.",
    },
  }[mode.state];

  return (
    <section className={classes.hero} data-state={mode.state} aria-label="Schutzstatus">
      <div className={classes.net}>
        <NetCanvas mode={mode.state} />
      </div>
      <div className={classes.heroText}>
        <Title order={1} className={classes.heroTitle}>
          {text.title}
        </Title>
        <Text className={classes.heroBody}>{text.body}</Text>
        <div className={classes.actions}>
          {mode.state === "running" && (
            <>
              <Menu position="bottom-start" radius="md" width={210}>
                <Menu.Target>
                  <Button
                    size="md"
                    loading={busy}
                    leftSection={<IconPlayerPause size={18} />}
                    rightSection={<IconChevronDown size={16} />}
                  >
                    Pausieren
                  </Button>
                </Menu.Target>
                <Menu.Dropdown>
                  {[
                    [5, "5 Minuten"],
                    [30, "30 Minuten"],
                    [120, "2 Stunden"],
                  ].map(([minutes, label]) => (
                    <Menu.Item
                      key={label}
                      onClick={() => act(() => desktopApi.pauseProtection(Number(minutes) * 60))}
                    >
                      {label}
                    </Menu.Item>
                  ))}
                </Menu.Dropdown>
              </Menu>
              <Button
                size="md"
                variant="default"
                disabled={busy}
                leftSection={<IconPower size={18} />}
                onClick={() => act(desktopApi.stopProtection)}
              >
                Ausschalten
              </Button>
            </>
          )}
          {mode.state === "paused" && (
            <Button
              size="md"
              loading={busy}
              leftSection={<IconPlayerPlay size={18} />}
              onClick={() => act(desktopApi.resumeProtection)}
            >
              Jetzt fortsetzen
            </Button>
          )}
          {mode.state === "stopped" && (
            <Button
              size="md"
              loading={busy}
              leftSection={<IconPower size={18} />}
              onClick={() => act(desktopApi.startProtection)}
            >
              Schutz einschalten
            </Button>
          )}
        </div>
      </div>
    </section>
  );
}

function Setup() {
  const { status, chrome, run } = useNetShield();
  const [busy, setBusy] = useState<string | null>(null);
  const needsCert = !status.ca_status.installed_in_store;
  if (!needsCert && chrome.registered) return null;

  const act = async (id: string, action: () => Promise<unknown>, done: string) => {
    setBusy(id);
    await run(action, done);
    setBusy(null);
  };

  return (
    <Section title="Einrichtung abschließen">
      <Rows>
        {needsCert && (
          <Row
            icon={<IconCertificate size={24} color="var(--ns-warn-text)" aria-hidden />}
            title="Sicherheitszertifikat installieren"
            hint="Ohne das Zertifikat bleibt Werbung auf den meisten Webseiten sichtbar. Windows fragt einmal nach deiner Erlaubnis."
          >
            <Button
              loading={busy === "ca"}
              onClick={() => act("ca", desktopApi.installCa, "Zertifikat installiert")}
            >
              Installieren
            </Button>
          </Row>
        )}
        {!chrome.registered && (
          <Row
            icon={<IconBrandChrome size={24} color="var(--mantine-color-dimmed)" aria-hidden />}
            title="Browser-Erweiterung hinzufügen"
            hint="Optional. Damit steuerst du den Schutz pro Webseite direkt im Browser."
          >
            <Button component={Link} href="/einstellungen/#browser" variant="default">
              Anleitung öffnen
            </Button>
          </Row>
        )}
      </Rows>
    </Section>
  );
}

function History() {
  const { history } = useNetShield();
  const [now, setNow] = useState(() => Math.floor(Date.now() / 60_000));
  const [hover, setHover] = useState<number | null>(null);
  useEffect(() => {
    const id = setInterval(() => setNow(Math.floor(Date.now() / 60_000)), 5000);
    return () => clearInterval(id);
  }, []);

  const byMinute = new Map(history.map((m) => [m.at, m]));
  const newest = Math.max(now, history.at(-1)?.at ?? 0);
  const minutes = Array.from({ length: HISTORY_MINUTES }, (_, i) => {
    const at = newest - HISTORY_MINUTES + 1 + i;
    return byMinute.get(at) ?? { at, caught: 0, passed: 0 };
  });
  const max = Math.max(4, ...minutes.map((m) => m.caught + m.passed));
  const clock = (at: number) => time(new Date(at * 60_000).toISOString());
  const shown = hover === null ? null : minutes[hover];

  return (
    <Section title="Letzte 30 Minuten">
      <div className={classes.chart}>
        <div className={classes.legend}>
          <span>
            <i style={{ background: "var(--ns-caught)" }} /> Abgefangen
          </span>
          <span>
            <i style={{ background: "var(--ns-passed)" }} /> Durchgelassen
          </span>
          <span className={classes.readout} aria-live="off">
            {shown
              ? `${clock(shown.at)} Uhr: ${num(shown.caught)} abgefangen, ${num(shown.passed)} durchgelassen`
              : `Spitze: ${num(max)} pro Minute`}
          </span>
        </div>
        <div className={classes.bars} aria-hidden onMouseLeave={() => setHover(null)}>
          {minutes.map((m, i) => (
            <div key={m.at} className={classes.slot} data-active={hover === i || undefined} onMouseEnter={() => setHover(i)}>
              {m.passed > 0 && (
                <div className={classes.passed} style={{ height: `${(m.passed / max) * 100}%` }} />
              )}
              {m.caught > 0 && (
                <div className={classes.caught} style={{ height: `${(m.caught / max) * 100}%` }} />
              )}
            </div>
          ))}
        </div>
        <div className={classes.axis} aria-hidden>
          <span>{clock(minutes[0].at)}</span>
          <span>{clock(minutes[HISTORY_MINUTES / 2].at)}</span>
          <span>jetzt</span>
        </div>
        <VisuallyHidden>
          <table>
            <caption>Anfragen pro Minute</caption>
            <thead>
              <tr>
                <th>Uhrzeit</th>
                <th>Abgefangen</th>
                <th>Durchgelassen</th>
              </tr>
            </thead>
            <tbody>
              {minutes.map((m) => (
                <tr key={m.at}>
                  <td>{clock(m.at)}</td>
                  <td>{m.caught}</td>
                  <td>{m.passed}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </VisuallyHidden>
      </div>
    </Section>
  );
}

function Ranking({
  title,
  items,
  empty,
  link,
}: {
  title: string;
  items: [string, number][];
  empty: string;
  link: (name: string) => string;
}) {
  const top = items[0]?.[1] ?? 1;
  return (
    <Section title={title}>
      <div className={classes.ranking}>
        {items.length === 0 && <Empty title="Noch nichts zu sehen">{empty}</Empty>}
        {items.map(([name, count]) => (
          <Link key={name} href={link(name)} className={classes.rank}>
            <span className={classes.rankName}>{name}</span>
            <span className="num">{num(count)}</span>
            <span className={classes.rankBar} style={{ transform: `scaleX(${count / top})` }} />
          </Link>
        ))}
      </div>
    </Section>
  );
}

export function OverviewView() {
  const { events, programNames } = useNetShield();
  const [hosts, programs] = useMemo(() => {
    const caught = events.filter((e) => e.disposition === "blocked");
    const count = (key: (e: (typeof caught)[number]) => string) => {
      const totals = new Map<string, number>();
      caught.forEach((e) => totals.set(key(e), (totals.get(key(e)) ?? 0) + 1));
      return [...totals].sort((a, b) => b[1] - a[1]).slice(0, 5);
    };
    return [count((e) => e.host), count((e) => programName(e.process, programNames))];
  }, [events, programNames]);
  const search = (name: string) => `/aktivitaet/?q=${encodeURIComponent(name)}`;

  return (
    <>
      <Hero />
      <Setup />
      <History />
      <div className={classes.two}>
        <Ranking
          title="Am häufigsten abgefangen"
          items={hosts}
          empty="Öffne eine Webseite, dann erscheinen hier die Adressen, die nicht durchkamen."
          link={search}
        />
        <Ranking
          title="Diese Programme wollten Werbung laden"
          items={programs}
          empty="Hier steht, welche Programme Werbung oder Tracker laden wollten."
          link={search}
        />
      </div>
    </>
  );
}

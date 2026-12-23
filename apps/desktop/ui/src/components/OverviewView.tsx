"use client";

import { useEffect, useState } from "react";
import { Button, Menu, Switch, Title, VisuallyHidden } from "@mantine/core";
import { IconBan, IconCertificate, IconPlayerPause, IconPlayerPlay, IconPower } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { HISTORY_MINUTES, useNetShield } from "@/components/NetShieldProvider";
import { Card } from "@/components/ui";
import { useI18n } from "@/i18n";
import classes from "./OverviewView.module.css";

function Protection() {
  const { status, run } = useNetShield();
  const { t, time, percent } = useI18n();
  const [busy, setBusy] = useState(false);
  const { mode, proxy_stats: stats } = status;
  const share = stats.total_requests ? stats.blocked_requests / stats.total_requests : 0;

  const act = async (action: () => Promise<unknown>) => {
    setBusy(true);
    await run(action);
    setBusy(false);
  };

  const [title, hint] = {
    running: [t.home.on, t.home.onHint],
    paused: [t.home.paused, mode.state === "paused" ? t.home.pausedHint(time(mode.until)) : ""],
    stopped: [t.home.off, t.home.offHint],
  }[mode.state];

  return (
    <Card className={classes.protection}>
      <div className={classes.split}>
        <Title order={1}>{title}</Title>
        <Switch
          checked={mode.state !== "stopped"}
          disabled={busy}
          aria-label={t.home.protection}
          onChange={(e) => act(e.currentTarget.checked ? desktopApi.startProtection : desktopApi.stopProtection)}
        />
      </div>
      <p className={classes.hint} role="status">
        {hint}
      </p>
      <div className={classes.ring} data-state={mode.state}>
        <svg viewBox="0 0 290 290" aria-hidden>
          <circle cx="145" cy="145" r="132" className={classes.ringTrack} />
          {share > 0 && (
            <circle
              cx="145"
              cy="145"
              r="132"
              pathLength="100"
              strokeDasharray={`${share * 100} 100`}
              className={classes.ringValue}
            />
          )}
        </svg>
        <div>
          <strong className="num">{percent(share)}</strong>
          <span>{t.home.ads}</span>
        </div>
      </div>
      {mode.state === "running" && (
        <Menu width="target">
          <Menu.Target>
            <Button fullWidth size="lg" loading={busy} leftSection={<IconPlayerPause size={20} />}>
              {t.home.pause}
            </Button>
          </Menu.Target>
          <Menu.Dropdown>
            {(
              [
                [5, t.home.minutes5],
                [30, t.home.minutes30],
                [120, t.home.hours2],
              ] as const
            ).map(([minutes, label]) => (
              <Menu.Item key={minutes} onClick={() => act(() => desktopApi.pauseProtection(minutes * 60))}>
                {label}
              </Menu.Item>
            ))}
          </Menu.Dropdown>
        </Menu>
      )}
      {mode.state === "paused" && (
        <Button
          fullWidth
          size="lg"
          variant="filled"
          loading={busy}
          leftSection={<IconPlayerPlay size={20} />}
          onClick={() => act(desktopApi.resumeProtection)}
        >
          {t.home.resume}
        </Button>
      )}
      {mode.state === "stopped" && (
        <Button
          fullWidth
          size="lg"
          variant="filled"
          loading={busy}
          leftSection={<IconPower size={20} />}
          onClick={() => act(desktopApi.startProtection)}
        >
          {t.home.turnOn}
        </Button>
      )}
    </Card>
  );
}

function Certificate() {
  const { status, run } = useNetShield();
  const { t } = useI18n();
  const [busy, setBusy] = useState(false);
  if (status.ca_status.installed_in_store) return null;

  return (
    <Card className={classes.setup}>
      <IconCertificate size={28} color="var(--ns-warn-text)" aria-hidden />
      <div>
        <Title order={2}>{t.home.certTitle}</Title>
        <p>{t.home.certHint}</p>
      </div>
      <Button
        variant="filled"
        loading={busy}
        onClick={async () => {
          setBusy(true);
          await run(desktopApi.installCa, t.settings.certInstalled);
          setBusy(false);
        }}
      >
        {t.settings.install}
      </Button>
    </Card>
  );
}

/** Blockierte Anfragen nach Firma. Alles ohne bekannte Firma steht unter „Andere“. */
function TopCompanies() {
  const { status, companies } = useNetShield();
  const { t, num } = useI18n();
  const top = [...companies].sort((a, b) => b[1] - a[1]).slice(0, 3);
  const others = status.proxy_stats.blocked_requests - top.reduce((sum, [, count]) => sum + count, 0);
  const rows = others > 0 ? [...top, [t.home.others, others] as const] : top;
  const max = Math.max(...rows.map(([, count]) => count));

  return (
    <Card className={classes.top}>
      <Title order={2}>{t.home.top}</Title>
      {rows.length ? (
        <ul>
          {rows.map(([name, count]) => (
            <li key={name}>
              <span>{name}</span>
              <span className="num">{num(count)}</span>
              <span className={classes.meter} aria-hidden>
                <i style={{ transform: `scaleX(${count / max})` }} />
              </span>
            </li>
          ))}
        </ul>
      ) : (
        <p className={classes.hint}>{t.home.topEmpty}</p>
      )}
    </Card>
  );
}

function History() {
  const { history } = useNetShield();
  const { t, num, time } = useI18n();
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
    <Card className={classes.history}>
      <div className={classes.split}>
        <Title order={2}>{t.home.last30}</Title>
        <span className={classes.legend}>
          {shown ? (
            t.home.minute(clock(shown.at), num(shown.caught), num(shown.passed))
          ) : (
            <>
              <i data-kind="blocked" /> {t.home.blocked}
              <i data-kind="passed" /> {t.home.passed}
            </>
          )}
        </span>
      </div>
      <div className={classes.bars} aria-hidden onMouseLeave={() => setHover(null)}>
        {minutes.map((m, i) => (
          <div key={m.at} data-active={hover === i || undefined} onMouseEnter={() => setHover(i)}>
            {m.passed > 0 && <i data-kind="passed" style={{ height: `${(m.passed / max) * 100}%` }} />}
            {m.caught > 0 && <i data-kind="blocked" style={{ height: `${(m.caught / max) * 100}%` }} />}
          </div>
        ))}
      </div>
      <div className={classes.axis} aria-hidden>
        <span>{clock(minutes[0].at)}</span>
        <span>{clock(minutes[HISTORY_MINUTES / 2].at)}</span>
        <span>{t.home.now}</span>
      </div>
      <VisuallyHidden>
        <table>
          <caption>{t.home.last30}</caption>
          <thead>
            <tr>
              <th>{t.home.time}</th>
              <th>{t.home.blocked}</th>
              <th>{t.home.passed}</th>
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
    </Card>
  );
}

export function OverviewView() {
  const { status } = useNetShield();
  const { t, num } = useI18n();

  return (
    <div className={classes.page}>
      <Certificate />
      <div className={classes.grid}>
        <Protection />
        <Card className={classes.count}>
          <IconBan size={30} stroke={1.8} aria-hidden />
          <p>
            <strong className="num">{num(status.proxy_stats.blocked_requests)}</strong>
            {t.home.count}
          </p>
        </Card>
        <TopCompanies />
        <History />
      </div>
    </div>
  );
}

"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, type PropsWithChildren } from "react";
import { Button, Loader, Text, Title, Tooltip, UnstyledButton } from "@mantine/core";
import { useLocalStorage } from "@mantine/hooks";
import { Spotlight, spotlight } from "@mantine/spotlight";
import {
  IconActivity,
  IconAdjustments,
  IconFilter,
  IconHome,
  IconSearch,
  IconSettings,
} from "@tabler/icons-react";
import { Glass } from "@/components/Glass";
import { NetShieldLogo } from "@/components/NetShieldLogo";
import { NetShieldProvider, useNetShield } from "@/components/NetShieldProvider";
import { useI18n } from "@/i18n";
import classes from "./AppShell.module.css";

const NAV = [
  { href: "/", id: "home", icon: IconHome },
  { href: "/aktivitaet/", id: "activity", icon: IconActivity },
  { href: "/filterlisten/", id: "lists", icon: IconFilter },
  { href: "/regeln/", id: "rules", icon: IconAdjustments },
  { href: "/einstellungen/", id: "settings", icon: IconSettings },
] as const;

/** Schalter „Weniger Effekte“; die Regeln dazu stehen in `globals.css`. */
export const useCalm = () => useLocalStorage({ key: "netshield-calm", defaultValue: false });

function Frame({ children }: PropsWithChildren) {
  const { config, isPreview } = useNetShield();
  const { t } = useI18n();
  const path = usePathname();
  const router = useRouter();
  const s = t.settings;

  return (
    <div className={classes.shell}>
      <a href="#inhalt" className={classes.skip}>
        {t.skip}
      </a>
      <header className={classes.top}>
        <div className={classes.brand}>
          <NetShieldLogo size={34} />
          NetShieldWin
        </div>
        {isPreview && <span className={classes.preview}>{t.preview}</span>}
        <Glass className={classes.search} rim={16} strength={70}>
          <UnstyledButton className={classes.searchButton} onClick={spotlight.open}>
            <IconSearch size={18} aria-hidden />
            {t.search}
          </UnstyledButton>
        </Glass>
      </header>
      <main id="inhalt" className={classes.main} tabIndex={-1}>
        {children}
      </main>
      <div className={classes.dockWrap}>
        <Glass className={classes.dock}>
          <nav aria-label={t.mainNav} className={classes.nav}>
            {NAV.map(({ href, id, icon: Icon }) => {
              const current = href === "/" ? path === "/" : path.startsWith(href.slice(0, -1));
              return (
                <Tooltip key={id} label={t.nav[id]} disabled={current}>
                  <Link
                    href={href}
                    className={classes.link}
                    aria-label={t.nav[id]}
                    aria-current={current ? "page" : undefined}
                  >
                    <Icon size={22} stroke={1.8} aria-hidden />
                    {current && t.nav[id]}
                  </Link>
                </Tooltip>
              );
            })}
          </nav>
        </Glass>
      </div>
      <Spotlight
        limit={8}
        scrollable
        shortcut={["mod + K"]}
        nothingFound={t.nothingFound}
        searchProps={{
          placeholder: t.searchHint,
          leftSection: <IconSearch size={18} />,
          "aria-label": t.search,
        }}
        actions={[
          ...NAV.map(({ href, id, icon: Icon }) => ({
            id,
            label: t.nav[id],
            description: t.navHint[id],
            leftSection: <Icon size={20} />,
            onClick: () => router.push(href),
          })),
          ...(
            [
              [s.language, ""],
              [s.look, ""],
              [s.calm, s.calmHint],
              [s.autostart, s.autostartHint],
              [s.cert, s.certAskHint],
              [s.trouble, s.troubleHint],
              [s.noNet, s.noNetHint],
              [s.extension, s.extensionHint],
              [s.advanced, s.advancedHint],
            ] as const
          ).map(([label, description]) => ({
            id: `setting-${label}`,
            label,
            description,
            leftSection: <IconSettings size={20} />,
            onClick: () => router.push("/einstellungen/"),
          })),
          ...config.filter_lists.map((list) => ({
            id: list.id,
            label: list.name,
            description: t.lists.about[list.id] ?? list.url,
            leftSection: <IconFilter size={20} />,
            onClick: () => router.push("/filterlisten/"),
          })),
        ]}
      />
    </div>
  );
}

function Start({ error, retry }: { error: string | null; retry: () => void }) {
  const { t } = useI18n();
  return (
    <div className={classes.start}>
      <NetShieldLogo size={64} />
      {error ? (
        <>
          <Title order={1}>{t.noAnswer}</Title>
          <Text c="dimmed" maw={460}>
            {t.noAnswerHint} ({error})
          </Text>
          <Button variant="filled" onClick={retry}>
            {t.retry}
          </Button>
        </>
      ) : (
        <Loader size="sm" aria-label={t.loading} />
      )}
    </div>
  );
}

export function AppShell({ children }: PropsWithChildren) {
  const [calm] = useCalm();
  useEffect(() => {
    document.documentElement.toggleAttribute("data-calm", calm);
  }, [calm]);

  return (
    <NetShieldProvider fallback={(error, retry) => <Start error={error} retry={retry} />}>
      <Frame>{children}</Frame>
    </NetShieldProvider>
  );
}

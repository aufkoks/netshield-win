"use client";

import { useState } from "react";
import { ActionIcon, Button, SegmentedControl, Switch, TextInput, Title } from "@mantine/core";
import { IconArrowRight, IconBan, IconCheck, IconCode, IconPlus, IconTrash, type Icon } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { cleanDomain, isDomain } from "@/components/format";
import { useNetShield } from "@/components/NetShieldProvider";
import { Card, Empty, More, PageHead, Row, Section } from "@/components/ui";
import { useI18n } from "@/i18n";
import type { UserRule, UserRuleKind } from "@/types/contracts";
import classes from "./RulesView.module.css";

const KIND_ICONS: Record<UserRuleKind, Icon> = {
  allow_domain: IconCheck,
  block_domain: IconBan,
  custom_adblock: IconCode,
  disable_cosmetic_domain: IconCheck,
};

function AddRule() {
  const { run } = useNetShield();
  const { t } = useI18n();
  const [value, setValue] = useState("");
  const [choice, setChoice] = useState<"allow" | "block" | "leave">("allow");
  const [error, setError] = useState<string | null>(null);
  const { hint, action, done } = {
    allow: { hint: t.rules.allowHint, action: desktopApi.allowDomain, done: t.rules.allowed },
    block: { hint: t.rules.blockHint, action: desktopApi.blockDomain, done: t.rules.blocked },
    leave: { hint: t.rules.leaveHint, action: desktopApi.addBypassDomain, done: t.rules.left },
  }[choice];

  return (
    <Card className={classes.add}>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          const domain = cleanDomain(value);
          if (!isDomain(domain)) setError(t.rules.invalid);
          else if (await run(() => action(domain), done(domain))) setValue("");
        }}
      >
        <div className={classes.top}>
          <Title order={2}>{t.rules.new}</Title>
          <SegmentedControl
            value={choice}
            onChange={(v) => setChoice(v as typeof choice)}
            aria-label={t.rules.what}
            data={[
              { value: "allow", label: t.rules.allow },
              { value: "block", label: t.rules.block },
              { value: "leave", label: t.rules.leave },
            ]}
          />
        </div>
        <div className={classes.line}>
          <TextInput
            aria-label={t.rules.address}
            placeholder={t.rules.example}
            value={value}
            error={error}
            onChange={(e) => {
              setValue(e.currentTarget.value);
              setError(null);
            }}
          />
          <Button type="submit" size="lg" leftSection={<IconPlus size={19} />}>
            {t.rules.add}
          </Button>
        </div>
        <p>{hint}</p>
      </form>
    </Card>
  );
}

function ExpertRule({ save }: { save: (rule: string) => Promise<boolean> }) {
  const { t } = useI18n();
  const [value, setValue] = useState("");
  return (
    <form
      className={classes.expert}
      onSubmit={async (e) => {
        e.preventDefault();
        if (value.trim() && (await save(value.trim()))) setValue("");
      }}
    >
      <TextInput
        label={t.rules.expertLabel}
        description={t.rules.expertExample}
        value={value}
        onChange={(e) => setValue(e.currentTarget.value)}
      />
      <Button type="submit" disabled={!value.trim()}>
        {t.rules.add}
      </Button>
    </form>
  );
}

export function RulesView() {
  const { config, bypass, run } = useNetShield();
  const { t } = useI18n();
  const rules = config.user_rules;
  const own = bypass.filter((b) => !b.builtin && b.category !== "auto_pinning_fallback");
  const learned = bypass.filter((b) => b.category === "auto_pinning_fallback");
  const switchedOff = bypass.filter((b) => b.builtin && !b.enabled);
  const save = (next: UserRule[], done?: string) => run(() => desktopApi.setUserRules(next), done);

  const remove = (value: string, action: () => void) => (
    <ActionIcon variant="subtle" color="gray" size={44} aria-label={t.rules.remove(value)} onClick={action}>
      <IconTrash size={21} />
    </ActionIcon>
  );

  return (
    <div className={classes.page}>
      <PageHead title={t.nav.rules}>{t.rules.intro}</PageHead>
      <AddRule />

      <Section title={t.rules.yours}>
        {rules.map((rule) => {
          const KindIcon = KIND_ICONS[rule.kind];
          return (
            <Row
              key={rule.id}
              title={rule.value}
              hint={t.rules.kind[rule.kind]}
              icon={<KindIcon size={24} stroke={1.8} aria-hidden />}
            >
              <Switch
                checked={rule.enabled}
                aria-label={t.rules.use(rule.value)}
                onChange={(e) => {
                  const enabled = e.currentTarget.checked;
                  void save(rules.map((r) => (r.id === rule.id ? { ...r, enabled } : r)));
                }}
              />
              {remove(rule.value, () => save(rules.filter((r) => r.id !== rule.id), t.rules.removed))}
            </Row>
          );
        })}
        {own.map((entry) => (
          <Row
            key={entry.pattern}
            title={entry.pattern}
            hint={t.rules.leftKind}
            icon={<IconArrowRight size={24} stroke={1.8} aria-hidden />}
          >
            {remove(entry.pattern, () => run(() => desktopApi.removeBypassDomain(entry.pattern), t.rules.removed))}
          </Row>
        ))}
        {!rules.length && !own.length && <Empty title={t.rules.empty}>{t.rules.emptyHint}</Empty>}
      </Section>

      {learned.length > 0 && (
        <Section title={t.rules.learned} hint={t.rules.learnedHint}>
          {learned.map((entry) => (
            <Row key={entry.pattern} title={entry.pattern}>
              <Button onClick={() => run(() => desktopApi.removeBypassDomain(entry.pattern), t.rules.done)}>
                {t.rules.recheck}
              </Button>
            </Row>
          ))}
        </Section>
      )}

      {switchedOff.length > 0 && (
        <Section title={t.rules.off} hint={t.rules.offHint}>
          {switchedOff.map((entry) => (
            <Row key={entry.pattern} title={entry.pattern}>
              <Button onClick={() => run(() => desktopApi.addBypassDomain(entry.pattern), t.rules.done)}>
                {t.rules.restore}
              </Button>
            </Row>
          ))}
        </Section>
      )}

      <Card>
        <More title={t.rules.expert} hint={t.rules.expertHint}>
          <ExpertRule
            save={(value) =>
              save(
                [...rules, { id: crypto.randomUUID(), kind: "custom_adblock", value, enabled: true, note: null }],
                t.settings.saved
              )
            }
          />
        </More>
      </Card>
    </div>
  );
}

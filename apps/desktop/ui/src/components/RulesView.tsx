"use client";

import { useState } from "react";
import { ActionIcon, Badge, Button, Code, Radio, Switch, TextInput } from "@mantine/core";
import { IconTrash } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { cleanDomain, isDomain } from "@/components/format";
import { useNetShield } from "@/components/NetShieldProvider";
import { Empty, PageHead, Row, Rows, Section } from "@/components/ui";
import type { UserRule, UserRuleKind } from "@/types/contracts";
import classes from "./RulesView.module.css";

const CHOICES = {
  allow: {
    label: "Erlauben",
    hint: "Werbung auf dieser Seite zulassen",
    action: desktopApi.allowDomain,
    done: "ist jetzt erlaubt",
  },
  block: {
    label: "Sperren",
    hint: "Nichts von dieser Adresse laden",
    action: desktopApi.blockDomain,
    done: "ist jetzt gesperrt",
  },
  bypass: {
    label: "Nicht antasten",
    hint: "Wenn eine Seite oder ein Programm nicht lädt",
    action: desktopApi.addBypassDomain,
    done: "wird nicht mehr angetastet",
  },
};
type Choice = keyof typeof CHOICES;

const KIND: Record<UserRuleKind, { label: string; color: string }> = {
  allow_domain: { label: "Erlaubt", color: "mint" },
  block_domain: { label: "Gesperrt", color: "coral" },
  custom_adblock: { label: "Filterregel", color: "iris" },
  disable_cosmetic_domain: { label: "Leere Werbeflächen bleiben", color: "gray" },
};

function AddRule() {
  const { run } = useNetShield();
  const [value, setValue] = useState("");
  const [choice, setChoice] = useState<Choice>("allow");
  const [error, setError] = useState<string | null>(null);

  return (
    <form
      className={classes.add}
      onSubmit={async (e) => {
        e.preventDefault();
        const domain = cleanDomain(value);
        if (!isDomain(domain)) {
          setError("Gib eine Adresse wie beispiel.de ein.");
          return;
        }
        const { action, done } = CHOICES[choice];
        if (await run(() => action(domain), `${domain} ${done}`)) setValue("");
      }}
    >
      <Radio.Group value={choice} onChange={(v) => setChoice(v as Choice)} label="Was soll passieren?">
        <div className={classes.choices}>
          {Object.entries(CHOICES).map(([id, { label, hint }]) => (
            <Radio.Card key={id} value={id} className={classes.choice}>
              <Radio.Indicator />
              <span>
                <strong>{label}</strong>
                <small>{hint}</small>
              </span>
            </Radio.Card>
          ))}
        </div>
      </Radio.Group>
      <div className={classes.line}>
        <TextInput
          label="Adresse"
          description="Gilt auch für alle Unteradressen."
          placeholder="beispiel.de"
          value={value}
          error={error}
          onChange={(e) => {
            setValue(e.currentTarget.value);
            setError(null);
          }}
        />
        <Button type="submit">Regel anlegen</Button>
      </div>
    </form>
  );
}

function ExpertRule({ save }: { save: (rule: string) => Promise<boolean> }) {
  const [value, setValue] = useState("");
  return (
    <form
      className={classes.add}
      onSubmit={async (e) => {
        e.preventDefault();
        if (value.trim() && (await save(value.trim()))) setValue("");
      }}
    >
      <div className={classes.line}>
        <TextInput
          label="Filterregel im Adblock-Format"
          description={
            <>
              Zum Beispiel <Code>||werbung.de^</Code> oder <Code>seite.de##.werbebanner</Code>
            </>
          }
          value={value}
          onChange={(e) => setValue(e.currentTarget.value)}
        />
        <Button type="submit" variant="default" disabled={!value.trim()}>
          Filterregel anlegen
        </Button>
      </div>
    </form>
  );
}

export function RulesView() {
  const { config, bypass, run } = useNetShield();
  const rules = config.user_rules;
  const own = bypass.filter((b) => !b.builtin && b.category !== "auto_pinning_fallback");
  const learned = bypass.filter((b) => b.category === "auto_pinning_fallback");
  const switchedOff = bypass.filter((b) => b.builtin && !b.enabled);

  const save = (next: UserRule[], done?: string) => run(() => desktopApi.setUserRules(next), done);

  return (
    <>
      <PageHead title="Eigene Regeln">
        Bestimme selbst, was mit einer Adresse passiert. Deine Regeln haben Vorrang vor allen Filterlisten.
      </PageHead>
      <Section title="Neue Regel">
        <AddRule />
      </Section>

      <Section title="Deine Regeln">
        <Rows>
          {rules.map((rule) => (
            <Row key={rule.id} title={rule.value} hint={rule.note}>
              <Badge variant="light" color={KIND[rule.kind].color} tt="none" size="lg">
                {KIND[rule.kind].label}
              </Badge>
              <Switch
                checked={rule.enabled}
                aria-label={`Regel für ${rule.value} verwenden`}
                onChange={(e) => {
                  const enabled = e.currentTarget.checked;
                  void save(rules.map((r) => (r.id === rule.id ? { ...r, enabled } : r)));
                }}
              />
              <ActionIcon
                variant="subtle"
                color="gray"
                size={44}
                aria-label={`Regel für ${rule.value} löschen`}
                onClick={() => save(rules.filter((r) => r.id !== rule.id), "Regel gelöscht")}
              >
                <IconTrash size={18} />
              </ActionIcon>
            </Row>
          ))}
          {own.map((entry) => (
            <Row key={entry.pattern} title={entry.pattern}>
              <Badge variant="light" color="gray" tt="none" size="lg">
                Nicht angetastet
              </Badge>
              <ActionIcon
                variant="subtle"
                color="gray"
                size={44}
                aria-label={`Ausnahme für ${entry.pattern} löschen`}
                onClick={() => run(() => desktopApi.removeBypassDomain(entry.pattern), "Ausnahme gelöscht")}
              >
                <IconTrash size={18} />
              </ActionIcon>
            </Row>
          ))}
          {!rules.length && !own.length && (
            <Empty title="Noch keine Regeln">
              Lege oben eine an oder tippe unter „Aktivität“ auf eine Anfrage.
            </Empty>
          )}
        </Rows>
      </Section>

      {learned.length > 0 && (
        <Section
          title="Automatisch erkannt"
          hint="Diese Adressen lehnen unser Zertifikat ab. NetShieldWin prüft deshalb nur noch die Adresse, bis zum nächsten Neustart."
        >
          <Rows>
            {learned.map((entry) => (
              <Row key={entry.pattern} title={entry.pattern}>
                <Button
                  variant="default"
                  onClick={() => run(() => desktopApi.removeBypassDomain(entry.pattern), `${entry.pattern} wird wieder geprüft`)}
                >
                  Wieder prüfen
                </Button>
              </Row>
            ))}
          </Rows>
        </Section>
      )}

      {switchedOff.length > 0 && (
        <Section
          title="Abgeschaltete Standard-Ausnahmen"
          hint="NetShieldWin würde diese Adressen normalerweise in Ruhe lassen."
        >
          <Rows>
            {switchedOff.map((entry) => (
              <Row key={entry.pattern} title={entry.pattern}>
                <Button
                  variant="default"
                  onClick={() => run(() => desktopApi.addBypassDomain(entry.pattern), `${entry.pattern} wird wieder in Ruhe gelassen`)}
                >
                  Wiederherstellen
                </Button>
              </Row>
            ))}
          </Rows>
        </Section>
      )}

      <Section title="Für Fortgeschrittene">
        <ExpertRule
          save={(value) =>
            save(
              [...rules, { id: crypto.randomUUID(), kind: "custom_adblock", value, enabled: true, note: null }],
              "Filterregel angelegt"
            )
          }
        />
      </Section>
    </>
  );
}

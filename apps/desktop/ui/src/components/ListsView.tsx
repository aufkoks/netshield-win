"use client";

import { useState } from "react";
import { ActionIcon, Badge, Button, Group, Modal, Stack, Switch, TextInput, Title } from "@mantine/core";
import { IconPlus, IconRefresh, IconTrash } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { ago, num } from "@/components/format";
import { useNetShield } from "@/components/NetShieldProvider";
import { Empty, PageHead, Row, Rows, Section } from "@/components/ui";
import type { FilterListEntry } from "@/types/contracts";

interface ListGroup {
  title: string;
  hint: string;
  lists: Record<string, string>;
}

/** Gruppiert nach dem, was man loswerden will, nicht nach Herausgeber. */
const GROUPS: ListGroup[] = [
  {
    title: "Werbung",
    hint: "EasyList und EasyList Germany reichen für die meisten aus.",
    lists: {
      easylist: "Der Standard gegen Werbung auf internationalen Seiten.",
      "easylist-germany": "Werbung auf deutschsprachigen Seiten.",
      "adguard-base": "Alternative zu EasyList, fängt teils andere Werbung.",
      "adguard-german": "Ergänzung für deutschsprachige Seiten.",
      "ublock-filters": "Schließt Lücken, die Seiten gegen Werbeblocker nutzen.",
      "peter-lowe": "Kleine, sehr verlässliche Liste bekannter Werbeserver.",
    },
  },
  {
    title: "Tracking",
    hint: "Verhindert, dass dein Verhalten über mehrere Seiten hinweg verfolgt wird.",
    lists: {
      easyprivacy: "Der Standard gegen Tracker und Statistikdienste.",
      "adguard-tracking": "Alternative zu EasyPrivacy.",
      "ublock-privacy": "Kleine Ergänzung gegen neue Tracker.",
    },
  },
  {
    title: "Cookie-Hinweise und Einblendungen",
    hint: "Blendet Banner aus. Vereinzelt lässt sich eine Seite dadurch nicht mehr bedienen.",
    lists: {
      "easylist-cookie": "Entfernt Cookie-Hinweise.",
      "ublock-annoyances": "Entfernt Cookie-Hinweise und Aufforderungen.",
      "adguard-annoyances": "Entfernt Cookie-Hinweise, Einblendungen und Chat-Fenster.",
      "fanboy-annoyance": "Sehr umfangreich, entfernt auch Social-Media-Knöpfe.",
    },
  },
  {
    title: "Schadsoftware und Betrug",
    hint: "Sperrt Adressen, über die Viren und gefälschte Seiten verbreitet werden.",
    lists: {
      "ublock-badware": "Bekannte Betrugs- und Schadseiten.",
      "hagezi-tif": "Sehr große Liste aktueller Bedrohungen, braucht mehr Arbeitsspeicher.",
    },
  },
  {
    title: "Gilt für alle Programme",
    hint: "Diese Listen sperren ganze Adressen und wirken deshalb auch außerhalb des Browsers.",
    lists: {
      "hagezi-light": "Vorsichtig zusammengestellt, macht selten Probleme.",
      "hagezi-pro": "Guter Mittelweg zwischen Wirkung und Verträglichkeit.",
      "oisd-big": "Umfangreich, achtet darauf, nichts kaputt zu machen.",
      "stevenblack-hosts": "Klassische Sperrliste gegen Werbung und Schadsoftware.",
      "hagezi-ultimate": "Sehr streng. Einzelne Programme und Seiten funktionieren damit nicht mehr.",
    },
  },
];
const KNOWN = new Set(GROUPS.flatMap((g) => Object.keys(g.lists)));

function ListRow({ list, about }: { list: FilterListEntry; about?: string }) {
  const { run } = useNetShield();
  const [busy, setBusy] = useState(false);
  const facts =
    list.enabled && list.last_updated
      ? `${num(list.rule_count)} Regeln, aktualisiert ${ago(list.last_updated)}.`
      : "";

  return (
    <Row
      title={
        <Group gap={10}>
          {list.name}
          {list.enabled && list.last_error && (
            <Badge color="honey" variant="light" tt="none">
              Letzter Abruf fehlgeschlagen
            </Badge>
          )}
        </Group>
      }
      hint={
        <>
          {about ?? list.url} {facts}
          {list.enabled && list.last_error && ` ${list.last_error}`}
        </>
      }
    >
      {!list.builtin && (
        <ActionIcon
          variant="subtle"
          color="gray"
          size={44}
          aria-label={`${list.name} löschen`}
          onClick={() => run(() => desktopApi.removeCustomList(list.id), `${list.name} gelöscht`)}
        >
          <IconTrash size={18} />
        </ActionIcon>
      )}
      <Switch
        checked={list.enabled}
        disabled={busy}
        aria-label={`${list.name} verwenden`}
        onChange={async (e) => {
          const enabled = e.currentTarget.checked;
          setBusy(true);
          await run(() => desktopApi.toggleFilterList(list.id, enabled));
          setBusy(false);
        }}
      />
    </Row>
  );
}

function AddList({ opened, close }: { opened: boolean; close: () => void }) {
  const { run } = useNetShield();
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  const badUrl = !/^https?:\/\/\S+\.\S+/.test(url.trim());

  return (
    <Modal opened={opened} onClose={close} title={<Title order={2}>Eigene Liste hinzufügen</Title>}>
      <form
        noValidate
        onSubmit={async (e) => {
          e.preventDefault();
          setTried(true);
          if (badUrl || !name.trim()) return;
          setBusy(true);
          const ok = await run(() => desktopApi.addCustomList(name, url), `${name} hinzugefügt`);
          setBusy(false);
          if (ok) {
            setName("");
            setUrl("");
            setTried(false);
            close();
          }
        }}
      >
        <Stack>
          <TextInput
            label="Name"
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
            error={tried && !name.trim() && "Gib der Liste einen Namen."}
            data-autofocus
          />
          <TextInput
            label="Adresse der Liste"
            description="Link zu einer Textdatei im Adblock- oder Hosts-Format."
            placeholder="https://"
            value={url}
            onChange={(e) => setUrl(e.currentTarget.value)}
            error={tried && badUrl && "Die Adresse muss mit https:// oder http:// beginnen."}
          />
          <Button type="submit" loading={busy}>
            Liste hinzufügen
          </Button>
        </Stack>
      </form>
    </Modal>
  );
}

export function ListsView() {
  const { config, status, run } = useNetShield();
  const [adding, setAdding] = useState(false);
  const [updating, setUpdating] = useState(false);
  const byId = new Map(config.filter_lists.map((l) => [l.id, l]));
  const own = config.filter_lists.filter((l) => !KNOWN.has(l.id));

  return (
    <>
      <PageHead
        title="Filterlisten"
        action={
          <Button
            leftSection={<IconRefresh size={18} />}
            loading={updating}
            onClick={async () => {
              setUpdating(true);
              await run(desktopApi.updateFilterLists, "Filterlisten sind aktuell");
              setUpdating(false);
            }}
          >
            Jetzt aktualisieren
          </Button>
        }
      >
        Listen legen fest, was abgefangen wird. Gerade gelten {num(status.filter_stats.active_rules)} Regeln
        aus {num(status.filter_stats.active_lists)} Listen. Neue Regeln kommen automatisch dazu.
      </PageHead>
      {GROUPS.map((group) => (
        <Section key={group.title} title={group.title} hint={group.hint}>
          <Rows>
            {Object.entries(group.lists).map(([id, about]) => {
              const list = byId.get(id);
              return list && <ListRow key={id} list={list} about={about} />;
            })}
          </Rows>
        </Section>
      ))}
      <Section
        title="Eigene Listen"
        action={
          <Button variant="default" leftSection={<IconPlus size={18} />} onClick={() => setAdding(true)}>
            Liste hinzufügen
          </Button>
        }
      >
        <Rows>
          {own.map((list) => (
            <ListRow key={list.id} list={list} />
          ))}
          {!own.length && (
            <Empty title="Keine eigenen Listen">Hier kannst du jede Liste im Adblock- oder Hosts-Format einbinden.</Empty>
          )}
        </Rows>
      </Section>
      <AddList opened={adding} close={() => setAdding(false)} />
    </>
  );
}

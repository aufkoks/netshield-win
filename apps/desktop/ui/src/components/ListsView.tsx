"use client";

import { useState } from "react";
import { ActionIcon, Button, Modal, Stack, Switch, TextInput, Title } from "@mantine/core";
import { IconPlus, IconRefresh, IconTrash } from "@tabler/icons-react";
import { desktopApi } from "@/api/client";
import { useNetShield } from "@/components/NetShieldProvider";
import { More, PageHead, Row, RowButton, Section } from "@/components/ui";
import ui from "@/components/ui.module.css";
import { useI18n, type Texts } from "@/i18n";
import type { FilterListEntry } from "@/types/contracts";

/**
 * Sortiert nach dem, was man loswerden will. Die erste Zahl sagt, wie viele Listen gleich zu sehen
 * sind; der Rest steckt hinter „Weitere Listen“, außer er ist schon eingeschaltet.
 */
const GROUPS: Record<keyof Texts["lists"]["groups"], [number, string[]]> = {
  ads: [3, ["easylist", "easylist-germany", "ublock-filters", "adguard-base", "adguard-german", "peter-lowe"]],
  tracking: [1, ["easyprivacy", "adguard-tracking", "ublock-privacy"]],
  cookies: [1, ["easylist-cookie", "ublock-annoyances", "adguard-annoyances", "fanboy-annoyance"]],
  malware: [1, ["ublock-badware", "hagezi-tif"]],
  all: [1, ["hagezi-light", "hagezi-pro", "oisd-big", "stevenblack-hosts", "hagezi-ultimate"]],
};
const COLUMNS: (keyof typeof GROUPS)[][] = [
  ["ads", "tracking"],
  ["cookies", "malware", "all"],
];
const KNOWN = new Set(Object.values(GROUPS).flatMap(([, ids]) => ids));

function ListRow({ list }: { list: FilterListEntry }) {
  const { run } = useNetShield();
  const { t, num, ago } = useI18n();
  const [busy, setBusy] = useState(false);

  return (
    <Row
      title={list.name}
      hint={
        <>
          {t.lists.about[list.id] ?? list.url}
          {list.enabled && list.last_error ? (
            <span style={{ display: "block", color: "var(--ns-warn-text)" }}>{t.lists.failed}</span>
          ) : (
            list.enabled &&
            list.last_updated && (
              <span style={{ display: "block" }}>{t.lists.facts(num(list.rule_count), ago(list.last_updated))}</span>
            )
          )}
        </>
      }
    >
      {!list.builtin && (
        <ActionIcon
          variant="subtle"
          color="gray"
          size={44}
          aria-label={t.lists.remove(list.name)}
          onClick={() => run(() => desktopApi.removeCustomList(list.id), t.lists.removed(list.name))}
        >
          <IconTrash size={21} />
        </ActionIcon>
      )}
      <Switch
        checked={list.enabled}
        disabled={busy}
        aria-label={t.lists.use(list.name)}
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

function Group({ id }: { id: keyof typeof GROUPS }) {
  const { config } = useNetShield();
  const { t } = useI18n();
  const [count, ids] = GROUPS[id];
  const lists = ids.flatMap((listId) => config.filter_lists.find((l) => l.id === listId) ?? []);
  // Beim Öffnen festgelegt, damit eine Zeile beim Umschalten nicht wegspringt.
  const [front] = useState(() => new Set(lists.filter((l, i) => i < count || l.enabled).map((l) => l.id)));
  const rest = lists.filter((l) => !front.has(l.id));

  return (
    <Section title={t.lists.groups[id]}>
      {lists
        .filter((l) => front.has(l.id))
        .map((list) => (
          <ListRow key={list.id} list={list} />
        ))}
      {rest.length > 0 && (
        <More title={t.lists.more}>
          {rest.map((list) => (
            <ListRow key={list.id} list={list} />
          ))}
        </More>
      )}
    </Section>
  );
}

function AddList({ opened, close }: { opened: boolean; close: () => void }) {
  const { run } = useNetShield();
  const { t } = useI18n();
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  const badUrl = !/^https?:\/\/\S+\.\S+/.test(url.trim());

  return (
    <Modal
      opened={opened}
      onClose={close}
      closeButtonProps={{ "aria-label": t.close }}
      title={<Title order={2}>{t.lists.add}</Title>}
    >
      <form
        noValidate
        onSubmit={async (e) => {
          e.preventDefault();
          setTried(true);
          if (badUrl || !name.trim()) return;
          setBusy(true);
          const ok = await run(() => desktopApi.addCustomList(name, url), t.lists.added(name));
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
            label={t.lists.name}
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
            error={tried && !name.trim() && t.lists.nameError}
            data-autofocus
          />
          <TextInput
            label={t.lists.url}
            description={t.lists.urlHint}
            placeholder="https://"
            value={url}
            onChange={(e) => setUrl(e.currentTarget.value)}
            error={tried && badUrl && t.lists.urlError}
          />
          <Button type="submit" variant="filled" loading={busy}>
            {t.lists.submit}
          </Button>
        </Stack>
      </form>
    </Modal>
  );
}

export function ListsView() {
  const { config, status, run } = useNetShield();
  const { t, num } = useI18n();
  const [adding, setAdding] = useState(false);
  const [updating, setUpdating] = useState(false);
  const own = config.filter_lists.filter((l) => !KNOWN.has(l.id));
  const { active_rules: rules, active_lists: lists } = status.filter_stats;

  return (
    <>
      <PageHead
        title={t.nav.lists}
        action={
          <Button
            leftSection={<IconRefresh size={19} />}
            loading={updating}
            onClick={async () => {
              setUpdating(true);
              await run(desktopApi.updateFilterLists, t.lists.updated);
              setUpdating(false);
            }}
          >
            {t.lists.update}
          </Button>
        }
      >
        {t.lists.intro} {t.lists.active(num(rules), num(lists))}
      </PageHead>
      <div className={ui.columns}>
        {COLUMNS.map((ids, i) => (
          <div key={ids[0]}>
            {ids.map((id) => (
              <Group key={id} id={id} />
            ))}
            {i === 1 && (
              <Section title={t.lists.own}>
                {own.map((list) => (
                  <ListRow key={list.id} list={list} />
                ))}
                <RowButton
                  title={t.lists.add}
                  hint={t.lists.addHint}
                  end={<IconPlus size={22} aria-hidden />}
                  onClick={() => setAdding(true)}
                />
              </Section>
            )}
          </div>
        ))}
      </div>
      <AddList opened={adding} close={() => setAdding(false)} />
    </>
  );
}

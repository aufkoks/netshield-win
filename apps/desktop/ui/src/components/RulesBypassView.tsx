"use client";

import { useMemo, useState } from "react";
import {
  ActionIcon,
  Badge,
  Box,
  Button,
  Card,
  Center,
  Group,
  SegmentedControl,
  Select,
  Stack,
  Switch,
  Table,
  Tabs,
  Text,
  TextInput,
  ThemeIcon,
  Title,
  Tooltip,
} from "@mantine/core";
import {
  IconBan,
  IconCheck,
  IconCode,
  IconLockOpen,
  IconPlus,
  IconSearch,
  IconShieldLock,
  IconSparkles,
  IconTrash,
} from "@tabler/icons-react";
import type {
  BypassCategory,
  BypassEntry,
  UserRule,
  UserRuleKind,
} from "@/types/contracts";
import layoutClasses from "@/styles/layout.module.css";

interface RulesBypassViewProps {
  userRules: UserRule[];
  bypassEntries: BypassEntry[];
  onSaveUserRules: (rules: UserRule[]) => Promise<void>;
  onAddBypassDomain: (domain: string) => Promise<void>;
  onRemoveBypassDomain: (domain: string) => Promise<void>;
}

const BYPASS_CATEGORY_META: Record<
  BypassCategory,
  { label: string; color: string }
> = {
  banking: { label: "Banking", color: "teal" },
  payment: { label: "Payment", color: "blue" },
  windows_update: { label: "Windows Update", color: "cyan" },
  auth: { label: "Auth", color: "grape" },
  gaming_anti_cheat: { label: "Gaming / Anti-Cheat", color: "orange" },
  auto_pinning_fallback: { label: "Auto-Pinning", color: "yellow" },
  user_custom: { label: "Eigene", color: "red" },
};

const RULE_KIND_META: Record<UserRuleKind, { label: string; color: string }> = {
  allow_domain: { label: "Whitelist", color: "teal" },
  block_domain: { label: "Blacklist", color: "red" },
  custom_adblock: { label: "Adblock-Regel", color: "orange" },
  disable_cosmetic_domain: { label: "Kosmetik aus", color: "gray" },
};

export function RulesBypassView({
  userRules,
  bypassEntries,
  onSaveUserRules,
  onAddBypassDomain,
  onRemoveBypassDomain,
}: RulesBypassViewProps) {
  const [ruleKind, setRuleKind] = useState<UserRuleKind>("allow_domain");
  const [ruleValue, setRuleValue] = useState("");
  const [ruleNote, setRuleNote] = useState("");
  const [savingRules, setSavingRules] = useState(false);

  const [bypassDomain, setBypassDomain] = useState("");
  const [bypassCategory, setBypassCategory] = useState<string>("all");
  const [bypassSearch, setBypassSearch] = useState("");
  const [savingBypass, setSavingBypass] = useState(false);

  const filteredBypass = useMemo(() => {
    const q = bypassSearch.trim().toLowerCase();
    return bypassEntries.filter((entry) => {
      if (bypassCategory !== "all" && entry.category !== bypassCategory) {
        return false;
      }
      if (!q) return true;
      return (
        entry.pattern.toLowerCase().includes(q) ||
        (entry.note?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [bypassCategory, bypassEntries, bypassSearch]);

  const categoryCounts = useMemo(() => {
    const counts: Record<string, number> = { all: bypassEntries.length };
    for (const entry of bypassEntries) {
      counts[entry.category] = (counts[entry.category] ?? 0) + 1;
    }
    return counts;
  }, [bypassEntries]);

  const handleAddRule = async () => {
    const val = ruleValue.trim();
    if (!val) return;
    setSavingRules(true);
    try {
      const next: UserRule[] = [
        ...userRules,
        {
          id: `user-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          kind: ruleKind,
          value: val,
          enabled: true,
          note: ruleNote.trim() ? ruleNote.trim() : null,
        },
      ];
      await onSaveUserRules(next);
      setRuleValue("");
      setRuleNote("");
    } finally {
      setSavingRules(false);
    }
  };

  const handleToggleRule = async (id: string, enabled: boolean) => {
    setSavingRules(true);
    try {
      const next = userRules.map((r) => (r.id === id ? { ...r, enabled } : r));
      await onSaveUserRules(next);
    } finally {
      setSavingRules(false);
    }
  };

  const handleDeleteRule = async (id: string) => {
    setSavingRules(true);
    try {
      const next = userRules.filter((r) => r.id !== id);
      await onSaveUserRules(next);
    } finally {
      setSavingRules(false);
    }
  };

  const handleAddBypass = async () => {
    const val = bypassDomain.trim();
    if (!val) return;
    setSavingBypass(true);
    try {
      await onAddBypassDomain(val);
      setBypassDomain("");
    } finally {
      setSavingBypass(false);
    }
  };

  return (
    <div className={layoutClasses.viewportPage}>
      <Card p="md" style={{ flexShrink: 0 }}>
        <Title order={2}>Regeln &amp; HTTPS-Bypass</Title>
        <Text size="sm" c="dimmed">
          Eigene Whitelist-/Blacklist-/Adblock-Regeln sowie TLS-Passthrough-Ausnahmen (Banking,
          Payment, Auth, Gaming, Pinning)
        </Text>
      </Card>

      <Tabs
        defaultValue="rules"
        variant="pills"
        radius="md"
        keepMounted={false}
        className={layoutClasses.flexTabs}
      >
        <Tabs.List mb="md" style={{ flexShrink: 0 }}>
          <Tabs.Tab value="rules" leftSection={<IconCode size={15} />}>
            Eigene Regeln ({userRules.length})
          </Tabs.Tab>
          <Tabs.Tab value="bypass" leftSection={<IconShieldLock size={15} />}>
            HTTPS-Bypass ({bypassEntries.length})
          </Tabs.Tab>
        </Tabs.List>

        <Tabs.Panel value="rules" className={layoutClasses.flexTabPanel}>
          <Card p="md" style={{ flexShrink: 0 }}>
            <Group align="flex-end" wrap="wrap" gap="sm">
              <Select
                label="Regeltyp"
                value={ruleKind}
                onChange={(v) => v && setRuleKind(v as UserRuleKind)}
                data={[
                  { value: "allow_domain", label: "Domain-Whitelist (Zulassen)" },
                  { value: "block_domain", label: "Domain-Blacklist (Blockieren)" },
                  { value: "custom_adblock", label: "Eigene Adblock-Regel" },
                  {
                    value: "disable_cosmetic_domain",
                    label: "Kosmetisches Filtern deaktivieren",
                  },
                ]}
                w={260}
              />
              <TextInput
                label={
                  ruleKind === "custom_adblock" ? "Adblock-Regel" : "Domain (z. B. example.de)"
                }
                placeholder={
                  ruleKind === "custom_adblock" ? "||ads.example.com^" : "example.de"
                }
                value={ruleValue}
                onChange={(e) => setRuleValue(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleAddRule();
                }}
                style={{ flex: 1, minWidth: 220 }}
              />
              <TextInput
                label="Notiz (optional)"
                placeholder="Grund oder Beschreibung"
                value={ruleNote}
                onChange={(e) => setRuleNote(e.currentTarget.value)}
                style={{ flex: 1, minWidth: 180 }}
              />
              <Button
                leftSection={<IconPlus size={16} />}
                loading={savingRules}
                onClick={() => void handleAddRule()}
              >
                Hinzufügen
              </Button>
            </Group>
          </Card>

          <Card p={0} className={layoutClasses.flexTableCard}>
            {userRules.length === 0 ? (
              <Center py={48}>
                <Stack align="center" gap={6}>
                  <Text size="sm" fw={500}>
                    Noch keine eigenen Regeln angelegt
                  </Text>
                  <Text size="xs" c="dimmed">
                    Füge oben eine Whitelist-, Blacklist- oder Adblock-Regel hinzu.
                  </Text>
                </Stack>
              </Center>
            ) : (
              <Box
                data-testid="rules-scroll-container"
                className={layoutClasses.flexScrollContainer}
              >
                <Table verticalSpacing="xs" horizontalSpacing="md" highlightOnHover>
                  <Table.Thead className={layoutClasses.stickyHead}>
                    <Table.Tr>
                      <Table.Th w={80}>Aktiv</Table.Th>
                      <Table.Th w={145}>Typ</Table.Th>
                      <Table.Th>Wert / Domain</Table.Th>
                      <Table.Th>Notiz</Table.Th>
                      <Table.Th w={70} ta="right">
                        Aktion
                      </Table.Th>
                    </Table.Tr>
                  </Table.Thead>
                  <Table.Tbody>
                    {userRules.map((rule) => {
                      const meta = RULE_KIND_META[rule.kind];
                      return (
                        <Table.Tr key={rule.id}>
                          <Table.Td>
                            <Switch
                              size="xs"
                              checked={rule.enabled}
                              disabled={savingRules}
                              onChange={(e) =>
                                void handleToggleRule(rule.id, e.currentTarget.checked)
                              }
                            />
                          </Table.Td>
                          <Table.Td>
                            <Badge
                              size="sm"
                              variant="light"
                              color={meta.color}
                              leftSection={
                                rule.kind === "allow_domain" ? (
                                  <IconCheck size={11} />
                                ) : rule.kind === "block_domain" ? (
                                  <IconBan size={11} />
                                ) : rule.kind === "disable_cosmetic_domain" ? (
                                  <IconSparkles size={11} />
                                ) : (
                                  <IconCode size={11} />
                                )
                              }
                            >
                              {meta.label}
                            </Badge>
                          </Table.Td>
                          <Table.Td>
                            <Text size="xs" fw={600} className="mono-text">
                              {rule.value}
                            </Text>
                          </Table.Td>
                          <Table.Td>
                            <Text size="xs" c="dimmed">
                              {rule.note ?? "—"}
                            </Text>
                          </Table.Td>
                          <Table.Td ta="right">
                            <Tooltip label="Regel entfernen">
                              <ActionIcon
                                size="sm"
                                variant="subtle"
                                color="red"
                                disabled={savingRules}
                                onClick={() => void handleDeleteRule(rule.id)}
                                aria-label="Regel entfernen"
                              >
                                <IconTrash size={14} />
                              </ActionIcon>
                            </Tooltip>
                          </Table.Td>
                        </Table.Tr>
                      );
                    })}
                  </Table.Tbody>
                </Table>
              </Box>
            )}
          </Card>
        </Tabs.Panel>

        <Tabs.Panel value="bypass" className={layoutClasses.flexTabPanel}>
          <Card p="md" style={{ flexShrink: 0 }}>
            <Stack gap="sm">
              <Group align="flex-end" wrap="wrap" gap="sm">
                <TextInput
                  label="HTTPS-Bypass-Domain hinzufügen"
                  placeholder="z. B. meine-bank.de oder *.intern.local"
                  value={bypassDomain}
                  onChange={(e) => setBypassDomain(e.currentTarget.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void handleAddBypass();
                  }}
                  style={{ flex: 1, minWidth: 260 }}
                />
                <Button
                  leftSection={<IconLockOpen size={16} />}
                  loading={savingBypass}
                  onClick={() => void handleAddBypass()}
                >
                  Zum Bypass hinzufügen
                </Button>
              </Group>

              <Group gap="sm" wrap="wrap" align="center">
                <TextInput
                  placeholder="Bypass-Einträge durchsuchen..."
                  leftSection={<IconSearch size={14} />}
                  value={bypassSearch}
                  onChange={(e) => setBypassSearch(e.currentTarget.value)}
                  w={260}
                />
                <Box style={{ overflowX: "auto", maxWidth: "100%" }}>
                  <SegmentedControl
                    size="xs"
                    value={bypassCategory}
                    onChange={setBypassCategory}
                    data={[
                      { label: `Alle (${categoryCounts.all ?? 0})`, value: "all" },
                      { label: `Banking (${categoryCounts.banking ?? 0})`, value: "banking" },
                      { label: `Payment (${categoryCounts.payment ?? 0})`, value: "payment" },
                      {
                        label: `Windows Update (${categoryCounts.windows_update ?? 0})`,
                        value: "windows_update",
                      },
                      { label: `Auth (${categoryCounts.auth ?? 0})`, value: "auth" },
                      {
                        label: `Gaming (${categoryCounts.gaming_anti_cheat ?? 0})`,
                        value: "gaming_anti_cheat",
                      },
                      {
                        label: `Auto-Pinning (${categoryCounts.auto_pinning_fallback ?? 0})`,
                        value: "auto_pinning_fallback",
                      },
                      {
                        label: `Eigene (${categoryCounts.user_custom ?? 0})`,
                        value: "user_custom",
                      },
                    ]}
                  />
                </Box>
              </Group>
            </Stack>
          </Card>

          <Card p={0} className={layoutClasses.flexTableCard}>
            {filteredBypass.length === 0 ? (
              <Center py={48}>
                <Text size="sm" c="dimmed">
                  Keine HTTPS-Bypass-Einträge in dieser Kategorie.
                </Text>
              </Center>
            ) : (
              <Box
                data-testid="bypass-scroll-container"
                className={layoutClasses.flexScrollContainer}
              >
                <Table verticalSpacing="xs" horizontalSpacing="md" highlightOnHover>
                  <Table.Thead className={layoutClasses.stickyHead}>
                    <Table.Tr>
                      <Table.Th>Muster / Domain</Table.Th>
                      <Table.Th w={175}>Kategorie</Table.Th>
                      <Table.Th w={110}>Herkunft</Table.Th>
                      <Table.Th>Hinweis</Table.Th>
                      <Table.Th w={75} ta="right">
                        Entfernen
                      </Table.Th>
                    </Table.Tr>
                  </Table.Thead>
                  <Table.Tbody>
                    {filteredBypass.map((entry) => {
                      const meta = BYPASS_CATEGORY_META[entry.category];
                      return (
                        <Table.Tr key={`${entry.category}-${entry.pattern}`}>
                          <Table.Td>
                            <Group gap={6} wrap="nowrap">
                              <ThemeIcon size="xs" variant="light" color={meta.color}>
                                <IconLockOpen size={11} />
                              </ThemeIcon>
                              <Text size="xs" fw={600} className="mono-text">
                                {entry.pattern}
                              </Text>
                            </Group>
                          </Table.Td>
                          <Table.Td>
                            <Badge size="sm" variant="light" color={meta.color}>
                              {meta.label}
                            </Badge>
                          </Table.Td>
                          <Table.Td>
                            <Badge
                              size="xs"
                              variant="default"
                              color={entry.builtin ? "gray" : "blue"}
                            >
                              {entry.builtin ? "Standard" : "Benutzer"}
                            </Badge>
                          </Table.Td>
                          <Table.Td>
                            <Text size="xs" c="dimmed">
                              {entry.note ?? "—"}
                            </Text>
                          </Table.Td>
                          <Table.Td ta="right">
                            <Tooltip label={`${entry.pattern} aus HTTPS-Bypass entfernen`}>
                              <ActionIcon
                                size="sm"
                                variant="subtle"
                                color="red"
                                disabled={savingBypass}
                                onClick={() => void onRemoveBypassDomain(entry.pattern)}
                                aria-label="Bypass entfernen"
                              >
                                <IconTrash size={14} />
                              </ActionIcon>
                            </Tooltip>
                          </Table.Td>
                        </Table.Tr>
                      );
                    })}
                  </Table.Tbody>
                </Table>
              </Box>
            )}
          </Card>
        </Tabs.Panel>
      </Tabs>
    </div>
  );
}

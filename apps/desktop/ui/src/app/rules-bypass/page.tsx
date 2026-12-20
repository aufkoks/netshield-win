"use client";

import { RulesBypassView } from "@/components/RulesBypassView";
import { useNetShield } from "@/components/providers/NetShieldProvider";

export default function RulesBypassPage() {
  const {
    config,
    bypassEntries,
    saveUserRules,
    addBypassDomain,
    removeBypassDomain,
  } = useNetShield();

  return (
    <RulesBypassView
      userRules={config?.user_rules ?? []}
      bypassEntries={bypassEntries}
      onSaveUserRules={saveUserRules}
      onAddBypassDomain={addBypassDomain}
      onRemoveBypassDomain={removeBypassDomain}
    />
  );
}

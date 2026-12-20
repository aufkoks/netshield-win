"use client";

import { FilterListsView } from "@/components/FilterListsView";
import { useNetShield } from "@/components/providers/NetShieldProvider";

export default function FilterListsPage() {
  const {
    config,
    status,
    updatingLists,
    lastUpdateReport,
    toggleFilterList,
    addCustomList,
    updateFilterListsNow,
  } = useNetShield();

  return (
    <FilterListsView
      lists={config?.filter_lists ?? []}
      activeRules={status?.filter_stats.active_rules ?? 0}
      updateIntervalHours={config?.settings.list_update_interval_hours ?? 24}
      updating={updatingLists}
      lastReport={lastUpdateReport}
      onToggleList={toggleFilterList}
      onAddCustomList={addCustomList}
      onUpdateNow={updateFilterListsNow}
    />
  );
}

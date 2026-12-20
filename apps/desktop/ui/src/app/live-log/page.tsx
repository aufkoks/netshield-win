"use client";

import { Suspense } from "react";
import { useSearchParams } from "next/navigation";
import { LiveLogView } from "@/components/LiveLogView";
import { useNetShield } from "@/components/providers/NetShieldProvider";

function LiveLogContent() {
  const searchParams = useSearchParams();
  const initialQuery = searchParams.get("q") ?? "";

  const {
    events,
    streamPaused,
    toggleStreamPaused,
    clearEventsView,
    quickAllowDomain,
    quickBlockDomain,
    addBypassDomain,
  } = useNetShield();

  return (
    <LiveLogView
      events={events}
      initialQuery={initialQuery}
      streamPaused={streamPaused}
      onToggleStreamPaused={toggleStreamPaused}
      onClearView={clearEventsView}
      onQuickAllow={quickAllowDomain}
      onQuickBlock={quickBlockDomain}
      onAddBypass={addBypassDomain}
    />
  );
}

export default function LiveLogPage() {
  return (
    <Suspense fallback={null}>
      <LiveLogContent />
    </Suspense>
  );
}

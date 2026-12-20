"use client";

import { OverviewView } from "@/components/OverviewView";
import { useNetShield } from "@/components/providers/NetShieldProvider";

export default function OverviewPage() {
  const {
    status,
    events,
    trafficHistory,
    chromeStatus,
    busyAction,
    toggleProtection,
    pause5Min,
    resumeProtection,
  } = useNetShield();

  return (
    <OverviewView
      status={status}
      events={events}
      trafficHistory={trafficHistory}
      chromeStatus={chromeStatus}
      busyAction={busyAction}
      onToggleProtection={toggleProtection}
      onPause5Min={pause5Min}
      onResume={resumeProtection}
    />
  );
}

"use client";

import { SettingsView } from "@/components/SettingsView";
import { useNetShield } from "@/components/providers/NetShieldProvider";

export default function SettingsPage() {
  const {
    config,
    status,
    autostartEnabled,
    chromeStatus,
    accentColor,
    setAccentColor,
    saveSettings,
    toggleAutostart,
    installCa,
    uninstallCa,
    resetSystemProxy,
    installChromeExtension,
    registerChromeExtension,
  } = useNetShield();

  return (
    <SettingsView
      settings={config?.settings ?? null}
      caStatus={status?.ca_status ?? null}
      autostartEnabled={autostartEnabled}
      chromeStatus={chromeStatus}
      accentColor={accentColor}
      onChangeAccentColor={setAccentColor}
      onSaveSettings={saveSettings}
      onToggleAutostart={toggleAutostart}
      onInstallCa={installCa}
      onUninstallCa={uninstallCa}
      onResetSystemProxy={resetSystemProxy}
      onInstallChromeExtension={installChromeExtension}
      onRegisterChromeExtension={registerChromeExtension}
    />
  );
}

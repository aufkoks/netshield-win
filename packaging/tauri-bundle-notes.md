# Nopane — Tauri v2 Windows Bundle & Packaging Notes

Diese Hinweise beschreiben die empfohlene Bundle-Konfiguration für `apps/desktop/src-tauri/tauri.conf.json` (NSIS & MSI) sowie den Ablauf des Release-Builds mit `packaging/build-release.ps1`.

---

## 1. Bundle-Konfiguration

`apps/desktop/src-tauri/tauri.conf.json` enthält die NSIS-Hooks, die Erweiterung (`chrome-extension/`) und die Notfall-Skripte (`scripts/`). `build-release.ps1` ergänzt per `--config` die frisch gebaute `nopane-native-host.exe` und, falls vorhanden, `packaging/nopane-firefox.xpi`. **Installer für Kunden deshalb immer mit `build-release.ps1` bauen**, sonst kann sich die Browser-Erweiterung nicht verbinden.

### Wichtige Entscheidungen

1. **`installMode: "currentUser"` (Non-Admin-Default):**
   - Die Installation und der tägliche Betrieb von Nopane benötigen **keine** Administratorrechte.
   - Nur das einmalige Hinterlegen/Entfernen des öffentlichen Root-CA-Zertifikats in `LocalMachine\ROOT` löst on-demand einen UAC-Prompt aus.
2. **NSIS-Hooks (`packaging/nsis/hooks.nsh`):**
   - `NSIS_HOOK_PREUNINSTALL` schaltet einen auf `127.0.0.1` zeigenden Systemproxy ab (`HKCU` + WinINet-Refresh), bereinigt HKCU-Native-Messaging-Registrierungen (alle Browser) und fragt interaktiv nach der Entfernung der Root-CA aus `LocalMachine\ROOT`.
   - `NSIS_HOOK_PREINSTALL` ersetzt eine vorhandene Installation der Version 0.1.x (NSIS und MSI), die noch anders hieß. `NSIS_HOOK_POSTINSTALL` stellt Verknüpfungen und Autostart auf die neue Datei um. Einstellungen und Zertifikat übernimmt die App beim ersten Start (`umzug.rs`).
   - `NSIS_HOOK_POSTUNINSTALL` fragt interaktiv, ob `%LOCALAPPDATA%\Nopane\data` (Konfiguration, Filterlisten-Cache und DPAPI-geschützter CA-Key) gelöscht werden soll.
   - Im Silent-Modus (`/S`) werden interaktive Dialoge übersprungen; der Proxy-Reset läuft jedoch **immer** automatisch.
3. **Next.js Static Export (`apps/desktop/ui/out`):**
   - `tauri.conf.json` verweist auf `frontendDist: "../ui/out"` (erzeugt durch `npm --prefix ../ui run build` / `next build` mit `output: "export"`).
   - In `apps/desktop/src-tauri/Cargo.toml` bleibt `custom-protocol` als Default-Feature aktiv, sodass auch `cargo build --release` das eingebettete `ui/out` lädt.
4. **MSI (WiX) Hinweis:**
   - `wix.upgradeCode` stammt aus Version 0.1.x und darf sich nie ändern, sonst ersetzt das MSI alte Installationen nicht.
   - Tauri v2 unterstützt MSI-Bundles parallel zu NSIS. Da `installerHooks` NSIS-spezifisch sind, bleibt der NSIS-Installer der primäre Endnutzer-Installer für Windows.
   - Bei MSI-Deployments (z. B. Enterprise/GPO) sollte `scripts/emergency-proxy-reset.ps1` als Deinstallations-CustomAction oder Admin-Skript eingebunden werden.

---

## 2. Native Messaging Host & Chrome Extension

- Der Native Messaging Host (`apps/native-messaging-host`, Binary `nopane-native-host.exe`) wird als leichtgewichtige eigenständige Exe gebaut und über `register-native-host.ps1` ausschließlich in `HKCU` registriert.
- Die Chrome MV3 Extension (`apps/chrome-extension/`) wird im Release-Paket unter `dist/chrome-extension/` bereitgestellt und kann über `chrome://extensions` (Entwicklermodus -> „Entpackte Erweiterung laden“) eingebunden oder später über den Chrome Web Store veröffentlicht werden.

---

## 3. Release-Build ausführen (Windows PowerShell 5.1)

```powershell
# Trockenlauf ohne Dateiaenderungen (empfohlen fuer CI/Pruefung)
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1 -WhatIf
# alternativ:
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1 -DryRun

# Vollstaendiger Release-Build nach .\dist
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1 -Configuration Release

# Teil-Build ohne Tauri-Desktop (z. B. CLI + Native Host + Chrome Extension)
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1 -SkipDesktop
```

### Erwartete `dist/`-Struktur

```text
dist/
├── SHA256SUMS.txt
├── bin/
│   └── cli-runner.exe
├── installers/
│   ├── Nopane_*_x64-setup.exe   (NSIS)
│   └── Nopane_*_x64_en-US.msi   (MSI, falls aktiviert)
├── native-messaging/
│   ├── nopane-native-host.exe
│   ├── register-native-host.ps1
│   └── unregister-native-host.ps1
├── chrome-extension/
│   ├── manifest.json
│   ├── background.js
│   ├── popup.html / popup.css / popup.js
│   └── icons/
├── emergency-tools/
│   ├── emergency-proxy-reset.ps1
│   └── emergency-proxy-reset.bat
└── docs/
    ├── SECURITY_CHECKLIST.md
    └── tauri-bundle-notes.md
```

---

## 4. Code Signing (Vorbereitung für Produktion)

Für öffentliche Releases sollten alle ausführbaren Dateien (`cli-runner.exe`, `nopane-native-host.exe`, `nopane.exe` sowie die NSIS/MSI-Installer) mit einem EV- oder Trusted-Signing-Zertifikat (Authenticode, SHA-256 + RFC-3161 Timestamp) signiert werden (`bundle.windows.certificateThumbprint` bzw. `signCommand` in `tauri.conf.json`).

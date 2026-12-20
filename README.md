# NetShieldWin

Schneller, ressourcenschonender und datenschutzfreundlicher **Windows-weiter Ad- & Tracker-Blocker** auf Betriebssystem-Ebene — unabhängig von Browser-Limits wie Chrome Manifest V3.

## Kernfunktionen

- **Systemweiter HTTP/HTTPS-Filter-Proxy (`127.0.0.1`):** Strikt nur lokal gebunden (niemals `0.0.0.0`), inkl. vollem **WebSocket (`wss://` / `101 Switching Protocols`)** Upgrade-Support.
- **Brave `adblock-rust` Filter-Engine:** 20 vorkonfigurierte große Filterlisten (EasyList, EasyPrivacy, EasyList Germany, uBlock Origin, AdGuard, HaGeZi Light/PRO/ULTIMATE/TIF, OISD, Fanboy, Peter Lowe, StevenBlack Hosts) + eigene Listen-URLs, automatischer ETag-Hintergrund-Updater beim Start & periodisch, sowie **`lol_html` kosmetisches Filtern** (standardmäßig EIN, pro Domain & global deaktivierbar).
- **Sicherheit & Fail-Safe:**
  - Lokale ECDSA-P256 Root-CA in `%LOCALAPPDATA%\NetShieldWin\ca\` (privater Schlüssel geschützt via Windows **DPAPI CurrentUser** + restriktiver **NTFS-ACL**).
  - Systemweite 1-Klick-Installation/Deinstallation des öffentlichen Zertifikats in `LocalMachine\ROOT` via On-Demand-UAC (Alltagsbetrieb ohne Admin-Rechte).
  - **108 Standard-HTTPS-Bypass-Einträge & 46 Whitelist-Regeln** für Online-Banking, Zahlungsanbieter, Windows Update/NCSI, Discord, TeamSpeak, Spotify, Steam, Epic, Battle.net, Riot, EA, Ubisoft, Xbox/Minecraft, Twitch-Chat/Login + automatischer Fallback bei Certificate Pinning.
  - **5-stufiger Windows-Proxy-Crash-Schutz** (atomares Backup, RAII-Guard, Panic-Hook, Win32 Console/Session-Handler, Crash-Recovery beim Start) + eigenständiges `scripts/emergency-proxy-reset.bat`.
- **Desktop-App (Tauri v2 + Next.js + Mantine v8 im Homarr-Dark-Design):** System-Tray-Icon, Live-Übersicht, Live-Protokoll (1-Klick Zulassen/Blockieren/Bypass), Filterlisten-Manager, Regeln/Bypass-Verwaltung, Einstellungen & **1-Klick GitHub-Release-Updater**.
- **Chrome MV3 Extension & Native Messaging Bridge:** Sicher verbunden über Windows Named Pipe (`\\.\pipe\NetShieldWin-Control`, kein offener TCP-Steuerport) mit fester Extension-ID, 1-Klick-Installationsbutton in den Einstellungen sowie integriertem **Twitch-Schutz** (HLS-Backup-Stream gegen Purple Screen, Anti-Adblock-/Promo-Banner-Schutz, Statistik & Achievement-Badges).

## Installation

1. Lade im Bereich **[Releases](https://github.com/aufkoks/netshield-win/releases/latest)** den Installer `NetShieldWin_*_x64-setup.exe` (oder `.msi`) herunter und führe ihn aus.
2. Für die Chrome-/Edge-/Brave-Extension: Lade `NetShieldWin_*_chrome-extension.zip` herunter (oder nutze den 1-Klick-Button **„Chrome-Extension installieren“** in den Einstellungen).
3. Im Notfall (falls Windows-Proxy je hängen bleibt): Doppelklick auf `emergency-proxy-reset.bat`.

## Selber bauen & testen

```powershell
# Alle Workspace-Tests (ohne Änderungen an echter Windows-Registry / Zertifikatsspeicher)
cargo test --workspace

# Komplettes Windows-Release-Paket (NSIS + MSI + Chrome-Extension + SHA256SUMS.txt)
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1
```

Weitere Architekturdetails stehen in [`ARCHITECTURE.md`](ARCHITECTURE.md).

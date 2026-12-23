<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/nopane-logo-dunkel.svg">
  <img src="assets/brand/nopane-logo-hell.svg" alt="nopane" height="72">
</picture>

**Nopane – system-wide ad blocker for Windows**

Not affiliated with Microsoft.

Schneller, ressourcenschonender und datenschutzfreundlicher **Windows-weiter Ad- & Tracker-Blocker** auf Betriebssystem-Ebene — unabhängig von Browser-Limits wie Chrome Manifest V3.

## Kernfunktionen

- **Systemweiter HTTP/HTTPS-Filter-Proxy (`127.0.0.1`):** Strikt nur lokal gebunden (niemals `0.0.0.0`), inkl. vollem **WebSocket (`wss://` / `101 Switching Protocols`)** Upgrade-Support.
- **Brave `adblock-rust` Filter-Engine:** 20 vorkonfigurierte große Filterlisten (EasyList, EasyPrivacy, EasyList Germany, uBlock Origin, AdGuard, HaGeZi Light/PRO/ULTIMATE/TIF, OISD, Fanboy, Peter Lowe, StevenBlack Hosts) + eigene Listen-URLs, automatischer ETag-Hintergrund-Updater beim Start & periodisch, sowie **`lol_html` kosmetisches Filtern** (standardmäßig EIN, pro Domain & global deaktivierbar).
- **Sicherheit & Fail-Safe:**
  - Lokale ECDSA-P256 Root-CA in `%LOCALAPPDATA%\NetShieldWin\ca\` (privater Schlüssel geschützt via Windows **DPAPI CurrentUser** + restriktiver **NTFS-ACL**).
  - Systemweite 1-Klick-Installation/Deinstallation des öffentlichen Zertifikats in `LocalMachine\ROOT` via On-Demand-UAC (Alltagsbetrieb ohne Admin-Rechte).
  - **Fester App-Katalog mit 121 Programmen** (Spiele, Launcher, Anti-Cheat, Chat, Streaming, Banking …, u. a. Escape from Tarkov, BattlEye, Twitch-Chat, Discord, Steam): Sie bleiben immer unangetastet. Quelle ist `crates/contracts/data/app_profiles.json`.
  - **Nur Browser werden entschlüsselt** (Standard). Bei allen anderen Programmen prüft Nopane höchstens die Adresse. Dazu kommt ein automatischer Fallback bei Certificate Pinning.
  - **5-stufiger Windows-Proxy-Crash-Schutz** (atomares Backup, RAII-Guard, Panic-Hook, Win32 Console/Session-Handler, Crash-Recovery beim Start) + eigenständiges `scripts/emergency-proxy-reset.bat`.
- **Desktop-App (Tauri v2 + Next.js + Mantine v8, Liquid-Glass-Design, dunkel und hell):** Übersicht, Live-Aktivität, Filterlisten, eigene Regeln, Einstellungen, Tray-Symbol und Updater. „Weniger Effekte“ schaltet Glas und Animationen für schwächere PCs ab.
- **Sechs Sprachen:** Deutsch, Englisch, Französisch, Spanisch, Polnisch und Türkisch in App, Tray und Erweiterung.
- **Browser-Erweiterung für Chrome, Edge, Firefox, Brave, Opera und Vivaldi:** Verbunden über Windows Named Pipe (`\\.\pipe\NetShieldWin-Control`, kein offener TCP-Steuerport). Einrichtung in der App unter **Einstellungen → Browser-Erweiterung**.

## Installation

1. Lade im Bereich **[Releases](https://github.com/aufkoks/netshield-win/releases/latest)** den Installer `Nopane_*_x64-setup.exe` (oder `.msi`) herunter und führe ihn aus.
2. Browser-Erweiterung: In Nopane **Einstellungen → Browser-Erweiterung → Einrichten** öffnen und den Schritten folgen. Alles Nötige ist im Installer enthalten.
3. Im Notfall (falls Windows-Proxy je hängen bleibt): Doppelklick auf `emergency-proxy-reset.bat`.

### Update von NetShieldWin

Nopane hieß bis Version 0.1.2 NetShieldWin. Der Installer ersetzt die alte App und übernimmt Einstellungen, Autostart, Zertifikat und Browser-Anmeldung. Ordner `%LOCALAPPDATA%\NetShieldWin`, Named Pipe und Erweiterungs-IDs behalten deshalb ihre alten Namen.

## Selber bauen & testen

```powershell
# Alle Workspace-Tests (ohne Änderungen an echter Windows-Registry / Zertifikatsspeicher)
cargo test --workspace

# Komplettes Windows-Release-Paket (NSIS + MSI + Chrome-Extension + SHA256SUMS.txt)
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1
```

Weitere Architekturdetails stehen in [`ARCHITECTURE.md`](ARCHITECTURE.md).

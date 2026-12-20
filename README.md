# NetShieldWin

Systemweiter, datenschutzfreundlicher Windows-Ad- & Tracker-Blocker auf Basis eines **strikt lokalen** HTTP/HTTPS-Filter-Proxys (`127.0.0.1`).

> **Architektur:** Rust (Tokio / Hyper v1 / `rustls`) + Brave `adblock-rust` + `lol_html` + Tauri v2 (Next.js 15 / Mantine v8 Homarr-Dashboard) + Chrome/Edge/Brave MV3 Extension (Native Messaging über lokale Named Pipe).

---

## Features

- **Strikt lokal (`127.0.0.1`):** Der Proxy bindet niemals an `0.0.0.0` oder LAN-Interfaces (Self-Loop- & Loopback-Peer-Schutz aktiv).
- **Brave `adblock-rust` Filter-Engine:** Unterstützt EasyList, EasyPrivacy, EasyList Germany, uBlock Origin, AdGuard, Fanboy, HaGeZi, OISD, Peter Lowe und StevenBlack Hosts (**20 Builtin-Listen** inkl. automatischem Start-/Intervall-Update per ETag/`304`).
- **Kosmetisches Filtern:** Injiziert CSS-Hiding-Regeln per `lol_html` (Plain, Gzip, Deflate, Brotli) — standardmäßig aktiv, global & pro Domain abschaltbar.
- **Sichere HTTPS-Inspektion & WebSocket-Support:**
  - Lokale ECDSA-P256 Root-CA mit **CurrentUser-DPAPI** + geschützter **NTFS-ACL** (nur aktuelle Benutzer-SID).
  - Öffentliches Zertifikat wird nur auf Wunsch per **On-Demand-UAC** in `LocalMachine\ROOT` hinterlegt; Proxy & UI laufen im Alltag **ohne Admin-Rechte**.
  - Unterstützt `wss://` WebSocket-Upgrades (`101 Switching Protocols`).
  - **108 Builtin-HTTPS-Bypass-Regeln** & **46 Whitelist-Regeln** (Banking, Payment, Windows Update/NCSI, Spotify, Discord, TeamSpeak, Messenger, Steam, Riot, Battle.net, EA, Ubisoft, Xbox/Minecraft, Twitch Chat/Login, Passwort-Manager) plus automatischer **Certificate-Pinning-Fallback**.
- **5-stufiger Windows-Proxy-Ausfallschutz:** Atomares Vorab-Backup (`proxy-backup.json`), RAII `ProxyGuard`, Panic-Hook, `SetConsoleCtrlHandler` / `WM_ENDSESSION` sowie Crash-Recovery & Standalone-Notfall-Reset (`scripts/emergency-proxy-reset.ps1/.bat`).
- **Desktop-App (Tauri v2):** Homarr-Dark-Mode-Dashboard (`#242424`), System-Tray, Live-Protokoll, `Ctrl+K` Spotlight-Suche, 1-Klick-Installations-Flow für die Chrome-Extension und **1-Klick Software-Updater** (GitHub Releases `Domox88/netshield-win`).
- **Chrome / Edge / Brave MV3 Extension:** Live-Domain-Badge, 1-Klick Whitelist/Block/Bypass/Kosmetik-Toggle, Mini-Log sowie integrierter, abschaltbarer **Twitch-Schutz** (SSAI-Ad-Erkennung, Promo-Banner-Toggle, Statistiken & Badges).

---

## Installation

1. Lade aus den **[GitHub Releases](https://github.com/Domox88/netshield-win/releases/latest)** den Installer herunter:
   - `NetShieldWin_0.1.0_x64-setup.exe` (empfohlen, NSIS, ohne Admin-Rechte)
   - alternativ `NetShieldWin_0.1.0_x64_en-US.msi` (WiX MSI)
   - Optional: prüfe die Datei gegen `SHA256SUMS.txt`.
2. Starte **NetShieldWin** (läuft im Windows-System-Tray).
3. Für HTTPS-Filterung: unter **Einstellungen → Root-CA** einmalig das lokale Zertifikat installieren (einmaliger UAC-Prompt).

### Chrome / Edge / Brave Extension installieren

1. Lade `NetShieldWin_0.1.0_chrome-extension.zip` herunter und entpacke es (oder nutze in der Desktop-App **Einstellungen → „Chrome-Extension installieren“**).
2. Die Extension besitzt eine feste deterministische ID (`fkhmbdcapnjahcnmigkbljfconapjbeb`).
3. Öffne `chrome://extensions`, aktiviere **Entwicklermodus** und ziehe den Ordner `chrome-extension` per Drag & Drop hinein.
4. Starte optional `native-messaging\register-native-host.ps1` (ohne Admin-Rechte, registriert ausschließlich in `HKCU`).

---

## Notfall-Proxy-Reset

Falls der Systemproxy nach einem unerwarteten Stromausfall/Kill jemals aktiv bleiben sollte:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\emergency-proxy-reset.ps1
```

Oder per Doppelklick auf `scripts\emergency-proxy-reset.bat` (erfordert keine Administratorrechte).

---

## Entwicklung & Tests

```powershell
# Workspace-Tests (strikt ohne Änderungen an echter Registry / LocalMachine\ROOT)
cargo test --workspace

# Desktop-Backend-Tests & Frontend-Build
cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml
npm --prefix apps/desktop/ui run build

# Native Messaging Host Tests
cargo test --manifest-path apps/native-messaging-host/Cargo.toml

# Komplettes Release-Paket nach dist/ bauen
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1
```

Weitere Details: [ARCHITECTURE.md](ARCHITECTURE.md) · [packaging/SECURITY_CHECKLIST.md](packaging/SECURITY_CHECKLIST.md) · [packaging/tauri-bundle-notes.md](packaging/tauri-bundle-notes.md)

## Lizenz

MIT

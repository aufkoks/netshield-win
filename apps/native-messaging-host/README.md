# NetShieldWin Native Messaging Host (`apps/native-messaging-host`)

Eigenständiger, leichtgewichtiger Rust-Bridge-Prozess (`netshield-native-host.exe`), der Chrome/Edge/Brave Manifest-V3-Erweiterungen sicher über lokale Windows Named Pipes mit NetShieldWin verbindet.

## Funktionsweise

- **Browser ↔ Host (`stdin`/`stdout`):** Chrome-Standard-Framing (4-Byte Little-Endian `u32`-Längenpräfix + UTF-8 JSON, begrenzt auf `contracts::MAX_IPC_FRAME_BYTES` = 1 MiB).
- **Host ↔ NetShieldWin (Named Pipe):** Zeilenbegrenztes UTF-8 JSON (`\n`) über `\\.\pipe\NetShieldWin-Control` (per Umgebungsvariable `NETSHIELD_PIPE` für Tests überschreibbar).
- **Kein offener TCP-Port:** Kommunikation erfolgt ausschließlich lokal über Named Pipes (`reject_remote_clients(true)`).
- **Graceful Offline-Handling:** Läuft NetShieldWin nicht, liefert der Host eine strukturierte `ControlResponse::err` mit `NETSHIELD_OFFLINE:`-Präfix statt abzustürzen.

## Bauen & Testen

```powershell
Set-Location .\apps\native-messaging-host
cargo test
cargo build --release
```

## HKCU-Registrierung (ohne Admin-Rechte)

Das Skript verwendet automatisch die feste deterministische NetShieldWin-Extension-ID (`fkhmbdcapnjahcnmigkbljfconapjbeb`) aus `apps/chrome-extension/manifest.json`. Für spätere Web-Store-IDs lässt sie sich per `-ExtensionId <ID>` überschreiben.

```powershell
# Trockenlauf (keine Änderungen an Registry oder Dateien)
powershell -NoProfile -ExecutionPolicy Bypass -File .\register-native-host.ps1 -WhatIf

# Registrierung für Chrome, Edge und Brave unter HKCU (Standard-ID)
powershell -NoProfile -ExecutionPolicy Bypass -File .\register-native-host.ps1

# Optional mit benutzerdefinierter Extension-ID (z. B. Web Store)
powershell -NoProfile -ExecutionPolicy Bypass -File .\register-native-host.ps1 -ExtensionId <32_ZEICHEN_ID>

# Deregistrierung
powershell -NoProfile -ExecutionPolicy Bypass -File .\unregister-native-host.ps1 -WhatIf
powershell -NoProfile -ExecutionPolicy Bypass -File .\unregister-native-host.ps1
```

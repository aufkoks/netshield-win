# `apps/desktop` — NetShieldWin Desktop (Tauri v2 + Next.js)

Windows-native Desktop-App für **NetShieldWin** mit System-Tray-Integration, automatischer Proxy-Lebenszyklus-Absicherung (`WM_QUERYENDSESSION`/`WM_ENDSESSION` + `RunEvent::Exit`) und einer Oberfläche im Liquid-Glass-Design (Next.js App Router Static Export + Mantine v8).

## Struktur

- `apps/desktop/src-tauri/` — Tauri-v2-Rust-Backend (isoliert über `exclude` in der Root-`Cargo.toml`, `default = ["custom-protocol"]`):
  - Bootet `app_runtime::RuntimeController` (mit `WinInetProxyManager`, `install_process_cleanup_handlers()` und Named-Pipe-Control-IPC `\\.\pipe\NetShieldWin-Control`).
  - Natives Windows-System-Tray-Icon (Status, Schutz Ein/Aus, „Für 5 Min pausieren“ / Fortsetzen, Dashboard öffnen, Beenden).
  - Schließen des Hauptfensters minimiert in den System-Tray; Beenden oder Windows-Abmeldung (`WM_QUERYENDSESSION`/`WM_ENDSESSION`) ruft garantiert `controller.shutdown()` auf und stellt den Systemproxy wieder her.
  - Single-Instance-Schutz (`Local\NetShieldWin-Desktop-SingleInstance`), HKCU-Autostart (`--minimized`) und Einrichtung der Browser-Erweiterung für Chrome, Edge, Firefox, Brave, Opera und Vivaldi (`browser_bridge.rs`).
  - `tauri.conf.json`: `frontendDist: "../ui/out"`, `devUrl: "http://127.0.0.1:3000"`, Next.js-kompatible CSP (`script-src 'self' 'unsafe-inline'`).
- `apps/desktop/ui/` — Frontend-Dashboard (Next.js 15 App Router Static Export + React 19 + TypeScript + Mantine v8 + PostCSS):
  - Design, Seiten und Sprachen: siehe Abschnitt 5 in [`ARCHITECTURE.md`](../../ARCHITECTURE.md).
  - Globaler `NetShieldProvider` im Root-Layout (`src/app/layout.tsx`) hält Zustand und Tauri-Ereignisse über alle Seiten hinweg.
  - Vollständiger interaktiver Mock-Fallback ohne `window.__TAURI_INTERNALS__`.

## Build & Verifikation (PowerShell 5.1)

```powershell
# 1. Next.js Static Export bauen (erzeugt ui/out für Tauri)
Set-Location apps\desktop\ui; npm install; npm run build

# 2. Browser-Vorschau ohne Tauri (Demo-Modus auf 127.0.0.1:3000)
Set-Location apps\desktop\ui; npm run dev

# 3. Tauri-Rust-Backend prüfen & testen
Set-Location apps\desktop\src-tauri; cargo clippy --all-targets --no-deps -- -D warnings; cargo test; cargo check --release
```

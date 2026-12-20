# `apps/desktop` — NetShieldWin Desktop (Tauri v2 + Next.js Homarr UI)

Windows-native Desktop-App für **NetShieldWin** mit System-Tray-Integration, automatischer Proxy-Lebenszyklus-Absicherung (`WM_QUERYENDSESSION`/`WM_ENDSESSION` + `RunEvent::Exit`) und authentischem **Homarr-Dashboard** (Next.js App Router Static Export + Mantine v8).

## Struktur

- `apps/desktop/src-tauri/` — Tauri-v2-Rust-Backend (isoliert über `exclude` in der Root-`Cargo.toml`, `default = ["custom-protocol"]`):
  - Bootet `app_runtime::RuntimeController` (mit `WinInetProxyManager`, `install_process_cleanup_handlers()` und Named-Pipe-Control-IPC `\\.\pipe\NetShieldWin-Control`).
  - Natives Windows-System-Tray-Icon (Status, Schutz Ein/Aus, „Für 5 Min pausieren“ / Fortsetzen, Dashboard öffnen, Beenden).
  - Schließen des Hauptfensters minimiert in den System-Tray; Beenden oder Windows-Abmeldung (`WM_QUERYENDSESSION`/`WM_ENDSESSION`) ruft garantiert `controller.shutdown()` auf und stellt den Systemproxy wieder her.
  - Single-Instance-Schutz (`Local\NetShieldWin-Desktop-SingleInstance`), HKCU-Autostart (`--minimized`) und 1-Klick-Installations-Flow für die Chrome-Extension (feste ID `fkhmbdcapnjahcnmigkbljfconapjbeb`, HKCU-Registrierung + Explorer + `chrome://extensions`).
  - `tauri.conf.json`: `frontendDist: "../ui/out"`, `devUrl: "http://127.0.0.1:3000"`, Next.js-kompatible CSP (`script-src 'self' 'unsafe-inline'`).
- `apps/desktop/ui/` — Frontend-Dashboard (Next.js 15 App Router Static Export + React 19 + TypeScript + Mantine v8 + PostCSS):
  - 1:1 Homarr-Design-Referenz (`homarr-labs/homarr` Commit `1fbe84459829b78dd83b663463679b3bd83ee2c9`): `AppShell` (`Header` `60px` + `Spotlight` `Ctrl+K` + `Navbar` `260px`), `HeroBanner` mit diagonalem Rot-Gradient & animierten gekippten Icon-Spalten (`prefers-reduced-motion` respektiert), `NavLink` mit `5px` Radius, Dark/Light-Toggle & Homarr-Akzentfarben.
  - Globaler `NetShieldProvider` im Root-Layout (`src/app/layout.tsx`) hält State & Tauri-Event-Listener persistent über alle 5 Routen: `/`, `/live-log`, `/filter-lists`, `/rules-bypass`, `/settings`.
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

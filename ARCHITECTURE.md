# ARCHITECTURE.md — NetShieldWin

Systemweiter Windows-Ad- & Tracker-Blocker auf Basis eines strikt lokalen HTTP/HTTPS-Filter-Proxys (`127.0.0.1`).

> **Status:** Meilenstein 1 (Fundament / MVP) ist abgeschlossen und verifiziert.
> Ab hier gilt **striktes Modul-Ownership** für parallele `/swarm`-Worker.

---

## 1. Ordnerstruktur

```text
netshield-win/
├── Cargo.toml                         # Root-Workspace (exclude: desktop/src-tauri, native-messaging-host)
├── ARCHITECTURE.md                    # Dieses Dokument (verbindlich für alle Worker)
├── scripts/
│   ├── emergency-proxy-reset.ps1      # Standalone Notfall-Reset inkl. WinINet-Refresh (-WhatIf-fähig)
│   └── emergency-proxy-reset.bat      # Doppelklick-Wrapper
├── crates/
│   ├── contracts/                     # [FROZEN] Alle Traits, DTOs, LoopbackAddr, IPC-Protokoll, Errors
│   ├── win-sysproxy/                  # [M1] WinINet/Registry, InMemoryMock, BackupStore, ProxyGuard, Crash-Recovery
│   ├── proxy-core/                    # [M1] 127.0.0.1 HTTP/1.1 Proxy, CONNECT-Upgrade, Telemetrie, DecryptedHttpBridge
│   ├── tls-ca/                        # [M1: Passthrough-Stub] -> OWNER: Worker 1
│   ├── filter-engine/                 # [M1: BasicFilterEngine] -> OWNER: Worker 2
│   ├── app-runtime/                   # [M1] RuntimeController (AppController), ConfigStore, Named-Pipe IPC-Server
│   └── integration-tests/             # [M1: 6 E2E-Tests]      -> OWNER: Worker 4
├── apps/
│   ├── cli-runner/                    # [M1] CLI-Starter für lokale Tests & Proxy-Reset
│   ├── desktop/                       # [Placeholder]          -> OWNER: Worker 3 (Tauri v2 + Homarr-UI)
│   ├── chrome-extension/              # [Placeholder]          -> OWNER: Worker 5 (Chrome MV3 Popup)
│   └── native-messaging-host/         # [Placeholder]          -> OWNER: Worker 5 (Rust stdio <-> Named Pipe)
└── packaging/                         # [Placeholder]          -> OWNER: Worker 4 (NSIS/MSI, Security-Audit)
```

---

## 2. Eingefrorene Schnittstellen (`crates/contracts`)

Alle Worker bauen **ausschließlich** gegen diese bereits verdrahteten Verträge:

- **`LoopbackAddr`** (`crates/contracts/src/net.rs`)
  Erzwingt auf Typ-Ebene ausschließlich `127.0.0.1:<port>`. `0.0.0.0`, LAN-IPs und IPv6 werden abgewiesen.
- **TLS / CA / Bypass Factory** (`crates/tls-ca/src/lib.rs`)
  ```rust
  pub fn build_tls_stack(config: &AppConfig, data_dir: &Path) -> Result<TlsStack, ContractError>
  ```
  `TlsStack` enthält `Arc<dyn CertAuthority>`, `Arc<dyn BypassPolicy>`, `Arc<dyn ConnectHandler>`.
  `ConnectHandler::handle_connect(host, port, client_stream: BoxedStream, http_bridge: Arc<dyn DecryptedHttpBridge>)`
  wird von `proxy-core` bereits nach `200 Connection Established` (und Hyper-v1-Upgrade-Spawn) aufgerufen.
- **Filter-Engine Factory** (`crates/filter-engine/src/lib.rs`)
  ```rust
  pub fn build_filter_engine(config: &AppConfig, data_dir: &Path) -> Result<Arc<dyn FilterEngine>, ContractError>
  ```
  Traits: `evaluate`, `transform_html(url, content_type, content_encoding, body)`, `reload_lists`, `update_lists_now`, `set_user_rules`, `set_cosmetic_enabled`, `stats`.
- **Zentrale App-Steuerung** (`crates/contracts/src/controller.rs`)
  `AppController` (implementiert von `app_runtime::RuntimeController`) — einzige API für Tray, Dashboard, CLI und IPC.
- **Systemproxy-Abstraktion** (`crates/contracts/src/winproxy.rs`)
  `SystemProxyManager` mit `WinInetProxyManager` (Produktion) und `InMemoryProxyManager` (Tests).

### Named-Pipe-Control-IPC (Chrome Native Messaging Option A)

- **Pipe-Name:** `\\.\pipe\NetShieldWin-Control` (`contracts::DEFAULT_CONTROL_PIPE_NAME`)
- **Absicherung:** `reject_remote_clients(true)` — kein offener TCP-Steuerport.
- **Framing über Named Pipe:** Zeilenbegrenztes UTF-8 JSON (`\n`), max. `MAX_IPC_FRAME_BYTES` (1 MiB).
- **Framing zwischen Chrome und Native Messaging Host:** Chrome-Standard (4-Byte Little-Endian Länge + UTF-8 JSON über `stdin`/`stdout`).
- **DTOs:** `contracts::ipc::{ControlRequest, ControlResponse, ControlCommand, ControlPayload}`.
  - Kommandos: `ping`, `get_status`, `start_protection`, `stop_protection`, `pause { duration_secs }`, `resume`, `quick_allow_domain`, `quick_block_domain`, `remove_domain_rules`, `add_bypass_domain`, `remove_bypass_domain`, `set_domain_cosmetic_disabled`, `get_domain_stats`, `recent_events`.

---

## 3. Verbindliche Worker-Ownership-Matrix (`/swarm`)

| Worker | Exklusive Dateien (DARF ändern) | DO NOT TOUCH (strikte Sperre) |
| :--- | :--- | :--- |
| **Worker 1** *(HTTPS/CA & Bypass)* | `crates/tls-ca/**` | Root-`Cargo.toml`, `crates/contracts/**`, `crates/win-sysproxy/**`, `crates/proxy-core/**`, `crates/filter-engine/**`, `crates/app-runtime/**`, `apps/**` |
| **Worker 2** *(Filter-Engine, Listen & Kosmetik)* | `crates/filter-engine/**` | Root-`Cargo.toml`, `crates/contracts/**`, `crates/win-sysproxy/**`, `crates/proxy-core/**`, `crates/tls-ca/**`, `crates/app-runtime/**`, `apps/**` |
| **Worker 3** *(Tauri v2 Tray & Dashboard-UI)* | `apps/desktop/**` (`src-tauri` per `exclude` isoliert) | Root-`Cargo.toml`, alle `crates/**`, `apps/cli-runner/**`, `apps/chrome-extension/**`, `apps/native-messaging-host/**` |
| **Worker 4** *(Tests, Security & Packaging)* | `crates/integration-tests/**`, `packaging/**` | Root-`Cargo.toml`, `crates/contracts/**`, `crates/tls-ca/**`, `crates/filter-engine/**`, `crates/proxy-core/**`, `crates/win-sysproxy/**`, `crates/app-runtime/**`, `apps/**` |
| **Worker 5** *(Chrome MV3 Extension & Host)* | `apps/chrome-extension/**`, `apps/native-messaging-host/**` (`native-messaging-host` per `exclude` isoliert) | Root-`Cargo.toml`, alle `crates/**`, `apps/desktop/**`, `apps/cli-runner/**` |

> **Regel gegen Konflikte:** Keine Änderungen an `Cargo.toml` im Root-Verzeichnis und keine Änderungen an `crates/contracts/**` ohne explizite Koordinator-Freigabe. Alle neuen Crates-Abhängigkeiten werden ausschließlich in der eigenen `Cargo.toml` eingetragen.

---

## 4. Verbindliche Sicherheits- & Produkt-Invarianten

1. **Strikt `127.0.0.1`:** Proxy darf niemals an `0.0.0.0` oder externe Interfaces binden; Self-Loop-Guard & Loopback-Peer-Check bleiben aktiv.
2. **Systemweiter Zertifikatsspeicher (`LocalMachine\ROOT`):**
   - `CaStoreScope::LocalMachineRoot` ist Standard (`requires_uac_for_store_ops = true`).
   - Nur das **öffentliche** Root-CA-Zertifikat wird per einmaligem UAC-Helper (`runas`) in `LocalMachine\ROOT` installiert/entfernt.
   - Der **private Schlüssel** verlässt den PC nie, liegt in `%LOCALAPPDATA%\NetShieldWin\ca\` (DPAPI Current-User + NTFS-ACL nur aktueller User-SID).
   - Proxy und UI laufen im Alltag **ohne Admin-Rechte**.
3. **Kosmetisches Filtern:** Standardmäßig **EIN** (`cosmetic_filtering_enabled: true`), global und pro Domain (`UserRuleKind::DisableCosmeticDomain`) umschaltbar, auf Bypass-Domains immer deaktiviert.
4. **5-stufiger Windows-Proxy-Schutz:**
   - Atomarer Vorab-Snapshot (`proxy-backup.json`)
   - RAII `ProxyGuard` (`Drop`)
   - Rust Panic-Hook (`install_process_cleanup_handlers`)
   - Win32 `SetConsoleCtrlHandler` (plus `WM_ENDSESSION` im Tray durch Worker 3)
   - Crash-Recovery beim Start (`recover_stale_backup`) + `scripts/emergency-proxy-reset.ps1/.bat`
5. **Test-Sicherheit:** Automatisierte Tests dürfen niemals die echte Windows-Registry oder `LocalMachine\ROOT` verändern! Immer `InMemoryProxyManager`, temporäre Ordner und eindeutige Pipe-Namen (`\\.\pipe\NetShieldWin-Test-<uuid>`) nutzen.

---

## 5. UI Design System (Homarr-Referenz)

Verbindliche visuelle Orientierung für **Worker 3 (Tauri-Dashboard)** und **Worker 5 (Chrome-Extension-Popup)**:
- **Referenz-Repository:** `https://github.com/homarr-labs/homarr` (Commit `1fbe84459829b78dd83b663463679b3bd83ee2c9`)
- **UI-Framework (Empfehlung für Worker 3):** **Mantine v8** (`@mantine/core`, `@mantine/charts` optional, `v8CssVariablesResolver`) mit React + TypeScript + Vite.
- **Extrahierte Design-Tokens (direkt aus `packages/ui/src/theme.ts` & `apps/nextjs/src/styles/color-scheme.scss`):**
  - **Primary Color:** `"red"` (Mantine Default, mit `autoContrast: true`; optional konfigurierbare Akzentfarbe im Stil von Homarrs `BoardMantineProvider`).
  - **Dark-Mode-Hintergrund:** `#242424` (eliminiert White-Flash bereits per CSS in `html`).
  - **Typografie:** `Inter, system-ui, -apple-system, sans-serif`; Monospace: `ui-monospace, 'Cascadia Code', 'Fira Code', monospace`.
  - **Headings:** `fontWeight: 600` (h1/h2 `700`), Größen: h1 `36px`, h2 `24px`, h3 `20px`, h4 `16px`, h5 `14px`, h6 `12px`.
  - **Radien:** `xs: 4px`, `sm: 4px`, `md: 8px`, `lg: 12px`, `xl: 16px`, `defaultRadius: "md"`.
  - **Spacing:** `xs: 10px`, `sm: 12px`, `md: 16px`, `lg: 20px`, `xl: 32px`.
  - **Komponenten-Defaults:**
    - `Card`: `withBorder: true`, `radius: "lg"` (`12px`) — modulares Kachel-/Widget-Grid wie bei Homarr.
    - `Paper`: `withBorder: true`, `radius: "md"` (`8px`).
    - `Button` & `ActionIcon`: `radius: "md"` (`8px`), `cursorType: "pointer"`.
    - `NavLink`: `borderRadius: 5px`.
    - `Tooltip`: `openDelay: 300`, `Menu`: `withArrow: true`.
    - `shadows`: dezent (`xs` `0 1px 2px rgba(0,0,0,0.04)` bis `xl` `0 8px 24px rgba(0,0,0,0.12)`).
  - **Motion:** `respectReducedMotion: true`.

---

## 6. Build- & Test-Befehle

```powershell
# Alle Workspace-Unit- und Integrationstests (ohne echte Registry-Änderungen)
cargo test --workspace

# CLI-Runner bauen
cargo build -p cli-runner

# CLI-Runner lokal testen (ohne Windows-Systemproxy zu ändern)
cargo run -p cli-runner -- --port 8888 --no-sysproxy

# Notfall-Reset-Skript prüfen (Trockenlauf)
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\emergency-proxy-reset.ps1 -WhatIf
```

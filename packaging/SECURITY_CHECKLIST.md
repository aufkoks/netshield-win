# NetShieldWin — Windows Security & Fail-Safe Audit Checklist

Dieses Dokument definiert die verbindlichen Sicherheits- und Ausfallsicherheits-Invarianten für NetShieldWin unter Windows sowie die zugehörigen Prüf- und Verifikationsschritte vor jedem Release.

---

## 1. Strikt lokale Bindung (`127.0.0.1`) & Loopback-Schutz

| # | Anforderung | Implementierung / Nachweis | Prüfschritt | Status |
| :--- | :--- | :--- | :--- | :---: |
| 1.1 | Proxy bindet **ausschließlich** an `127.0.0.1:<port>` (niemals `0.0.0.0`, LAN-IPs oder IPv6-Wildcard) | Typ-sicheres `LoopbackAddr` (`crates/contracts/src/net.rs`); `ProxyServer::start` (`crates/proxy-core/src/server.rs`) | `cargo test -p integration-tests --test security_and_ipc` (Static Source Scan + `LoopbackAddr`-Unit/Runtime-Tests) | [ ] |
| 1.2 | Eingehende TCP-Verbindungen werden zusätzlich auf Loopback-Peer geprüft | `if !peer_addr.ip().is_loopback()` in `crates/proxy-core/src/server.rs` | Code-Review + Test `loopback_enforcement_and_self_loop_rejected` | [ ] |
| 1.3 | Self-Loop-Schutz gegen Anfragen an den eigenen Proxy-Port | `HttpPipeline::is_self_loop` (`127.0.0.1`, `localhost`, `::1` auf `listen_port`) antwortet mit `400 Bad Request` | Test `loopback_enforcement_and_self_loop_rejected` (`m1_end_to_end.rs`) | [ ] |
| 1.4 | Keine offenen TCP-Steuerports für UI oder Browser-Extension | Steuerung erfolgt ausschließlich In-Process (Tauri) bzw. über lokale Windows Named Pipe | `netstat -ano` während Laufzeit zeigt ausschließlich `127.0.0.1:<proxy_port>` | [ ] |

---

## 2. Root-CA-Schlüsselschutz (DPAPI + NTFS-ACL)

| # | Anforderung | Implementierung / Nachweis | Prüfschritt | Status |
| :--- | :--- | :--- | :--- | :---: |
| 2.1 | Jede Installation generiert eine eindeutige lokale Root-CA (kein vorab ausgelieferter Schlüssel) | `crates/tls-ca` generiert Keypair lokal erst bei Initialisierung | Release-Artefakte in `dist/` enthalten keine `.key`/`.pfx`/`.pem` Dateien | [ ] |
| 2.2 | Privater CA-Schlüssel wird mit Windows DPAPI (`CRYPTPROTECT_LOCAL_MACHINE` **aus**, Current-User-Scope) verschlüsselt gespeichert | `%LOCALAPPDATA%\NetShieldWin\ca\` via Win32 `CryptProtectData` / `CryptUnprotectData` | Prüfen, dass gespeicherte Key-Datei kein Klartext-PEM (`-----BEGIN PRIVATE KEY-----`) enthält | [ ] |
| 2.3 | Strenge NTFS-ACL auf CA-Verzeichnis & Key-Datei | Vererbung deaktiviert (`PROTECTED_DACL_SECURITY_INFORMATION`), ausschließlich Vollzugriff für aktuelle Benutzer-SID | `icacls "%LOCALAPPDATA%\NetShieldWin\ca"` zeigt nur den aktuellen Benutzer (keine `Users`/`Everyone`-Einträge) | [ ] |
| 2.4 | Privater Schlüssel verlässt niemals den PC und wird niemals an elevated UAC-Prozesse übergeben | UAC-Helper erhält ausschließlich den Pfad zur **öffentlichen** Zertifikatsdatei (`.cer`/`.der`/`.pem`) | Code-Audit von `crates/tls-ca` UAC-Aufrufpfaden | [ ] |
| 2.5 | Leaf-Zertifikate nur im RAM (LRU-Cache), kurze Gültigkeit, strikte SAN-Bindung | Dynamische Leaf-Erstellung im Speicher ohne Festplatten-Persistenz | Unit-Tests in `crates/tls-ca` | [ ] |

---

## 3. Systemweiter Zertifikatsspeicher (`LocalMachine\ROOT`) & On-Demand UAC

| # | Anforderung | Implementierung / Nachweis | Prüfschritt | Status |
| :--- | :--- | :--- | :--- | :---: |
| 3.1 | Standard-Zielspeicher ist `LocalMachine\ROOT` (`CaStoreScope::LocalMachineRoot`) | `AppSettings::default()` (`crates/contracts/src/config.rs`), `requires_uac_for_store_ops == true` | Automatisiert geprüft in `security_and_ipc.rs` & `m1_end_to_end.rs` | [ ] |
| 3.2 | Installation/Deinstallation der CA erfolgt ausschließlich auf explizite Nutzeraktion per UAC (`runas`) | On-Demand Elevation nur bei `install_ca` / `uninstall_ca`; kein dauerhaft erhöhter Hintergrunddienst | Manueller Test: Standard-Start ohne UAC-Prompt; CA-Install zeigt genau einen UAC-Dialog | [ ] |
| 3.3 | Saubere Deinstallation entfernt das öffentliche Root-Zertifikat aus `LocalMachine\ROOT` | `uninstall_from_windows_store` + optionaler Hinweis/Prompt im NSIS-Uninstaller (`packaging/nsis/hooks.nsh`) | `certutil -store Root` zeigt nach Deinstallation keinen NetShieldWin-Eintrag mehr | [ ] |
| 3.4 | Automatisierte Tests verändern niemals `LocalMachine\ROOT` | Alle Tests nutzen temporäre Verzeichnisse und rufen keine echten Store-Mutationen auf | `cargo test --workspace` läuft ohne Admin-Rechte und ohne UAC-Dialog | [ ] |

---

## 4. Non-Admin-Alltagsbetrieb (Least Privilege)

| # | Anforderung | Implementierung / Nachweis | Prüfschritt | Status |
| :--- | :--- | :--- | :--- | :---: |
| 4.1 | Desktop-App (Tauri), Proxy-Core, CLI-Runner und Native-Messaging-Host laufen als Standardbenutzer (Medium Integrity) | Kein `requireAdministrator`-Manifest; Proxy nutzt `HKCU`, Daten liegen in `%LOCALAPPDATA%\NetShieldWin` | Start unter Standard-Windows-Konto ohne Admin-Token erfolgreich | [ ] |
| 4.2 | Chrome/Edge/Brave Native-Messaging-Host wird ausschließlich in `HKCU` registriert | `apps/native-messaging-host/register-native-host.ps1` schreibt nur `HKCU:\Software\...` | `-WhatIf`-Prüfung und Inspektion der Ziel-Registry-Pfade | [ ] |
| 4.3 | Notfall-Proxy-Reset funktioniert ohne Administratorrechte | `scripts/emergency-proxy-reset.ps1` nutzt ausschließlich `HKCU` + `InternetSetOptionW` | Ausführung als Standardbenutzer mit `-WhatIf` und im Realbetrieb | [ ] |

---

## 5. HTTPS-Bypass, Certificate Pinning & Kosmetisches Filtern

| # | Anforderung | Implementierung / Nachweis | Prüfschritt | Status |
| :--- | :--- | :--- | :--- | :---: |
| 5.1 | Sichere Standard-Bypass-Liste ab Werk aktiv | `default_bypass_entries()` umfasst Online-Banking (DE/Intl.), Payment (PayPal/Stripe/Klarna), Windows Update, Microsoft/Google Auth, Gaming & Anti-Cheat | Test in `security_and_ipc.rs` und `m2_full_pipeline.rs` | [ ] |
| 5.2 | Automatisches Pinning-Fallback bei wiederholten TLS-Client-Handshake-Fehlern | `BypassPolicy::record_pinning_failure` fügt Domain temporär/dauerhaft als `AutoPinningFallback` hinzu | Unit- & Integrationstest in `crates/tls-ca` / `m2_full_pipeline.rs` | [ ] |
| 5.3 | Bypass-Domains erhalten striktes TCP-Passthrough (kein MITM, keine HTML-Injektion) | `TlsDecision::Passthrough` leitet rohen TLS-Stream weiter; kosmetisches Filtern bleibt auf Bypass-Domains inaktiv | Verifikation in `m2_full_pipeline.rs` | [ ] |
| 5.4 | Kosmetisches Filtern standardmäßig aktiv, global & pro Domain deaktivierbar | `cosmetic_filtering_enabled: true`; `UserRuleKind::DisableCosmeticDomain`; korrekt aktualisiertes `Content-Length` und sauberes Handling von `Content-Encoding: gzip` | Verifikation in `m2_full_pipeline.rs` (Plain + Gzip + Disable-Check) | [ ] |

---

## 6. Named-Pipe-Control-IPC (Chrome Native Messaging)

| # | Anforderung | Implementierung / Nachweis | Prüfschritt | Status |
| :--- | :--- | :--- | :--- | :---: |
| 6.1 | Ausschließlich lokale Verbindungen erlaubt | `ServerOptions::new().reject_remote_clients(true)` sowohl für erste als auch alle Folge-Instanzen (`crates/app-runtime/src/ipc_server.rs`) | Static Source Audit in `security_and_ipc.rs` | [ ] |
| 6.2 | Begrenzte Frame-Größe gegen Memory-Exhaustion / DoS | `MAX_IPC_FRAME_BYTES` (1 MiB) erzwungen in `read_line_bounded` (Server) und im Native Messaging Host (`stdin`/`stdout`) | Test mit überlangem Frame / Multi-Client-Stresstest in `security_and_ipc.rs` | [ ] |
| 6.3 | Fehlerhafte / ungültige JSON-Nachrichten bringen Server nicht zum Absturz | Strukturierte `ControlResponse::err(...)` Antwort; Pipe-Server akzeptiert weitere Clients | Test in `security_and_ipc.rs` | [ ] |
| 6.4 | Chrome Native Messaging Manifest beschränkt `allowed_origins` auf die konkrete Extension-ID | Kein Wildcard-Origin in `com.netshield.win.json` | Prüfung von `register-native-host.ps1` | [ ] |

---

## 7. 5-stufiger Windows-Systemproxy-Ausfallschutz (Fail-Safe)

Keine Fehlersituation darf den Benutzer ohne Internetzugang zurücklassen:

| Stufe | Mechanismus | Implementierung | Verifikation | Status |
| :---: | :--- | :--- | :--- | :---: |
| **1** | Atomarer Vorab-Snapshot vor Aktivierung | `ProxyBackupStore::save_active` schreibt `.tmp` + `rename` nach `proxy-backup.json` (`crates/win-sysproxy/src/backup.rs`) | `proxy_guard_drop_restore_and_stale_crash_recovery` | [ ] |
| **2** | Deterministische Wiederherstellung via RAII `Drop` | `ProxyGuard::restore_now` & `Drop` (`crates/win-sysproxy/src/guard.rs`) + WinINet `InternetSetOptionW` Refresh | `proxy_guard_drop_restore_and_stale_crash_recovery` | [ ] |
| **3** | Rust-Panic-Hook | `install_process_cleanup_handlers()` stellt globalen Slot bei Panics sofort wieder her | Code-Review `crates/win-sysproxy/src/guard.rs` | [ ] |
| **4** | OS-Signale & Session-Ende | Win32 `SetConsoleCtrlHandler` (`CTRL_C`, `CTRL_CLOSE`, `CTRL_LOGOFF`, `CTRL_SHUTDOWN`) + `WM_ENDSESSION` / Tray-Exit in `apps/desktop` | Code-Review `win-sysproxy` & `apps/desktop` | [ ] |
| **5** | Crash-Recovery beim Neustart + Standalone-Notfallwerkzeuge | `recover_stale_backup` beim Start von `RuntimeController`, `scripts/emergency-proxy-reset.ps1/.bat` sowie NSIS-Uninstaller-Hook (`packaging/nsis/hooks.nsh`) | Stress-Test in `security_and_ipc.rs` + `-WhatIf`-Test für PowerShell-Skript | [ ] |

---

## 8. Release-, Signatur- & Verifikations-Gate

Vor Auslieferung eines Release-Pakets aus `dist/`:

- [ ] `cargo test --workspace` komplett grün (0 Fehler, keine echten Registry-/CA-Store-Änderungen).
- [ ] `apps/native-messaging-host` Tests (`cargo test`) und Release-Build grün.
- [ ] `apps/desktop` Frontend-Build (`npm run build`) und Tauri-Check (`cargo check` / `tauri build`) grün.
- [ ] `apps/chrome-extension` `manifest.json` valide, `node --check` für alle JS-Dateien grün.
- [ ] `packaging/build-release.ps1 -WhatIf` bzw. `-DryRun` fehlerfrei unter Windows PowerShell 5.1.
- [ ] `scripts/emergency-proxy-reset.ps1 -WhatIf` fehlerfrei unter Windows PowerShell 5.1.
- [ ] `dist/SHA256SUMS.txt` erzeugt und stichprobenartig gegen Binaries geprüft.
- [ ] Optional (Produktiv-Release): Authenticode-Code-Signing aller `.exe` / `.msi`-Installer zur Vermeidung von Windows-SmartScreen-Warnungen.

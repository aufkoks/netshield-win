# NetShieldWin — Chrome / Edge / Brave Erweiterung (Manifest V3)

Leichtgewichtige Browser-Fernbedienung für **NetShieldWin** im Homarr Dark Mode Design (`#242424` / `#2e2e2e` / `#fa5252`).

Die Erweiterung kommuniziert ausschließlich lokal per **Chrome Native Messaging** über `apps/native-messaging-host` mit der Windows Named Pipe `\\.\pipe\NetShieldWin-Control` (kein offener TCP-Port, keine Admin-Rechte nötig).

> **Feste deterministische Extension-ID:** `fkhmbdcapnjahcnmigkbljfconapjbeb`
> Durch den hinterlegten RSA-2048-Public-Key (`"key"`) in `manifest.json` erhält die lokal geladene Erweiterung in Chrome, Edge und Brave automatisch immer dieselbe ID — **kein manuelles ID-Kopieren erforderlich!**

## Funktionsumfang

- **Live-Badge am Erweiterungssymbol:** Zeigt die Anzahl blockierter Anfragen der aktuellen Domain (rot `#fa5252`), `PAU` (gelb) bei aktiver Pause, `AUS` bei deaktiviertem Schutz oder `OFF`, wenn NetShieldWin nicht läuft.
- **Globale Steuerung:** Schutz Ein/Aus sowie **5 Min pausieren / Fortsetzen**.
- **Domain-Kachel (Aktiver Tab):**
  - Automatische Erkennung der aktuellen Tab-Domain inkl. Blockiert-/Erlaubt-/Bypass-Zähler.
  - **Werbung auf dieser Seite erlauben** (`QuickAllowDomain` / `RemoveDomainRules`).
  - **HTTPS-Bypass für diese Domain** (`AddBypassDomain` / `RemoveBypassDomain`).
  - **Domain blockieren** (`QuickBlockDomain` / `RemoveDomainRules`).
  - **Kosmetisches Filtern auf dieser Seite** (`SetDomainCosmeticDisabled`).
  - Optionales **automatisches Tab-Neuladen** nach Regeländerungen.
- **Kompaktes Mini-Log:** Die letzten 8 Anfragen der aktuellen Domain mit Status-Tag (`Block`, `OK`, `Bypass`, `Pause`, `CSS`).
- **Twitch-Schutz (TTV-AB-Modul, auch ohne Desktop-App nutzbar):**
  - `twitch-hook.js` (`MAIN`-World) + `twitch-bridge.js` (`ISOLATED`-World) auf `https://*.twitch.tv/*`.
  - Erkennt SSAI-Werbemarker (`stitched-ad`, `amazon-adsystem`, `EXT-X-DATERANGE`, `preroll`/`midroll`) in `.m3u8`-Playlists (`fetch` & Player-`Worker`), fordert werbefreie Backup-Playlists über alternative `playerType`s (`embed` / `site` / `popout`) an und bereinigt Ad-Segmente ohne Purple Screen.
  - Verhindert Player-Verkleinerung und Anti-Adblock-Popups, blendet optionale Promo-Banner per CSS aus und erfasst blockierte Ads, gesparte Zeit & Achievement-Badges im Popup (inkl. Reset-Button).
  - Respektiert automatisch globale NetShieldWin-Pausen sowie eine `twitch.tv`-Whitelist-Regel.

---

## Schnellinstallation per Drag & Drop (ohne Admin-Rechte, ohne ID-Kopieren)

### 1. Native Messaging Host bauen & unter `HKCU` registrieren

```powershell
Set-Location .\apps\native-messaging-host
cargo build --release

# Registrierung für Chrome, Edge und Brave unter HKCU (nutzt automatisch die feste ID fkhmbdcapnjahcnmigkbljfconapjbeb)
powershell -NoProfile -ExecutionPolicy Bypass -File .\register-native-host.ps1
```

*(Alternativ in der NetShieldWin Desktop-App unter **Einstellungen → Browser-Erweiterung** per 1-Klick-Assistent registrieren.)*

Das Skript erstellt das Manifest `com.netshield.win.json` unter `%LOCALAPPDATA%\NetShieldWin\native-messaging\` und trägt die Registry-Pfade unter `HKCU:\Software\...\NativeMessagingHosts\com.netshield.win` ein. Für zukünftige Chrome-Web-Store-IDs kann der Standardwert jederzeit mit `-ExtensionId <ID>` überschrieben werden.

### 2. Erweiterung per Drag & Drop im Browser laden

1. Öffne im Browser die Erweiterungsseite:
   - **Google Chrome:** `chrome://extensions`
   - **Microsoft Edge:** `edge://extensions`
   - **Brave:** `brave://extensions`
2. Aktiviere oben rechts den **Entwicklermodus**.
3. Ziehe den Ordner `apps\chrome-extension` einfach **per Drag & Drop** in das Browser-Fenster *(oder klicke auf **Entpackte Erweiterung laden** und wähle `apps\chrome-extension`)*.
4. Fertig — die Erweiterung bekommt automatisch die feste ID `fkhmbdcapnjahcnmigkbljfconapjbeb` und verbindet sich sofort ohne weitere Konfiguration.

### 3. NetShieldWin starten & prüfen

1. Starte NetShieldWin (Desktop-App oder `cargo run -p cli-runner -- --port 8888 --no-sysproxy`).
2. Klicke in der Browser-Toolbar auf das **NetShieldWin-Symbol** — oben rechts erscheint **Verbunden**.
3. Ist NetShieldWin beendet, zeigt das Popup sauber **„NetShieldWin nicht gestartet“** statt abzustürzen.

---

## Vorschau (`-WhatIf`) & Deregistrierung

```powershell
Set-Location .\apps\native-messaging-host
powershell -NoProfile -ExecutionPolicy Bypass -File .\register-native-host.ps1 -WhatIf
powershell -NoProfile -ExecutionPolicy Bypass -File .\unregister-native-host.ps1 -WhatIf
powershell -NoProfile -ExecutionPolicy Bypass -File .\unregister-native-host.ps1
```

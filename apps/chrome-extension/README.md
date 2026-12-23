# Nopane Browser-Erweiterung

Fernbedienung für Nopane im Browser: Schutz pausieren, Werbung pro Seite erlauben, Seiten in Ruhe lassen oder sperren und die letzten Anfragen ansehen. Für Chrome, Edge, Brave, Opera, Vivaldi und Firefox ab Version 121 (Manifest V3).

Firefox braucht im Manifest `background.scripts`, Chromium warnt davor. Die App legt deshalb beim Einrichten eine angepasste Kopie für Firefox unter `%LOCALAPPDATA%\Nopane\data\firefox-extension` an.

Die Erweiterung spricht nur lokal mit der App: Browser ↔ `nopane-native-host.exe` (Native Messaging) ↔ Named Pipe `\\.\pipe\Nopane-Control`. Es gibt keinen offenen Port und keine Admin-Rechte.

## Einrichten

In Nopane **Einstellungen → Browser-Erweiterung → Einrichten** öffnen und den Browser wählen. Die App meldet sich unter `HKCU` beim Browser an, öffnet ihn samt Ordner und zeigt die restlichen Schritte.

Für die Entwicklung ohne App: `cargo build --release` und `register-native-host.ps1` in `apps/native-messaging-host`.

## Feste IDs

| Browser | ID | Herkunft |
|---|---|---|
| Chromium | `fkhmbdcapnjahcnmigkbljfconapjbeb` | `key` in `manifest.json` |
| Firefox | `erweiterung@nopane.local` | `browser_specific_settings.gecko.id` |

Beide stehen auch in `apps/desktop/src-tauri/src/browser_bridge.rs` und in `register-native-host.ps1`. Weicht eine davon ab, kann sich die Erweiterung nicht verbinden.

## Veröffentlichen

- **Firefox:** Dauerhaft installieren lässt sich nur eine von Mozilla signierte Erweiterung. Mit einem Entwicklerkonto bei addons.mozilla.org: `npx web-ext sign --channel unlisted` im Ordner `firefox-extension` (siehe oben) ausführen und die `.xpi` als `packaging/nopane-firefox.xpi` ablegen. `build-release.ps1` packt sie in den Installer, danach genügt Kunden ein Klick auf „Hinzufügen“.
- **Chrome Web Store:** Der Store vergibt eine eigene ID, wenn der Eintrag nicht mit dem Schlüssel dieses Manifests angelegt wird. Dann `CHROMIUM_EXTENSION_ID` anpassen. Erst mit einem Store-Eintrag kann die App die Erweiterung selbst vormerken (`HKCU\Software\Google\Chrome\Extensions\<ID>` mit `update_url`), Kunden müssen sie dann nur noch bestätigen.

## Texte

`_locales/{de,en,fr,es,pl,tr}/messages.json`. Die Sprache folgt dem Browser, sonst Englisch.

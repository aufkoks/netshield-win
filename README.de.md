<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/nopane-logo-dunkel.svg">
    <img src="assets/brand/nopane-logo-hell.svg" alt="nopane" height="80">
  </picture>
</p>

<p align="center"><b>Nopane – systemweiter Werbeblocker für Windows</b><br>
<a href="README.md">English</a> · Deutsch</p>

Nopane blockiert Werbung und Tracker auf dem ganzen PC, nicht nur in einem Browser. Spiele, Launcher, Chats und Banking bleiben unangetastet und laufen normal weiter.

<p align="center"><img src="docs/bilder/overview.webp" alt="Übersicht von Nopane" width="820"></p>

| Aktivität | Filterlisten |
|---|---|
| ![Aktivität](docs/bilder/activity.webp) | ![Filterlisten](docs/bilder/lists.webp) |
| **Einstellungen** | **Helles Design** |
| ![Einstellungen](docs/bilder/settings.webp) | ![Helles Design](docs/bilder/overview-light.webp) |

<sub>Die Bilder zeigen Beispieldaten.</sub>

## Was Nopane kann

- **Blockiert Werbung und Tracker** mit bekannten Filterlisten wie EasyList, uBlock Origin, AdGuard, HaGeZi und OISD. Eigene Listen und Regeln gehen auch.
- **Schließt die Lücken**, die blockierte Werbung auf Webseiten hinterlässt.
- **Lässt 121 Programme in Ruhe**, darunter Escape from Tarkov, BattlEye, Discord, Steam und den Twitch-Chat. Hakt ein anderes Programm, zeigen die Einstellungen, was blockiert wurde, und geben es mit einem Klick frei.
- **Zeigt, was passiert:** Live-Aktivität und die am meisten blockierten Firmen.
- **Spricht sechs Sprachen:** Deutsch, Englisch, Französisch, Spanisch, Polnisch und Türkisch.
- **Spart Leistung beim Zocken:** „Weniger Effekte“ schaltet Glas und Animationen ab.

## Installieren

1. Lade den Installer unter [Releases](https://github.com/aufkoks/netshield-win/releases/latest) herunter und starte ihn. Bis Nopane 0.2.0 veröffentlicht ist, liegt dort noch NetShieldWin 0.1.2, so hieß die App vorher.
2. Öffne Nopane und installiere das Zertifikat, wenn die App danach fragt. Windows verlangt dafür einmal Administratorrechte. Ohne Zertifikat kann Nopane verschlüsselte Webseiten nur nach Adresse filtern.
3. Wenn du willst: Richte unter **Einstellungen → Browser-Erweiterung** die Erweiterung ein.

**Du hattest NetShieldWin?** Der Installer von Nopane ersetzt es und behält Einstellungen, Autostart, Zertifikat und Browser-Verbindung.

**Kein Internet?** Nutze **Einstellungen → Kein Internet mehr?** oder starte `emergency-proxy-reset.bat` aus dem Ordner `scripts`.

## Browser-Erweiterung

<img src="docs/bilder/extension.webp" alt="Browser-Erweiterung von Nopane" width="260" align="right">

Damit pausierst du den Schutz oder erlaubst eine einzelne Seite direkt im Browser. Für Chrome, Edge, Firefox, Brave, Opera und Vivaldi. Blockiert wird auch ohne sie.

In Firefox musst du sie nach jedem Neustart neu hinzufügen, bis Mozilla sie signiert hat.

<br clear="right">

## So funktioniert es und das bleibt privat

Nopane filtert auf deinem eigenen PC (`127.0.0.1`), Windows leitet den Webverkehr dort durch. Entschlüsselt werden nur Browser, andere Programme werden höchstens nach Adresse gefiltert. Bekannte Banking-Seiten werden nie entschlüsselt.

- Das Zertifikat entsteht auf deinem PC. Den privaten Schlüssel verschlüsselt Windows, er verlässt den Computer nie.
- Nopane läuft ohne Administratorrechte. Nur das Installieren und Entfernen des Zertifikats braucht sie.
- Nach einem Absturz stellt Nopane beim nächsten Start deine alten Netzwerkeinstellungen wieder her.

Mehr dazu in [ARCHITECTURE.md](ARCHITECTURE.md) und der [Sicherheits-Checkliste](packaging/SECURITY_CHECKLIST.md).

## Selbst bauen

Du brauchst Windows mit Rust und Node.js.

```powershell
cargo test --workspace
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1
```

Die fertigen Dateien liegen in `dist`.

---

Nicht mit Microsoft verbunden. Alle Produktnamen gehören ihren Inhabern.

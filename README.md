<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/nopane-logo-dunkel.svg">
    <img src="assets/brand/nopane-logo-hell.svg" alt="nopane" height="80">
  </picture>
</p>

<p align="center"><b>Nopane – system-wide ad blocker for Windows</b><br>
English · <a href="README.de.md">Deutsch</a></p>

Nopane blocks ads and trackers for the whole PC, not just inside one browser. Games, launchers, chats and banking are left alone, so they keep working.

<p align="center"><img src="docs/bilder/overview.webp" alt="Nopane overview" width="820"></p>

| Activity | Filter lists |
|---|---|
| ![Activity](docs/bilder/activity.webp) | ![Filter lists](docs/bilder/lists.webp) |
| **Settings** | **Light theme** |
| ![Settings](docs/bilder/settings.webp) | ![Light theme](docs/bilder/overview-light.webp) |

<sub>Screenshots show sample data.</sub>

## What it does

- **Blocks ads and trackers** with well-known filter lists such as EasyList, uBlock Origin, AdGuard, HaGeZi and OISD. You can add your own lists and rules.
- **Closes the gaps** that blocked ads would leave on websites.
- **Leaves 121 programs alone**, including Escape from Tarkov, BattlEye, Discord, Steam and Twitch chat. If another program has trouble, Settings shows what was blocked and allows it with one click.
- **Shows what is happening:** live activity, and which companies were blocked most.
- **Speaks six languages:** English, German, French, Spanish, Polish and Turkish.
- **Saves power while gaming:** "Fewer effects" turns off glass and animations.

## Install

1. Download the installer from [Releases](https://github.com/aufkoks/netshield-win/releases/latest) and run it. Until Nopane 0.2.0 is released, you will find NetShieldWin 0.1.2 there, the previous name of this app.
2. Open Nopane and install the certificate when asked. Windows asks for administrator rights once. Without it, Nopane can only filter by address on encrypted websites.
3. Optional: set up the browser extension under **Settings → Browser extension**.

**Coming from NetShieldWin?** The Nopane installer replaces it and keeps your settings, autostart, certificate and browser connection.

**No internet?** Use **Settings → No internet?** or run `emergency-proxy-reset.bat` from the `scripts` folder.

## Browser extension

<img src="docs/bilder/extension.webp" alt="Nopane browser extension" width="260" align="right">

Pause protection or allow a single site right from the toolbar. For Chrome, Edge, Firefox, Brave, Opera and Vivaldi. Blocking also works without it.

In Firefox the extension has to be added again after every restart until Mozilla has signed it.

<br clear="right">

## How it works and what stays private

Nopane runs a small filter on your own PC (`127.0.0.1`) and Windows sends web traffic through it. Only browsers are decrypted, other programs are at most filtered by address. Known banking sites are never decrypted.

- The certificate is created on your PC. Its private key is encrypted by Windows and never leaves the computer.
- Nopane runs without administrator rights. Only installing or removing the certificate needs them.
- After a crash, Nopane restores your previous network settings at the next start.

More in [ARCHITECTURE.md](ARCHITECTURE.md) and the [security checklist](packaging/SECURITY_CHECKLIST.md) (German).

## Build it yourself

You need Windows with Rust and Node.js.

```powershell
cargo test --workspace
powershell -NoProfile -ExecutionPolicy Bypass -File .\packaging\build-release.ps1
```

The finished files are in `dist`.

---

Not affiliated with Microsoft. All product names belong to their owners.

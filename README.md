# Rookparcel

**A lightweight BitTorrent client for people who miss µTorrent 2.2.1.** Keep the familiar queue, file tree and detail tabs. Bring your existing downloads along from µTorrent or qBittorrent. Free for [noncommercial use](#license), with no ads.

**[Download Rookparcel](https://balls0fsteel.github.io/Rookparcel/download.html)** · [Microsoft Store](https://apps.microsoft.com/detail/9P2XGGT0T8D3) · [Install guide](https://balls0fsteel.github.io/Rookparcel/install.html) · [User guide](https://github.com/Balls0fSteel/Rookparcel/wiki) · [Release notes](docs/releases)

[![Rookparcel on Windows with the torrent queue, file progress and transfer statistics](site/img/screenshot-windows.png)](https://balls0fsteel.github.io/Rookparcel/utorrent-alternative.html)

**[English](https://balls0fsteel.github.io/Rookparcel/)** · [Deutsch](https://balls0fsteel.github.io/Rookparcel/de/) · [Español](https://balls0fsteel.github.io/Rookparcel/es/) · [Français](https://balls0fsteel.github.io/Rookparcel/fr/) · [Magyar](https://balls0fsteel.github.io/Rookparcel/hu/)

## What would you like to do?

- **[Compare clients](https://balls0fsteel.github.io/Rookparcel/guides.html).** See how Rookparcel compares with [qBittorrent](https://balls0fsteel.github.io/Rookparcel/rookparcel-vs-qbittorrent.html) and [Transmission](https://balls0fsteel.github.io/Rookparcel/rookparcel-vs-transmission.html) on a Linux server, or [tour the classic Windows interface](https://balls0fsteel.github.io/Rookparcel/utorrent-alternative.html).
- **Switch clients.** Import from [µTorrent](https://balls0fsteel.github.io/Rookparcel/migrate-from-utorrent.html) or [qBittorrent](https://balls0fsteel.github.io/Rookparcel/migrate-from-qbittorrent.html). Close the old client first. Rookparcel checks the files in place and keeps labels, priorities and statistics.
- **Manage [10,000+ torrents](https://balls0fsteel.github.io/Rookparcel/large-torrent-libraries.html).** Review a batch before adding it, organize torrents with labels and tags, and limit disk use during rechecks.
- **[Keep ping low while gaming](https://balls0fsteel.github.io/Rookparcel/gaming-low-ping.html).** Let Rookparcel slow transfers when your connection starts to queue packets and speed up again when it clears.
- **[Run a Raspberry Pi or NAS](https://balls0fsteel.github.io/Rookparcel/raspberry-pi-nas.html).** Control the daemon from a browser or a native desktop app. Connect Sonarr, Radarr or Prowlarr through the [qBittorrent API subset](docs/INTEGRATIONS.md).

### Five BitTorrent clients on Linux

With 10,000 idle torrents, **Rookparcel used 75.1 MiB after restart** and listed every torrent in 0.72 s. That’s about 90% less memory than qBittorrent, which added the library faster.

| Client | Add 10,000 | Restart and list all | Memory after restart | Download 1 GiB | CPU per GiB |
|---|---:|---:|---:|---:|---:|
| **Rookparcel 1.3.78** | 4.87 s | **0.72 s** | **75.1 MiB** | 9.79 s | 8.07 s |
| qBittorrent 5.3.2 | **3.14 s** | 2.13 s | 724.4 MiB | 10.01 s | **4.14 s** |
| Transmission 4.1.5 | 12.38 s | 2.93 s | 328.5 MiB | 48.52 s | 6.47 s |
| Deluge 2.2.0 | 522.88 s | 8.12 s | 701.6 MiB | 9.29 s | 6.36 s |
| rTorrent 0.16.33 | 40.48 s | 2.23 s | 1,426.3 MiB | **6.53 s** | 4.92 s |

Medians of three library runs and five downloads per daemon on 2 January 2027. One seed in London served the same file to each client in Amsterdam. Download times include connection setup. Rookparcel and qBittorrent finished within one 250 ms polling interval of each other. qBittorrent used about half the CPU time on this Xeon without SHA-NI. [Charts and test conditions](https://balls0fsteel.github.io/Rookparcel/benchmarks.html#current) · [Raw data and reproduction steps](docs/BENCHMARKS.md)

<details>
<summary>Deutsch · Español · Français · Magyar</summary>

**[Deutsch](https://balls0fsteel.github.io/Rookparcel/de/benchmarks.html)** — Im Linux-Test mit 10.000 Torrents zeigte Rookparcel nach dem Neustart die Liste in 0,72 s an und belegte 75,1 MiB. qBittorrent brauchte 2,13 s und 724,4 MiB, fügte die Torrents aber schneller hinzu und benötigte beim Download etwa halb so viel CPU-Zeit.

**[Español](https://balls0fsteel.github.io/Rookparcel/es/benchmarks.html)** — Tras reiniciar en Linux, Rookparcel mostró los 10.000 torrents en 0,72 s y usó 75,1 MiB. qBittorrent tardó 2,13 s y usó 724,4 MiB, pero añadió los torrents más rápido y consumió aproximadamente la mitad de tiempo de CPU durante la descarga.

**[Français](https://balls0fsteel.github.io/Rookparcel/fr/benchmarks.html)** — Après redémarrage sous Linux, Rookparcel a affiché les 10 000 torrents en 0,72 s et utilisé 75,1 Mio, contre 2,13 s et 724,4 Mio pour qBittorrent. Ce dernier a ajouté les torrents plus vite et utilisé environ deux fois moins de temps processeur pendant le téléchargement.

**[Magyar](https://balls0fsteel.github.io/Rookparcel/hu/benchmarks.html)** — A linuxos tesztben újraindítás után a Rookparcel 0,72 s alatt listázta mind a 10 000 torrentet, és 75,1 MiB memóriát használt. A qBittorrentnek ehhez 2,13 s és 724,4 MiB kellett, de gyorsabban adta hozzá a torrenteket, és letöltéskor körülbelül feleannyi processzoridőt használt.

</details>

> [!NOTE]
> **Rookparcel 1.3.78 is the latest stable release.** Most testing so far has been by the author. The Windows downloads on GitHub are unsigned. The Mac app is ad-hoc signed and has no Apple notarization. [Check private tracker rules](#will-the-client-get-me-banned-on-a-private-tracker) before importing.

## Programs

| Program | Platforms | What it is |
|---|---|---|
| `rookparcel` | Windows | The native Win32 GUI, the first and main one: µTorrent 2.2.1's main window, Preferences, dialogs, RSS and the scheduler. It can serve the Web UI itself (Preferences > Web UI). |
| `rookparcel-gtk` | Linux, BSD | The GTK 4 GUI (GTK 4.12 or newer), with the same windows, tray, file associations and autostart. |
| `Rookparcel.app` | macOS 26+ | The native AppKit GUI, one universal app for Apple silicon and Intel, with the Mac's menu bar and ⌘ shortcuts ([docs/MACOS_GUI.md](docs/MACOS_GUI.md)). |
| `rookparcel-nox` | all | The headless daemon, with its own Web UI and a qBittorrent-compatible API that Sonarr, Radarr and Prowlarr use as a download client. Also as a Docker image. |

Every GUI can also drive a `rookparcel-nox` on another machine (File > Connect to Remote...).

## Features

- **Engine:** our own Rust port of [libtorrent-rasterbar](https://github.com/arvidn/libtorrent) 2.0.11. libtorrent's code is the reference; nothing is linked. TCP and uTP, HTTP, HTTPS and UDP trackers, magnet links, DHT, peer exchange, local peer discovery, encryption, web seeds, proxies, UPnP / NAT-PMP, IP filters (also kept current from a web address), BitTorrent v2 and hybrid torrents.
- **Torrents and files:** the Files tab as a folder tree with piece bars, a file filter when adding, download order for previewing a video, `.!ut` names for unfinished files, files left out by name, labels and tags, sortable lists and tabs, and columns you can drag into your own order in the torrent list and the Files tab.
- **Peers:** each peer's country as a flag.
- **Finding torrents:** a search box for the torrent list, RSS with a downloader, and torrent search through your own Prowlarr or Jackett (Torznab). There are no search plugins or scrapers of our own, and on Windows the search helper downloads Jackett for you ([guide](docs/SEARCH_ON_WINDOWS.md)).
- **Your setup:** profiles (`--profile work`, File > Profiles) for several independent copies side by side, and portable mode on every platform. Also 35 built-in languages and 58 downloadable ones, a dark mode, nine Web UI themes plus your own CSS, and importers for µTorrent and qBittorrent torrents.
- **Staying out of the way:** a mode that keeps your ping low while downloading, and smart disk I/O, both on the Gaming page. Checks continue where they stopped, and a torrent whose drive is gone keeps its pieces and starts again when the drive is back.
- **Safety:** all transfers are held if a proxy or network binding would be lost. A PIN lock hides the windows in the tray, and the Web UI can use HTTPS.
- **Extras:** a transfer cap that stops at a monthly or rolling data allowance (from 1.3.47), Help > Statistics with all-time totals, Run Program on torrent events, the scheduler, Auto Shutdown, and trackers added to new downloads.

### New in 1.3.78

[Add several torrents at once](docs/wiki/Adding-torrents.md#adding-several-torrents). Pick a folder and label for the group, then edit individual torrents before confirming. This works on Windows, macOS, Linux, FreeBSD and the Web UI.

[Delete Data and Move Storage](docs/wiki/Managing-torrents.md#removing-torrents) check files before removing them. Delete Data keeps changed or unverified files and logs why. Automatic moves and watch folders also protect changed `.torrent` files.

**Remote users should update the desktop app and `rookparcel-nox` together.** Version 1.3.78 uses remote protocol 32.

For what changed release by release, see the [News](https://balls0fsteel.github.io/Rookparcel/news.html) page.

## Download

Download [Rookparcel 1.3.78](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.78) or browse [all releases](https://github.com/Balls0fSteel/Rookparcel/releases). Unpack an archive and run the program, or use the Windows installer. Each release has `SHA256SUMS` and notes with the first-run steps for each platform.

| Platform | File | What is inside |
|---|---|---|
| Windows 10 / 11, x64 or Arm64 | `rookparcel-<version>-windows-<arch>.zip` (`x64`, `arm64`) | `rookparcel.exe` (the GUI) and `rookparcel-nox.exe` (the daemon); statically linked, no runtime needed |
| Windows 10 / 11, x64 or Arm64, installer | `rookparcel-<version>-windows-<arch>-setup.exe` | the same two programs, installed for you (no administrator rights) or for all users, with a Start menu entry, an optional desktop shortcut, `.torrent` / `magnet:` associations and an uninstaller ([packaging/windows](packaging/windows/README.md)) |
| Linux desktop, x86_64 or aarch64 | `Rookparcel-<version>-<arch>.AppImage` | the GTK 4 GUI with its libraries bundled (glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36) |
| Linux desktop, Flatpak | `Rookparcel-<version>-<arch>.flatpak` | the GTK 4 GUI on the GNOME 51 runtime from Flathub |
| Linux, plain binaries | `rookparcel-<version>-linux-<arch>.tar.gz` | `rookparcel-gtk`, `rookparcel-nox`, the desktop entry and the systemd units; they use the system's GTK 4.12+ and OpenSSL 3 |
| Linux server, headless | `rookparcel-nox-<version>-<arch>.AppImage` | `rookparcel-nox` with OpenSSL bundled |
| Linux server, any distribution | `rookparcel-nox-static-<version>-linux-<arch>.tar.gz` | `rookparcel-nox` as one static executable (musl and OpenSSL linked in), which needs nothing from the system; from 1.3.43 ([packaging/nox-static](packaging/nox-static/README.md)) |
| Docker, amd64 or arm64 | `ghcr.io/balls0fsteel/rookparcel-nox:<version>` | `rookparcel-nox` in a container image, for Sonarr, Radarr and Prowlarr setups ([wiki: Docker](https://github.com/Balls0fSteel/Rookparcel/wiki/Docker)) |
| macOS, Apple silicon or Intel | `Rookparcel-<version>-macos.dmg` | `Rookparcel.app` (macOS 26 Tahoe or newer). It is ad-hoc signed, so macOS has to be told to open it the first time: `How to open Rookparcel.html` in the disk image has the steps |
| macOS, headless | `rookparcel-nox-<version>-macos-<arch>.tar.gz` | `rookparcel-nox` for Apple silicon and Intel |

On Windows, Rookparcel is also in the [Microsoft Store](https://apps.microsoft.com/detail/9P2XGGT0T8D3): the GUI for x64 PCs, signed by the Store and updated by Windows, a version behind at times while Microsoft reviews a new one.

**WinGet** runs the Windows installer. SmartScreen may ask for confirmation. New releases can take a few days to appear in the catalog.

```powershell
winget install --id DukeCorp1996.Rookparcel -e --source winget
```

To update, quit Rookparcel and run `winget upgrade --id DukeCorp1996.Rookparcel -e --source winget`.

With Scoop: `scoop bucket add rookparcel https://github.com/Balls0fSteel/scoop-rookparcel`, then `scoop install rookparcel/rookparcel` (the zip; [packaging/scoop](packaging/scoop/README.md)).

The release files are not code-signed, so Windows SmartScreen and macOS Gatekeeper warn the first time; the [install guide](https://balls0fsteel.github.io/Rookparcel/install.html) walks through each system. How the files are made: [docs/RELEASING.md](docs/RELEASING.md).

### Updates

The desktop apps outside the Microsoft Store check the website's list of releases 10 seconds after they start and every 12 hours, and ask once when a newer version is out. A Rookparcel installed by the Windows setup can download the new setup (checked against `SHA256SUMS`), install over itself and start again. A portable copy, the GTK GUI and the Mac app open the release page instead. The installer downloads only after you agree. `rookparcel-nox` prints a line and shows a link in its Web UI.

To turn the check off, use Preferences > General > Privacy, or `--no-update-check` for `rookparcel-nox`. The Flatpak leaves updating to Flathub.

## Will the client get me banned on a private tracker?

Only use Rookparcel where the tracker explicitly allows it. Passing interoperability tests does not imply tracker approval. Rookparcel uses its own identity and never impersonates another client.

| What | Value |
|---|---|
| Peer ID | `-RP1017-` and 12 random characters, new at every start. `RP` is Rookparcel's client code. The four digits are not the version: they are a counter that goes up only when the engine's behaviour on the wire changes. Before the rename to Rookparcel it was `-PA…` (PaTorrent). |
| User-Agent (trackers, web seeds) | `Rookparcel/<version>`, for example `Rookparcel/1.3.78` |
| Client name in the peer handshake (BEP 10 `v`) | `Rookparcel <version>` |
| DHT messages (BEP 5 `v`) | `RP` and the peer ID's counter as two bytes (1017 is `03 F9`) |

Rookparcel never pretends to be another client. If you run a tracker and want to allow it, these are the values to match.

## Security and development

We test transfers with other clients, fuzz parsers and review the code for security issues. See the [security policy](SECURITY.md) to report a vulnerability privately.

The project makes extensive use of large language models for development, including the Rust port of libtorrent and security reviews. The [porting notes](docs/PORTING.md) describe the work and remaining differences.

Rookparcel was called PaTorrent until 1.2.1. On first launch it picks up an existing PaTorrent installation’s settings and torrents. Our long-term goal is a responsive interface with 100,000 torrents on a modest PC.

## How can I help?

Thank you for trying Rookparcel. Reports from real setups help us find problems our tests miss.

- [Report a bug](https://github.com/Balls0fSteel/Rookparcel/issues) with your version, operating system and steps to reproduce it. Remove personal data and tracker passkeys first.
- Ask your tracker to review Rookparcel’s [client identifiers](#will-the-client-get-me-banned-on-a-private-tracker).
- Help [maintain a Flathub listing](docs/FLATHUB.md), provide access to a Mac for testing or get in touch about [commercial seedbox hosting](#license).

## Donation

If you’d like to help cover development and testing costs, please give only if you can comfortably afford it.

[Donate with PayPal](https://www.paypal.com/ncp/payment/2UDQNM8TGRUA4) or [sponsor on GitHub](https://github.com/sponsors/Balls0fSteel). You can also find both options on the [donation page](https://balls0fsteel.github.io/Rookparcel/donate.html), available from **Help > Donate** or **Donate** in the Web UI.

## Building

Requires Rust 1.85+. On Windows you also need the MSVC build tools (Visual Studio 2022+ "Desktop development with C++"). No other dependencies.

```bash
git clone --recurse-submodules https://github.com/Balls0fSteel/Rookparcel.git
cargo build --release
```

The libtorrent submodule is reference material only and is not needed to build. The GTK GUI needs `libgtk-4-dev` (GTK 4.12 or newer) on Linux.

On Windows, scripts in the repository root do the same with a double-click. From a prompt, type `.\1_build.bat`: cmd does not run a name that starts with a digit without the `.\`.

| Script | What it does |
|---|---|
| `1_build.bat` | Release build of everything, copied into `dist\` (`1_build.bat debug` for a debug build) |
| `2_run.bat` | Starts `dist\rookparcel.exe` (building first if needed); arguments are passed on |
| `3_build_and_setup.bat` | Release build, then makes the installer and runs it, upgrading the Rookparcel installed on this PC to this code (`/S` for a silent one). Needs NSIS 3 (`makensis`); the setup stays in `dist\` |
| `4_run_demo.bat` | Starts the window on the simulated engine with 2,000 fake torrents (`4_run_demo.bat 10000` for more) |
| `5_fuzz.bat` | Runs a fuzz target (`5_fuzz.bat <target> [seconds]`; nightly Rust, cargo-fuzz and Visual Studio's AddressSanitizer) |

### Useful command lines

- `rookparcel --demo 10000`: the Windows GUI on 10,000 simulated torrents.
- `rookparcel --remote` or `rookparcel-gtk --remote`: drive a `rookparcel-nox` elsewhere.
- `rookparcel-nox add file.torrent --save DIR [--seed]`: download a torrent.
- `rookparcel-nox run --webui 8080 --webui-pass PASS`: resume the saved torrents with the Web UI and the qBittorrent-compatible API. Add `--webui-https` for a self-signed certificate, or `--webui-cert` / `--webui-key` for yours. Running it as a service: [docs/DAEMON.md](docs/DAEMON.md).
- `lt-swarm`: benchmarks (`loopback`, `load --count 10000`, `scale --torrents 100000`, `gen --out corpus` then `parse corpus`) and interop tests against qBittorrent, Transmission and Deluge (`lt-swarm interop`; setup: PLAN.md Q10).

### Where settings live

| Program | Settings and torrents |
|---|---|
| Windows installer or ZIP | `%APPDATA%\Rookparcel`; an empty `rookparcel.ini` beside the exe keeps them in that folder instead (portable mode) |
| Microsoft Store | If the Store edition created the profile first, its private files are under `%LOCALAPPDATA%\Packages\…\LocalCache\Roaming\Rookparcel`. If the installer ran first, both editions may see existing files. Back up before switching editions or uninstalling the Store app, which removes its private folder. |
| GTK GUI | settings in `~/.config/rookparcel/gtk`, torrents in `~/.local/share/rookparcel/gtk` |
| Mac app | `~/Library/Application Support/Rookparcel/mac` (the first start takes over the earlier GTK bundle's `gtk` folder) |

### Further reading

[PLAN.md](PLAN.md) (status and plans), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/PORTING.md](docs/PORTING.md) (the libtorrent port), [docs/WEBUI.md](docs/WEBUI.md), [docs/INTEGRATIONS.md](docs/INTEGRATIONS.md) (Sonarr, Radarr, Prowlarr, Jackett), [docs/MACOS_GUI.md](docs/MACOS_GUI.md).

## License

Copyright 2026 DukeCorp1996 (<https://dukecorp1996.x35.in/>).

Rookparcel is free for **noncommercial** use under the [PolyForm Noncommercial License 1.0.0](LICENSE.md): personal use, study, hobby projects, and use by charities, schools, research and public institutions. You may share and modify it on the same terms. Commercial use needs separate permission from DukeCorp1996. This makes Rookparcel source-available rather than open source in the OSI sense.

Code ported from libtorrent remains available under libtorrent's BSD-3-Clause license as well (see below).

## Third-party code and affiliation

Rookparcel is an independent project. It is not affiliated with, endorsed by or sponsored by any of the projects below or their authors.

- **libtorrent-rasterbar** (Arvid Norberg and contributors). The engine is a port of libtorrent 2.0.11, so it is a derivative work and that code stays under libtorrent's BSD-3-Clause license. Every ported source file names its origin and carries libtorrent's copyright notice. [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) has the full license texts (libtorrent and the code bundled with it: puff, ed25519, SHA-1, SHA-256). It ships with every binary distribution next to LICENSE.md, and `rookparcel-nox --license` prints both. As BSD-3-Clause requires, the names of libtorrent and its authors are not used to endorse or promote Rookparcel.
- **qBittorrent.** Rookparcel contains no qBittorrent code, artwork or Web UI. The `nox` Web API follows qBittorrent's published WebAPI documentation so that existing tools can talk to it; it does not copy qBittorrent's (GPL) source, and its small Web UI page is our own. The name appears only to describe compatibility, interop tests and peer-client identification.
- **µTorrent / BitTorrent, Inc.** Rookparcel recreates the µTorrent 2.2.1 look and behaviour but uses none of their code, artwork or trademarks.
- **OrbTorrent's "Fake Download Check".** Thanks to Sanjevi Rau ([github.com/sanjevirau](https://github.com/sanjevirau)), whose "Fake Download Check" extension for OrbTorrent gave us the idea for Rookparcel's check for fake downloads. Ours is our own implementation, written from the extension's public description; it is not a port of its code and contains none of it.

Other product names are trademarks of their owners and are used only to identify those products.

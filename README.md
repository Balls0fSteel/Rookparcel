# Rookparcel

## Short hand-written note by author

Thank you for your interest in the project! You can see our project goals below and you can find benchmarks on the Github pages website. Please, help the project out by testing, making issue reports on our tracker, and getting it whitelisted on trackers.

## Will the client get me banned on a private tracker?

Before the very first public release the client has been thoroughly tested. It passes all interop tests (transfer to/from other clients) and regular tests. I've been using it since the first binary and had no issues whatsoever. But, for safety, we do use our own peerID.

What Rookparcel tells trackers and other peers about itself:

| What | Value |
|---|---|
| Peer ID | `-RP1017-` and 12 random characters, new at every start. `RP` is Rookparcel's client code. The four digits are not the version: they are a counter that goes up only when the engine's behaviour on the wire changes. Before the rename to Rookparcel it was `-PA…` (PaTorrent). |
| User-Agent (trackers, web seeds) | `Rookparcel/<version>`, for example `Rookparcel/1.2.105` |
| Client name in the peer handshake (BEP 10 `v`) | `Rookparcel <version>` |
| DHT messages (BEP 5 `v`) | `RP` and the peer ID's counter as two bytes (1016 is `03 F8`) |

Rookparcel never pretends to be another client. If you run a tracker and want to allow it, these are the values to match.

## Is it safe to use?

Security is utmost importance for us. It has been designed with security in mind, but we also run proactive scans on the codebase as well. Still, if you have attack Claude access for example, feel free to comb through our code (please) and contact me on the security email address. I will be sure to fix any issues ASAP.

## Was it written by LLMs?

They heavily helped out, yes. Several LLM models were used to ensure speed and security. Porting an entire libtorrent engine and several other functionality is no simple task.

## How can I help?

- Test, test, test! If you encounter any issues, please open a ticket and include all the details, reproduction tests.
- Want Rookparcel on Flathub? The Flatpak exists, but someone else has to submit and look after it there: [docs/FLATHUB.md](docs/FLATHUB.md).
- If you are a company who rents out Apple machines (such as Mac Mini), please contact me. I'd love to have a remote Mac for testing.
- If you are a seedbox company - just contact me. Our license do not allow just stealing the code or hosting Rookparcel, but I'm more than willing to allow this. It's our goal to make it the best client out there. Just contact me, we will work something out. Even a tiny percentage, or a donation if there is enough users - anything works. Just to keep the project alive and help pay us the bills.

## Donation

Please donate - if you can. Your support means the world to us, but only give if you are comfortably able to do so. Your own financial well-being always comes first. Tokens are expensive. I have other projects too (published and work in progress), your support will be put to good use I assure you.

[Donate with PayPal](https://www.paypal.com/ncp/payment/2UDQNM8TGRUA4) or [sponsor on GitHub](https://github.com/sponsors/Balls0fSteel). You can also find both options on the [donation page](https://balls0fsteel.github.io/Rookparcel/donate.html), available from **Help > Donate** or **Donate** in the Web UI.

> [!NOTE]
> **Rookparcel 1.3.60 is the latest stable release.** It has been used mostly by its author so far, and nothing is code-signed. Do not use it on private trackers yet: its client ID is not whitelisted anywhere.
>
> Feedback and [bug reports](https://github.com/Balls0fSteel/Rookparcel/issues) are welcome.

## What Rookparcel is

**Rookparcel** is a lean BitTorrent client in the spirit of µTorrent 2.2.1: tiny, fast, native, and comfortable with thousands of torrents. Until 1.2.1 it was called PaTorrent; Rookparcel takes over a PaTorrent installation's settings and torrents at its first start.

- **Website:** <https://balls0fsteel.github.io/Rookparcel/>, with downloads, an [install guide](https://balls0fsteel.github.io/Rookparcel/install.html) for each system, the [News](https://balls0fsteel.github.io/Rookparcel/news.html) page and an FAQ.
- **User guide:** the [wiki](https://github.com/Balls0fSteel/Rookparcel/wiki), with screenshots: installing, managing torrents, every Preferences page, ports and VPNs, the Web UI, `rookparcel-nox`, Sonarr/Radarr, search, RSS and troubleshooting. Its source is [docs/wiki](docs/wiki).
- **Release notes:** [docs/releases](docs/releases).

**Goals:**

- single self-contained executables
- minimal dependencies
- low RAM and CPU use
- 100,000 torrents on a modest PC, with an instant UI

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

### New in 1.3.60

- **Languages.** English and 34 other languages work offline. Another 58 bring the total to 93. Under **Preferences > General > User interface**, a language marked **(download)** comes from the project’s GitHub repository when selected or when it matches the system language. Rookparcel saves the file with your settings. Restart the desktop app to use it. The Web UI served by `rookparcel-nox` switches automatically.
- **[Backups](docs/wiki/Backing-up-and-moving-Rookparcel.md).** Use **File > Export/Import** to move a desktop profile’s settings and torrent list between computers, operating systems or Windows editions. Copy the downloaded files separately. Passwords and keys are excluded by default. If you include them, anyone who has the ZIP file can read them.
- **[Keyboard and screen reader access](docs/wiki/Keyboard-shortcuts.md).** The desktop apps and Web UI expose the scheduler’s day, hour and mode to screen readers. Use the arrow keys to move and Space to change the mode. Desktop charts have text summaries. Windows and macOS also gain more menu icons.

For what changed release by release, see the [News](https://balls0fsteel.github.io/Rookparcel/news.html) page.

## Download

Release builds are on the [Releases page](https://github.com/Balls0fSteel/Rookparcel/releases); the newest is [1.3.60](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.60). The archives need no installation: unpack and run. Windows also has an installer. Each release has `SHA256SUMS` and notes with the first-run steps for each platform.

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

On Windows, Rookparcel is also in the [Microsoft Store](https://apps.microsoft.com/detail/9P2XGGT0T8D3): the GUI for x64 PCs, signed by the Store and updated by Windows, a version behind at times while Microsoft reviews a new one. With Scoop: `scoop bucket add rookparcel https://github.com/Balls0fSteel/scoop-rookparcel`, then `scoop install rookparcel/rookparcel` (the zip; [packaging/scoop](packaging/scoop/README.md)).

The release files are not code-signed, so Windows SmartScreen and macOS Gatekeeper warn the first time; the [install guide](https://balls0fsteel.github.io/Rookparcel/install.html) walks through each system. How the files are made: [docs/RELEASING.md](docs/RELEASING.md).

### Updates

The desktop apps outside the Microsoft Store check the website's list of releases 10 seconds after they start and every 12 hours, and ask once when a newer version is out. A Rookparcel installed by the Windows setup can download the new setup (checked against `SHA256SUMS`), install over itself and start again. A portable copy, the GTK GUI and the Mac app open the release page instead. The installer downloads only after you agree. `rookparcel-nox` prints a line and shows a link in its Web UI.

To turn the check off, use Preferences > General > Privacy, or `--no-update-check` for `rookparcel-nox`. The Flatpak leaves updating to Flathub.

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

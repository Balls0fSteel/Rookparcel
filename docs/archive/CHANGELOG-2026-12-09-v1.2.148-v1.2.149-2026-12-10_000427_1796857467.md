# Changelog archive: 1.2.148-1.2.149

Moved verbatim from the root `CHANGELOG.md` on 2026-12-10_000427_1796857467.

## 2026-12-09_120244_1796814164: 1.2.149 (branch `claude/macos-liquid-glass-702414`), the Mac app in the system look (D95)

- **Researched** Apple's guidance (HIG, "Adopting Liquid Glass", WWDC25 310/219/356, WWDC26 289,
  the macOS 26 and 27 release notes) and audited `crates/cocoa`: findings, sources and the
  change list in [docs/work/macos-liquid-glass.md](docs/work/macos-liquid-glass.md).
- **The release linked the macOS 15 SDK** (`macos-15`, Xcode 16.4), so the published app got no
  Liquid Glass at all. The release and CI Mac jobs now run on `macos-26` (Xcode 26.6); the
  release stops if the SDK is older than 26. The deployment target stays macOS 11.
- **The main window:** full-size content (the sidebar is a full-height floating glass pane on 26,
  the list scrolls under the toolbar), a tracking separator so the buttons sit over the
  content, the system's search item (`NSSearchToolbarItem`; ⌘F opens it when it has folded into
  a button), system-height sidebar rows. **Preferences:** a full-height sidebar. Every API used
  is macOS 11 or older, so 11-15 get their own (Big Sur-style) layout.
- **`macos-look.yml`** (run by hand): pictures of the app on a chosen runner (`macos-15`,
  `macos-15-intel`, `macos-26`), built with the 26 SDK.
- **Validation:** NoMac (macOS 26.6.2, $0.20): before and after in light and dark, Preferences,
  ⌘F into the folded search. macOS 27.2 here in the background: it runs; the app's own snapshots
  cannot draw glass (blank sidebar, also on 26 where the screen shows it right). macOS 15
  (Sequoia, still supported by Apple) not run: no cloud Mac here offers it; `macos-look.yml`
  on `macos-15` once on GitHub. Open for the owner: the list's row height and the status bar's
  place.

## 2026-12-09_115319_1796813599: 1.2.148, the Port column checked; nextest; a Windows snapshot

- **Rebased:** the Port column was built on a main that lacked the released 1.2.146 and 1.2.147,
  so it ships as 1.2.148 (D94 stays; the 1.2.137-1.2.138 archive move was already on main).
- **Strings:** Gemini and Codex reviewed the two new strings in the 34 tables; hr
  („Priključak”) and sr („Порт“) fixed. Hebrew's פתחה against פורט is left to a native speaker
  (BACKLOG).
- **Seen:** Win32 at 100, 150 and 200 % in the light theme, column on and off (Hetzner Windows
  Server 2025; `LogPixels` and a restart, as the 1024x768 screen caps the live override at
  125 %); the Mac at 2x on a NoMac Mac: column, both toggles, sort, the ini, the Accessibility
  tree. The wiki's `tab-peers.png` retaken.
- **cargo nextest:** `.config/nextest.toml` runs the UPnP tests one at a time (their fake router
  answers on the network and `IGD_LOCK` only works inside one process). The workspace on the Mac
  in 56 s against 155 s for `cargo test`; Win32's 217 under nextest in the desktop session on a CX33 at
  100 % (at 200 % on the server's 1024x768 screen six window-size tests fail: windows larger
  than the screen).
- **Windows snapshot:** `tools/hetzner-windows/make-windows-image.ps1` turns a fresh cx23 server
  into the `winlab-image` snapshot (VS Build Tools, Rust, Git; no token left on it);
  `new-from-snapshot.ps1` starts any type from it, grows C: and arms the deadline. The launcher's
  known_hosts paths no longer carry a Windows backslash on macOS.

## 2026-12-09_094909_1796806149: 1.2.148, the Peers tab's Port column (issue #18, D94)

- **Issue #18** (Nemo-qB): each peer's port now has a column of its own after the IP column,
  on by default, sortable by number (web seeds last). **Show Port Column** in the Peers tab's
  menu and View ▾ turns it off and puts `address:port` back in the IP column (`ui.peers_port`;
  the Web UI keeps `pa.peersPort` per browser). Win32, GTK, the Mac and the Web UI; the two new
  strings machine-translated into the 34 other tables; wiki pages (en, fr, es, de, hu) and
  WEBUI.md updated.
- **Design:** the column is the last of `PEER_COLUMNS` by index (9) and shown second, so the
  kept `ui.peers_sort` needs no migration; turning the column off while sorted by it returns
  the engine's order and drops the kept sort. The Web UI's peer rows carry `a` (address with
  port) as their key.
- **Validation:** Mac: frontend 551, the Mac program 35, nox, clippy; the Mac window and the Web
  UI in a browser looked at with the column on, off and toggled. Linux (Hetzner CX33): workspace
  clippy and all 41 test suites; GTK under Xvfb with a real torrent (sort by port, off, kept
  over a restart). Windows (Hetzner CX33, Server 2025): workspace clippy, the workspace tests,
  Win32 217 in the logged-on desktop session (the lock and F1-tip tests need one; they fail over
  SSH). The Win32 header-click sort test was updated to the new columns.
- The rule for cloud test servers (shared vCPUs unless timing) went into the shared agent
  guidelines.

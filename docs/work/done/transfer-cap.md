# Transfer Cap (µTorrent 2.2.1's page, on every platform)

## Context

The owner asked whether any client honours a data cap (say 30 GB on 4G). µTorrent 2.2.1 did
(Preferences > Transfer Cap), and Rookparcel recreates 2.2.1 without it. This plan adds it to
the Windows, GTK and macOS GUIs, rookparcel-nox and its Web UI, and remote windows.

Choices made by the owner (2026-12-17):
- **Two period models:**
  - µTorrent's rolling "last N days".
  - "Each month from day D" (billing day).
- **At the cap:** stop all transfers, as µTorrent did.
- **What counts:** all of Rookparcel's traffic (payload plus overhead, DHT, trackers, web seeds).
- **Extras beyond µTorrent:**
  - a warning at 90 %;
  - a usage graph;
  - "only on metered networks" (or while a chosen adapter is connected).

What µTorrent had, from its 2.2.1 strings in `z_exclude_uTorrent/…lang.disable` (~2700-2850 and 3683-3692):
- **Cap Settings:**
  - Enable Transfer Cap;
  - Limit Type: Uploads / Downloads / Uploads + Downloads;
  - Bandwidth Cap: N MB/GB;
  - Time Period (days).
- **Usage history for selected period:**
  - Uploaded / Downloaded / Uploaded + Downloaded;
  - a "Last %d days" choice;
  - Reset History, with a "cannot be undone" confirmation.
- **Elsewhere:**
  - "Stopped by transfer cap" in the status bar ("Click to access the transfer cap settings");
  - "The transfer cap must be greater than zero.";
  - Statistics lines: Uploaded/Downloaded Today, Transferred last %d days;
  - Speed graph modes "Transfer Cap" and "Transfer History".
- **Page order:** Transfer Cap sits between BitTorrent and Queueing.

## Approach: the cap lives in the engine

Counting and stopping happen in `rookparcel-core`, beside the all-time totals
(`crates/core/src/engine/lifetime.rs`, D65). One engine means one cap, and the same behaviour in:
- every GUI,
- nox,
- the Windows GUI's hosted Web UI,
- remote windows, with no per-frontend copies.

The scheduler shows the risk of the alternative: it is copied four times, in `app/tick.rs`,
`win32/src/app.rs:3891`, `gtk/src/app.rs:107` and `nox/src/webui/mod.rs:1074`, and two copies
can conflict (BACKLOG).

New decision **D108** records this design.

### 1. Usage ledger (core)

- **New module:** `crates/core/src/engine/usage.rs`. It keeps buckets of sent and received wire
  bytes (payload plus overhead):
  - hourly buckets by UTC hour for the last 45 days;
  - one per UTC day beyond that, kept for 400 days, for the graph;
  - each bucket also records whether that time was metered, for the metered scope.
- **Saving:** in `usage.dat` in the state folder, written from `save_resume` with
  `private_file::write`, as `stats.dat` is:
  - text, sparse (only non-empty buckets), with a size guard;
  - a damaged file never stops the session (it is reported and the ledger starts again, as
    `Lifetime::load` does).
- **Counting:** from the session's existing overhead-inclusive counters (`recv_bytes`/`sent_bytes`,
  `core/src/status.rs:234`). The first task is to check that DHT, tracker, web seed and uTP
  traffic reach them, and to add any that don't.
  - RSS, search and update-check fetches run in the frontends and are not counted. The help text
    says so.
- **Local days:** the host process tells the engine its UTC offset with a new
  `Command::SetUtcOffset`. The GUIs and nox already compute it: `fmt::set_utc_offset`, and nox's
  DST re-check near `main.rs:1479`. A remote client never sends it, so a server keeps its own zone.
- **Windows (both use calendar days in local time):**
  - **Rolling:** today plus the previous N−1 days.
  - **Monthly:** from local midnight on day D. Day 29-31 means the last day in shorter months.

### 2. Cap settings and enforcement (core)

- **New engine `Settings` fields** (Rookparcel's own, like `auto_limit_*`), stored as `lt.*` and
  listed in `crates/frontend/src/settings.rs` `TABLE`:
  - `transfer_cap_enabled`
  - `transfer_cap_type`: 0 up, 1 down, 2 both
  - `transfer_cap_mib`
  - `transfer_cap_period`: 0 rolling, 1 monthly
  - `transfer_cap_days`: 1-31
  - `transfer_cap_reset_day`: 1-31
  - `transfer_cap_scope`: 0 always, 1 metered, 2 adapter
  - `transfer_cap_adapter`
  - `transfer_cap_warn`

  Because they are engine settings, they reach nox and remote servers through `ApplySettings`.
- **The stop:** a new engine flag, `cap_stopped`, added to `session_halted()`
  (`network_rule.rs:190`). It must not reuse `session_paused`, or it and the scheduler's Turn off
  would undo each other.
  - While stopped, torrents halt, the DHT is paused and incoming connections are refused.
  - It lifts by itself when the window drops below the cap, the cap is raised or turned off, or
    the scope stops applying (for example, leaving the metered network).
- **"Resume anyway":** an override, `Command::IgnoreTransferCap`, kept until the window drops
  below the cap or the settings change.
- **Alerts:** `TransferCapAlert { Warning, Reached, Cleared }`. Warning is sent once per window
  at 90 % when `transfer_cap_warn` is on.
- **Reporting:**
  - `SessionStats` gains `CapStatus { used, limit, window_start, stopped, scope_active }`.
  - `Command::GetUsageHistory` → `UsageHistoryAlert` with daily totals (local days).
  - `Command::ResetUsage` clears the history.
- **Remote protocol 29 → 30:** `core/src/remote/mod.rs`, `wire.rs` encode/decode, `remote/tests.rs`.

### 3. Shared frontend (crates/frontend)

- **The page:** a "transfer_cap" page in `pref_pages::pages()` (`pref_pages.rs:479`), placed between
  BitTorrent and Queueing as in µTorrent. Update the page-order test (~:1750).
  - **Cap Settings group:**
    - Enable Transfer Cap;
    - Limit Type;
    - Bandwidth Cap with an MB/GB unit;
    - Period: Last N days / Each month from day D;
    - Applies: Always / On metered connections / While adapter X is connected (adapter list
      from the network-rule code);
    - Warn me at 90 %.
  - **Usage history group:** a new `Item::UsageHistory`, handled like `Item::SchedTable`. It shows
    Uploaded / Downloaded / Uploaded + Downloaded for the selected period, Reset History with
    µTorrent's confirmation, and a small daily bar chart.
- **Status bar:** "Stopped by transfer cap" next to the scheduler's text (`app/status.rs:72`,
  `network::status_text`). Clicking it opens the page, as µTorrent's did. Also "Transfer cap:
  X of Y" in its tooltip.
- **Statistics:** µTorrent's Today and "Transferred last %d days" lines in `statistics.rs`.
- **Graph model:** a shared chart model, `frontend::usage_chart`: daily bars, a cap line, the
  current window shaded. Each toolkit only draws it.
- **Strings:** `S::`/`H::` entries in `lang/en.rs` and `lang/help_en.rs`, then regenerate `en.lng`
  and `docs/HELP_TEXTS.md` (`ROOKPARCEL_WRITE_LNG=1`). Machine translations into all 34 languages,
  as for #34.
- **Settings guard fixture** (D70): `ROOKPARCEL_WRITE_FIXTURE=1 cargo test -p rookparcel-frontend
  --test settings_fixtures`.
- **What's New:** an entry in `whats_new::ENTRIES` (D105).

### 4. Each frontend

- **Win32:**
  - **The page:** a new `PAGES` entry and dialog template in `win32/src/preferences.rs` (:66, :416,
    :538). Inserting it mid-list shifts the control ids (`1000 + page*100 + n`) and the nested-page
    logic at ~:2040, so later pages' ids need checking.
  - **Chart:** drawn like `sched_grid.rs`.
  - **Status bar:** the click.
  - **Warning:** a tray balloon (`tray.rs`).
- **GTK:**
  - **The page:** comes from `pref_pages` (`gtk/src/preferences.rs:237`), plus the
    `Item::UsageHistory` widget (cairo chart).
  - **Status bar:** the click.
  - **Warning:** a notification (`gio::Notification`).
- **macOS:**
  - **The page:** from `pref_pages` (`cocoa/src/prefs/`), plus the history view.
  - **Status bar:** the click.
  - **Warning:** a user notification.
- **Web UI / nox:**
  - **Settings:** `field!` entries and a `page("transfer_cap", …)` in `nox/src/webui/prefs.rs`.
  - **Chart:** in `webui/app.js`, as SVG.
  - **Notices:** a banner and a Logger line; status text in the footer.
  - **Console:** nox prints the alerts.
- **Speed tab (all four UIs):** a "Transfer history" view, µTorrent's graph mode, shown in the
  Speed tab's graph selector. If that turns out to be too much for one step, the chart on the page
  and in Help > Statistics comes first.

### 5. Metered detection (host process → `Command::SetMetered(Option<bool>)`)

- **Windows:** `INetworkCostManager::GetCost` (netlistmgr COM, hand-declared vtable per D4),
  polled every 60 s and on network change. "Metered" means a fixed or variable cost.
- **macOS:** Network.framework `nw_path_monitor` + `nw_path_is_expensive` / `is_constrained`
  (C API, hand-declared FFI).
- **Linux GTK:** `gio::NetworkMonitor::is_network_metered`.
- **Linux nox:** NetworkManager's `Metered` property through `busctl --system get-property …` every
  60 s, when `busctl` and NetworkManager exist.
- **FreeBSD and containers:** unknown.
- **When it's unknown:** the scope "On metered connections" shows "can't tell on this system" and
  the cap counts and applies anyway (the safe side). The adapter scope works everywhere.

## Order of work (one commit each, patch bump per D37)

1. Ledger + counters + `usage.dat` + tests (core).
2. Settings, enforcement, alerts, `CapStatus`, protocol 30 (core).
3. Shared frontend: page model, strings, status, statistics, chart model, fixture.
4. Win32. 5. GTK. 6. macOS. 7. Web UI + nox.
8. Metered detection per platform.
9. Speed-tab history view on all UIs.
10. Docs:
    - D108;
    - DAEMON.md and WEBUI.md;
    - wiki "Speed limits and scheduler" and "Preferences reference" (five languages);
    - website feature line;
    - CHANGELOG and PLAN.

## Verification

- **Unit tests (core):**
  - rolling and monthly windows across month ends, day 31 in February, DST changes and an offset
    change;
  - buckets merging after 45 days;
  - `usage.dat` round-trip and damaged file;
  - enforcement on, off and lifted;
  - override cleared;
  - Warning sent once;
  - remote frames with the new `SessionStats` and commands.
- **Frontend tests:** page order, settings round-trip, settings-guard fixture, status text, chart
  model.
- **End to end with `lt-swarm` / a local seed:**
  - set a 50 MiB cap, download a 200 MiB torrent, and check the stop at about 50 MiB, the status
    text and the alert;
  - restart and check it stays stopped;
  - raise the cap and check it resumes;
  - Resume anyway;
  - Reset History;
  - a fake clock through `SetUtcOffset` and the ledger's injected time for the period rollover.
- **GUIs by hand:**
  - **Windows:** the Arm64 VM desktop.
  - **GTK:** the Debian VM (Xvfb, screenshots).
  - **macOS:** `open -g`.
  - **Web UI:** the browser pane against `nox --mock-library`.
  - **Remote window:** against a nox server, check that the server's cap governs.
- **Metered:**
  - **Windows:** set the VM's network to metered.
  - **macOS:** Low Data Mode on an interface.
  - **NetworkManager:** `nmcli connection modify … connection.metered yes` in the Debian VM.
- **Gate:** clippy (`-D warnings`) for all targets, and the full test suite on Mac, the Debian VM
  and Windows CI before release.

## Review findings (2026-12-17, Codex gpt-6.3-astra and Gemini neon-high), and what changes

These findings take precedence over the sections above where they differ.

1. **Count at the sockets in a meter of its own, not through `self.stat`.**
   - `self.stat` misses DHT, HTTP/UDP trackers, uTP headers and retransmits, and proxy
     handshakes. Feeding it raw UDP would double-count uTP and change `SessionStats`.
   - Counting points:
     - TCP peer reads and writes (not uTP);
     - every datagram on the UDP listen sockets (`UdpIo::send`, DHT sends `dht.rs:~356`, receives
       `mod.rs:~1153`, relayed sends);
     - tracker HTTP streams and UDP sockets;
     - web seed streams (raw, before TLS).
   - Per packet, an IP + UDP/TCP header estimate (`peer_class::ip_overhead`).
   - LSD, UPnP and NAT-PMP stay on the LAN and are not counted.
   - The help text says the count is close to, not equal to, the ISP's meter.
2. **Local calendar days directly.**
   - The ledger adds bytes to the host's local date and keeps 400 daily buckets, with no hourly
     UTC buckets.
   - The UTC offset comes with the engine's start parameters, then from `SetUtcOffset`.
   - A clock set back or a zone change adds to the date as it now stands. Nothing is re-bucketed.
3. **Scoped totals.** Each day keeps all bytes plus the bytes counted while the scope applied
   (metered, or the chosen adapter connected).
   - The cap uses the scoped totals.
   - Choosing another adapter does not recount the past (the help text says so).
4. **Enforcement in the engine tick, every second, whether or not a client is attached.**
   - Overshoot is at most about a second of transfer.
   - The stop and the lift run what `set_network_hold` does: statuses marked dirty and
     `update_running` for every torrent.
   - The DHT is stopped, and `start_dht`, `dht_socket_opened` and `on_dht_resolved` check the cap.
     `apply_settings` turning `enable_dht` on (the scheduler) must not restart it while capped.
   - At start, the ledger is loaded and the cap evaluated before LSD, the DHT, port mapping and the
     torrents start (`mod.rs:~814-855`), so a capped session never sends a packet.
5. **Durability.**
   - The ledger is written at once on reaching the cap, on Reset History and on an override, as
     well as every 30 s.
   - The session baseline is reset with the history.
   - Without a state folder the cap still works, but for this run only; the page says so.
   - A damaged ledger, or a write that fails, shows a warning in the UI as well as the log.
6. **Remote authority.**
   - `SetUtcOffset` and `SetMetered` are host-only: the remote decoder refuses them
     (`remote/mod.rs:~297`).
   - Test a stale remote preferences page against a newer cap on the server (nox `prefs::commit`
     diffs the whole table, `webui/prefs.rs:~2387`).
7. **The override ("Resume anyway").**
   - It is cleared only by a change to a `transfer_cap_*` setting (the scheduler sends
     `ApplySettings` every hour), or when the window drops below the cap.
   - It is kept in the ledger, so a restart does not stop transfers again.
   - Every UI shows it while it is on, with a way to undo it.
8. **The warning.** Once per window: monthly, once per period; rolling, again only after usage
   has fallen below 80 % (hysteresis). It is kept in the ledger, so a restart does not repeat it.
   If the cap is lowered below what is already used, the session is stopped with no warning first.
9. **Validation** is shared between the GUIs and the Web UI:
   - the limit is > 0, and the MiB conversion is checked;
   - the limit type, period, day and scope are valid values;
   - an adapter is named when the adapter scope is chosen.

   Units are MB/GB as in the rest of Rookparcel's UI (whatever `fmt` uses), labelled the same
   everywhere. Help texts cover every new item (`pref_pages.rs:~1544,2055`), and the Web UI's
   own validation and page-order tests are updated (`webui/prefs.rs:~1792,2859`).
10. **Status reporting.** `CapStatus` reports the scope state as Always / Applies / Doesn't apply /
    Unknown (detection unavailable), so "unknown" is never shown as metered.
11. **The chart:** daily bars plus a line of the window's running total against the cap, so the
    room left can be seen.
12. **The API (Web UI and remote):** actions for history, Reset History and Resume anyway, beside
    the settings fields.
13. **Mock engine.** `core/src/mock.rs` gets cap handling, so `--mock-library` shows the page and
    the stop. End-to-end tests also run against a real daemon: no client attached, a Docker restart
    with persistent state, and unknown metering.

## Progress

- **Step 1 (1.3.45, 1dddb00d):** the meter at the sockets and `usage.dat` (`engine/usage.rs`).
- **Step 2 (1.3.46):** the settings `transfer_cap_*`, the stop (`engine/transfer_cap.rs`),
  `CapStatus` in `SessionStats`, `Alert::TransferCap` and `Alert::UsageHistory`, the commands
  (`set_metered` host-only, `ignore_transfer_cap`, `reset_usage`, `post_usage_history`), remote
  protocol 30, and the mock engine. The settings table has rows; their help texts come with the
  page (step 3; `docs/HELP_TEXTS.md` shows them as "(none)" until then).
- **Decided while building:**
  - No `SetUtcOffset`: the engine asks the OS for the zone each tick (`util::time`), as the
    GUIs do. This removes the startup-order and remote-authority problems the review found.
  - `CapStatus::problem` is an enum (`CapProblem`), since `SessionStats` is `Copy`; the
    Logger has the details.
  - The adapter scope takes a `network_rule` string, so the UI reuses the network rule's
    adapter picker.
  - The default cap is 30 GB (the owner's example); the cap is off by default.
- **Steps 3-4 (1.3.47, one commit so every crate builds):** the shared page, strings (34
  languages, machine translated), status text, Statistics' Today and period lines and the chart
  model (`frontend::transfer_cap`); the page in Win32 (its own template, GDI chart), GTK (cairo),
  macOS (`RPCanvas`) and the Web UI (SVG, `/pa/session/usage`, `/usage/reset`, `/cap/resume`);
  the status bar's click to the page; the warning and the stop as a tray balloon / notification
  (`Events::cap_notices`, `ui.balloons`) and a banner in the Web UI; nox prints them. The
  charts: downloads under uploads in the speed graph's colours, the period shaded, the running
  total in the accent blue and the cap as a line in the text colour (red is the uploads').
  macOS's metered watch (`mac/metered.rs`, `nw_path_is_expensive || is_constrained`) came
  with it.
  - Checked: 2221 Mac tests; clippy for the Mac and Windows targets; GTK clippy and tests and a
    screenshot on the Debian VM; the Web UI in the browser pane against `--mock-library`
    (Resume Anyway clears the banner); the macOS page in a macOS 26 VM (no cut texts in the
    English audit).
  - Not run by hand: Windows (no Windows run at all), GTK's clicks and notification, the macOS
    notification. Unchecked: `aarch64-pc-windows-msvc` clippy (target not installed here).
  - The mock engine lists no network adapters, so the adapter scope cannot be tried against it.
- **Step 5 (1.3.48):** metered detection. Windows: `INetworkCostManager::GetCost` on the 1 s
  timer, asked at most once a minute (`win32/src/metered.rs`; GUIDs and flags checked against
  netlistmgr.h; not run on Windows). GTK: GIO's `NetworkMonitor` at start and on every change.
  nox on Linux: NetworkManager's `Metered` through `busctl` every minute on a thread (the Debian
  VM answers `u 4`, guess-no). macOS came with 1.3.47. Remote windows report nothing.
- **Step 6 (1.3.49):** the Speed tab's graph drop-down on every UI (µTorrent's, with the
  entries Rookparcel has): Uploads + Downloads (the rates, as before), Transfer Cap (the period
  so far against the cap, `transfer_cap::speed_chart`) and Transfer History (every byte, 60
  days, no cap line); one new string, "Transfer History". Each GUI reuses its Preferences chart
  painter; the Web UI asks `GET /pa/session/usage?graph=cap|history`. The choice lasts while
  the program runs. Checked: macOS in a macOS 26 VM (both graphs), GTK on the Debian VM (clippy,
  44 tests, screenshots), the Web UI in the browser pane; Windows only by clippy.

- **Step 7 (1.3.50):** done; What's New, wiki (five languages), website, WEBUI.md, CHANGELOG. Open checks moved to BACKLOG "Transfer cap".

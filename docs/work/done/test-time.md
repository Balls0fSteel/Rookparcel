# Test time investigation · 2026-12-12

The largest measured local saving came from starting six long tests early. Keep the tests,
their deadlines and fake IGD isolation. For a Mac menu edit, run Cargo on the Mac package
first. For a shared change, include the frontend and affected applications. Keep the full
workspace run before handoff. This investigation changes documentation only.

## Local measurements

Commit `7fdc3443` (1.3.22), exported with `git archive` into a temporary directory on
an M4 Max, 16 CPUs, 48 GiB, macOS 27.2.1, arm64, rustc 1.100.1, nextest 0.9.152.
Debug tests, dependencies already downloaded, default concurrency, `CARGO_INCREMENTAL=0`,
`nice -n 19 /usr/bin/time -p`, seconds as median [min–max]. No filesystem cache flush.
This was a working machine. Some runs overlapped independent builds or loopback probes.
Treat ranges as observed spread, especially the slow third edit.

| Workflow | Before | Experiment | Saved between medians | Failed runs before / after |
|---|---:|---:|---:|---:|
| 40 Mac tests, warm, nextest → Cargo | 0.415 [0.30–0.71] | 0.06 [0.05–0.07] | 0.355 | 0/4 · 0/4 |
| Full nextest, default → six early | 53.26 [51.42–58.22] | 43.14 [42.33–44.58] | 10.12 | 0/4 · 0/3 |
| Web UI folder test alone, sleep → observed read | 17.33 [17.25–17.76] | 12.41 [12.40–12.43] | 4.92 | 0/3 · 0/3 |
| CI on main, same jobs as PRs | 699 [647–935] | unchanged | none claimed | see below |
| Tagged release | 573 [546–583] | unchanged | none claimed | see below |

The experiments are independent. Savings cannot be added. No automatic retries locally.
Zero observed failures in small samples leaves rare flakes possible.

### Edit cycle

Three fresh `CARGO_TARGET_DIR`s, each with `cargo test --locked --offline -p rookparcel-mac --timings`,
then the same command unchanged, then after appending a comment to `crates/cocoa/src/main.rs`.
A PATH wrapper timed each real `/usr/bin/cc` call. Cargo's build time includes linking.
The clean build also linked three build scripts (30–40 ms each) in parallel with other work.

| Case | Command wall | Cargo build | Final test link | Build less final link |
|---|---:|---:|---:|---:|
| Empty target | 8.27 [8.07–8.45] | 8.06 [7.84–8.22] | 0.08 [0.08–0.11] | 7.98 [7.76–8.11] |
| Unchanged | 0.04 [0.03–0.04] | 0.02 [0.01–0.02] | — | 0.02 [0.01–0.02] |
| Source edit | 1.43 [1.38–2.56] | 1.32 [1.27–2.45] | 0.08 [0.08–0.41] | 1.24 [1.19–2.04] |

Separate target for the runner comparison. Alternate `cargo test` and `cargo nextest run`
with `--offline --locked -p rookparcel-mac`. Discard the first pair because Cargo rebuilt.
Libtest reported 0.00 s for the 40 tests. Nextest's execution phase took 64–99 ms,
leaving 201–646 ms for the command, build check, discovery and reporting. No app launches
in this suite. Keep process isolation for suites that share mutable state.

### Reproduce the full run

Use an external copy of the repository config. The six names are all cases taking ≥10 s
in the first default run. Priority affects dispatch only. The original one-slot
`fake-igd` group still covers `engine::upnp::tests::`. Run one suite at a time.

```sh
export CARGO_INCREMENTAL=0
cfg=$(mktemp -d)/nextest.toml
cp .config/nextest.toml "$cfg"
cat >>"$cfg" <<'TOML'

[[profile.default.overrides]]
filter = 'test(/^(a_dht_switched_on_bootstraps_from_a_named_router|a_request_after_an_idle_spell_is_not_snubbed_at_once|download_order_flags_through_the_shim_the_native_api_and_a_restart|new_public_downloads_get_the_typed_trackers|shim_tags_and_their_restart|torrent_folders_store_copies_and_auto_load)$/)'
priority = 100
TOML
nice -n 19 cargo nextest run --workspace --locked --offline --no-run
nice -n 19 /usr/bin/time -p cargo nextest run --workspace --locked --offline --no-fail-fast
nice -n 19 /usr/bin/time -p cargo nextest run --workspace --locked --offline --no-fail-fast --config-file "$cfg"
```

Preparation with the Mac dependencies warm took 23.43 s. Order was default ×3, early ×2,
default, early. Every run exercised 2,176 tests across 39 binaries, 16 skipped by default.
The 25 s idle request and 17 s folder test finished last in the first default run.
With priority they finished around positions 1,227 and 1,168, overlapping other work.

The median fell 19%. Even excluding the slowest control, the difference was 9.47 s.
The [Ubuntu repeat](#ubuntu-repeat) also found a reduction with the six names frozen.
The fourth default run reported one passing test as `LEAK`, `metainfo::file_storage::tests::piece_size2`.
Its body builds in-memory file metadata. No warning recurred in 50 focused iterations
(`--stress-count 50`). Cause unknown. All seven timings and the separate CPU run
had exactly the same set of 2,176 unique binary/test pairs.

| Suite | Median summed nextest durations, default (s) | CPU seconds, separate run |
|---|---:|---:|
| Swarm | 195.4 | 12.06 |
| Web UI | 126.8 | 6.05 |
| Core unit | 96.5 | 29.93 |
| Wire rules | 37.6 | 0.74 |
| Frontend unit | 27.8 | 10.69 |
| v2 | 22.7 | 5.85 |

Summed durations count simultaneous waits many times. For CPU, a temporary
`CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER` forked and executed each test and
recorded `wait4` user plus system time by executable. Excluded 78 discovery calls.
Tests consumed 76.93 CPU seconds. The five highest were core unit, swarm, frontend
unit, Web UI and v2. The wrapper and runner add their own costs.

## Ubuntu repeat

The same six priorities saved **6.47 s (10.7%)** on Ubuntu 26.04.1 arm64 in a
12-vCPU UTM guest on the same Mac. This varies the OS, toolkit and CPU count while
keeping the physical host. Source `7fdc3443`, rustc 1.100.1, nextest 0.9.152,
warm test binaries, commands as above. No retuning from Linux results.

| Dispatch | Wall seconds in run order | Median | Failed runs |
|---|---|---:|---:|
| Default | 60.46, 60.26, 60.67 | 60.46 | 0/3 |
| Six early | 54.25, 53.99, 53.20 | 53.99 | 0/3 |

The first temporary archive omitted `contrib/linux`. Both initial runs failed only
the packaged desktop entry check. Restored that directory from the same commit and
excluded the two incomplete runs. Valid order was default, early, early, default,
then early, default after a guest restart. All six logs had identical sets of 2,208
passing binary/test pairs across 39 binaries, 16 skipped and no leak warnings.

The idle-request and folder tests finished last in every control, at positions
2,207 and 2,208. With priority they finished between 1,137 and 1,185. Each still
took about 25 and 17 seconds respectively. The gain came from overlapping those
waits with other work. Recommend the six-test override for local nextest runs.
Recheck the list when tests are renamed or the longest waits change. Cargo-based
CI would see no effect from this override.

## What the UI time buys

- **AppKit.** Three fresh temporary homes in the headless macOS 26.6.2 Tart VM,
  setup marked seen, debug `rookparcel-mac --demo 12` with `ROOKPARCEL_SNAPSHOTS`.
  Temporary `Instant` markers from main, terminate through AppKit after the first PNG.
  Main through preferences and language took 3 [3–7] ms, launch delegate reached at
  71 [62–198] ms, open through demo setup 1.5 [1–4.4] ms. List construction through
  showing the 1000×640 window took 257 [256–564] ms. Twelve rows appeared at
  728 [412–1,229] ms. Waiting from show to the snapshot timer cost 1.74 [1.44–1.75] s,
  text enumeration and PNG 62 [46–140] ms, engine shutdown 204 [204–247] ms.
  Whole process 2.61 [2.37–2.94] s. The first launch was slowest. VM shut down.
  These demo timings cannot establish a safe timeout for the release's Setup Guide.
- **Web UI.** `crates/nox/tests/webui.rs` drives a real loopback server and WebSockets.
  There is no browser, rendering or screenshot phase. In three instrumented pairs,
  login and a 10,000-torrent mock each took 9–12 ms to start the harness. Login work
  took 12–13 ms, explicit harness drop 39–44 ms. Mock work took 262–263 ms and drop
  1–53 ms. The folder test took 9–14 ms to start, 1.6–1.7 ms to build a two-file
  torrent and 28–58 ms to drop. The waits dominate. The harness pumps every 50 ms.
- **Folder experiment.** Run the built libtest binary with `--nocapture torrent_folders_store_copies_and_auto_load`.
  In a copy, write `broken.torrent` just before `gone.torrent` so they share the two
  stability scans at two-second intervals. Replace the final five-second sleep with
  `wait_until` (20 s deadline) for a Logger line containing `broken.torrent` via
  `logger_lines(&t, &sid, &hash)`. Keep the existence assertion and every valid-file,
  duplicate, copy, rename and deletion check. Order B/A, A/B, B/A. This tests immediate
  retention after a confirmed parse error. It shortens observation after that error.
  Before adopting, check for delayed deletion across another scan on all platforms.
  Keep the separate six-second outside-root test. A prohibited folder should never
  produce a successful read event.
- **Other long cases.** The wire test deliberately idles 22 s past a 20 s timeout,
  then watches for premature cancellation for 3 s. The swarm test toggles DHT with a
  named bootstrap router. The three restart tests check tracker tiers and private
  exclusions, download order flags in resume data, and tag filters and diffs persisted
  in webui.json. Earlier dispatch preserves these distinct checks.
- **Coverage.** Keep shared assertions for guide fields, labels and rate formatting.
  Native tests still own command routing, menu order and key bindings. Real windows
  catch focus, scaling, clipped translations, RTL layout and platform integration.
  The Mac audit launches once per locale, reuses the process across dialogs and waits
  for `audit-done`. The manual Mac look and Gate 8 workflows have fixed waits.
  Browser interaction, GTK and Win32 rendering were outside this Mac timing sample.

### Regression probes

Temporary copies only. Restoring 1.3.21's raw Auto cap in `bar_rates` exposed 1907.3 MB/s
at 9.5 MB/s traffic. Cargo and both nextest configurations failed
`download_bar_omits_distant_caps_but_keeps_real_limits` in focused runs. Swapping the
Mac Label and Tags submenus failed `the_tags_submenu_follows_label` with both runners
(39 others passed). Deleting just the malformed test file in the parse-error branch
failed the same existence assertion with both the sleep and event variants.

## Hosted workflows

GitHub Actions run durations include initial queueing. Job and step times below use the jobs
API, with Cargo build and libtest execution times from the logs. These are elapsed seconds.
The logs lack per-suite CPU counters. Samples are historical and include different revisions
and cache states. No workflow runs were triggered. No PR runs were returned by
`gh run list --workflow ci.yml --event pull_request`. Main uses the same CI job definitions.

| Parallel CI jobs | Job | Cargo test step | Build inside that step | Swarm / Web UI / wire median |
|---|---:|---:|---:|---:|
| Windows release | 694 [642–931] | 414 [396–608] | 383 [365–574] | ignored core tests only |
| macOS | 499 [457–561] | 410 [379–443] | 62 [46–86] | 82 / 63 / 27 |
| Windows debug | 499 [429–519] | 419 [370–447] | 93 [76–111] | 51 / 43 / 25 |
| Ubuntu | 338 [305–341] | 280 [259–284] | 52 [37–55] | 48 / 39 / 25 |

- [CI on main](../../../.github/workflows/ci.yml) finished with Windows release in
  [48554673871](https://github.com/Balls0fSteel/Rookparcel/actions/runs/48554673871),
  [48875261465](https://github.com/Balls0fSteel/Rookparcel/actions/runs/48875261465) and
  [48884865102](https://github.com/Balls0fSteel/Rookparcel/actions/runs/48884865102).
  The release workspace build alone took 197 [174–247] s. Then
  `cargo test --release -p rookparcel-core -- --ignored` built the test targets.
  Libtest reported 21.03 [20.94–21.26] s summed across binaries.
  The [Windows release profile](#windows-release-profile) below breaks down this
  build by target and checks which executables actually run ignored tests.
  Saving five seconds on Web UI alone would have saved zero on these CI critical paths.
- Across the latest 12 CI runs at sampling, six ended green, three failed and three
  were cancelled. One green run ([48413668366](https://github.com/Balls0fSteel/Rookparcel/actions/runs/48413668366))
  passed on attempt two after a Windows swarm resume failure. That is one observed
  retry recovery among nine completed runs. Failures include the 1.3.20 Win32 language
  race fixed in 1.3.21. This sample cannot estimate a per-test flake probability.
- CI runs on qualifying PRs and main pushes, or manually. Root Markdown and docs alone
  normally skip it, except build inputs listed in the workflow. A Mac-only change still
  gets all three workspace runs, Clippy, Intel Mac build checks, bundle tests, fmt,
  MSRV, Docker smoke, Windows release, scale and installer checks. The installer update
  deliberately waits for a live process. Keep that timing assertion.
- [FreeBSD](../../../.github/workflows/freebsd.yml) runs separately on qualifying main
  pushes, weekly and manually. Runs 48871814502, 48884865143 and 48875261477 took
  660, 1,839 and 2,585 s. Cargo started roughly 3, 25 and 37 minutes after trigger.
  The two longest spent most time before Cargo. [Fuzz](../../../.github/workflows/fuzz.yml)
  runs on selected core, frontend, nox and fuzz changes on main, weekly or manually.
- [Release](../../../.github/workflows/release.yml) on version tags or manual dispatch
  packages Windows, Linux tarballs, AppImages with startup checks, Flatpaks, universal
  Mac app and nox archives, and Docker images. It does not repeat the workspace suite.
  On tags [1.3.0](https://github.com/Balls0fSteel/Rookparcel/actions/runs/48418938701),
  [1.3.3](https://github.com/Balls0fSteel/Rookparcel/actions/runs/48503331290) and
  [1.3.21](https://github.com/Balls0fSteel/Rookparcel/actions/runs/48882737353),
  all successful on attempt one, the last packaging job was macOS 514 [482–522] s,
  then release and Docker manifest. Mac Build took 427 [401–430] s and Start took
  33 [33–34] s including 20 s before capture and 5 s after termination. The latest
  log confirmed a Setup Guide PNG. Preserve first-run evidence and the liveness check.
  A faster demo screenshot alone would give neither guarantee.

## Windows release profile

One Windows Server 2025 x64 guest from `winlab-image` on a Hetzner CX33
(4 shared AMD EPYC Rome vCPUs), source `7fdc3443`, rustc 1.100.1, static CRT,
unchanged fat LTO release profile, idle process priority, `CARGO_INCREMENTAL=0`.
PowerShell Stopwatch around each Cargo command, Cargo HTML timings for target
durations. These are diagnostic samples on shared CPUs. Compare the work done
with the hosted runs above. The absolute times vary with machine load.

1. `cargo build --workspace --release --locked --timings` took 426.2 s from a
   fresh target including downloads. The core library (features `mock`, `fuzzing`)
   finished at 143 s. The longest remaining target was the Windows GUI at 282 s.
2. `cargo test --release --locked -p rookparcel-core --timings -- --ignored`
   took 1,151.9 s in the same target directory. Cargo finished the build at
   1,123 s. Libtest reported 2.87 s for eight unit tests, 1.68 s for two
   `peer_classes` cases and 0.00 s for `bloated_line`. All passed. Without
   `LINE_ROLE` the latter only prints instructions. The actual network simulation
   still needs `tools/bloated-line/line.sh`. Rustdoc took 13.88 s including
   compiling two doctests that the ignored filter excluded. The balance includes
   launching all the executables and rustdoc.
3. The second build compiled core without features in 99.27 s. The unit test
   binary took 655.06 s, starting just after 10 s and overlapping the library.
   The 19 integration binaries started at 108.81 s or later. Of those, 17 ran
   zero selected cases, including `swarm` (308.80 s), `rename_file` (297.99 s)
   and the last to finish, `torrent_properties` (110.17 s). Those 17 consumed
   2,882.65 of 4,011.97 summed test target seconds (72%). Parallel target
   durations overlap. This fraction measures neither CPU share nor wall time
   saved. Cargo did not split linker time from the test executable builds.

### Windows comparison

With the registry cache warm and a fresh target directory for the comparison,
run these instead of step 2 in a disposable checkout. Keep step 1 for the shipped
binaries, scale checks and installer.

```powershell
$env:CARGO_TARGET_DIR = Join-Path $HOME 'subset-target'
cargo test --release --offline --locked -p rookparcel-core --lib --test peer_classes --test bloated_line --timings -- --ignored
cargo test --release --offline --locked -p rookparcel-core --doc -- --ignored
```

| Windows ignored tests | Wall seconds | Selected | Failed |
|---|---:|---:|---:|
| All core targets after workspace build | 1,151.9 | 11 | 0 |
| Three targets plus separate doctests | 414.0 + 26.3 = 440.3 | 11 | 0 |

Appending `--list` after `--ignored` confirmed identical (binary, test name) pairs.
Both execution logs also matched the inventory. Both doctest runs filtered out two
examples. The comparison saved 711.6 s (62%) in one pair. This includes different
cache conditions and shared CPU contention. The unit test build alone took 655 s
in the first run, longer than the entire second build. Do not extrapolate the
percentage to GitHub runners.

**Keep CI unchanged for now.** Explicit target selection loses optimized compilation
of the other 17 integration binaries and could silently miss new ignored tests.
Before adopting it, repeat on hosted Windows, check the selected inventory against a
full release inventory on the same revision and retain a full release run for
release-only cases. A debug-only inventory can miss conditional tests. If maintaining
that guard and full run costs more than the saving, keep the current command.

# Web UI accessibility checks

Run from the repository root with Python Playwright, Chrome and npm. The driver
starts headless Chrome muted with a fresh browser context and starts nox on
loopback with a temporary profile, a simulated library and update checks off.
It loads axe-core into that browser context from disk. No browser test code or
axe dependency ships with the Web UI.

Use a Python virtual environment with Playwright installed (tested with 1.66.0).
The two runs below cover light English and dark Arabic, including mirrored keys.

```sh
CARGO_INCREMENTAL=0 nice -n 19 cargo build -p rookparcel-nox
scratch=$(mktemp -d)
nice -n 19 npm install --prefix "$scratch" --ignore-scripts --no-audit --no-fund axe-core@4.14.1
axe="$scratch/node_modules/axe-core/axe.min.js"
nice -n 19 python tools/gui-drive/web/scan.py "$axe" --chrome
nice -n 19 python tools/gui-drive/web/scan.py "$axe" --chrome --dark --arabic
```

Omit `--chrome` for Playwright's own Chromium if already installed. Pass
`--binary PATH` for another nox build. Rebuild after changing HTML, JS or CSS
because nox embeds them. The scratch directory can be deleted after the runs.

Each line gives a view and the number of failing axe rules. The driver exits
with an error for violations, JavaScript errors or failed interaction checks.
It exercises the login, torrent list and context menu, Properties, all detail
tabs, a synthetic Add dialog, Preferences, RSS, Search, Statistics, What's New
and phone layouts. Keyboard checks include opening Properties, returning focus,
switching tabs, selecting an advanced setting and changing a scheduler cell
before cancelling. F1 moves focus to the help pane for keyboard scrolling and back
to the same scheduler cell. These checks cover rendered sample states. Actual screen
reader announcements, custom themes and live feeds still need separate checks.

## Downloaded languages

Build the regular nox binary immediately before this test. A test build with
all language tables embedded bypasses the download path. This check uses the
same Python environment and browser options as the scan and does not need axe.

```sh
CARGO_INCREMENTAL=0 nice -n 19 cargo build --offline -p rookparcel-nox
nice -n 19 python tools/gui-drive/web/language.py --chrome
```

The driver runs nox with an empty library and a temporary profile. It serves
the Hindi table from a loopback HTTP server, delays the response until after
Preferences closes and checks that the page switches automatically. It then
restarts offline with the cached table, simulates a failed refresh of stale
data and retries from Preferences. An open dialog with unsaved edits must
survive the successful refresh until the user dismisses it.

Add `--all-languages` to repeat the test with a fresh profile and a local
copy of every downloadable table. The driver switches to every language
in Preferences, checks the selection and text direction after each reload,
and compares the cached files with the sources. Each downloadable table
must be requested exactly once.

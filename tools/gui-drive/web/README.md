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
before cancelling. These checks cover rendered sample states. Actual screen
reader announcements, custom themes and live feeds still need separate checks.

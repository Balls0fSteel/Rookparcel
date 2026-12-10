# Speed limits from the status bar

**Goal (the owner, 2026-12-10):** "The user should be able to adjust speed limits by clicking
the bottom right upload/download speed portion." Agreed shape: a click opens a menu; check every
platform on the local VMs.

## Done means

- A click (left or right) on the status bar's download part opens a popup menu: the scheduler's
  note greyed at the top while it limits, then the choices of `frontend::limits::menu(prefs,
  scheduler.mode(), true)` (Unlimited and the presets, the configured limit checked; a limit
  that is no preset comes first, checked), a separator, and Custom... (`Menu::custom`), which
  opens Preferences on the Bandwidth page. The upload part does the same with `false`.
- While the scheduler limits (`!Menu::enabled`) the choices are greyed; Custom... works.
- A choice sets the global limit exactly as Preferences' OK does: `let mut o = <options now>;
  frontend::limits::set(&mut o, download, bytes); <the GUI's apply_options>(o)` (stores the
  prefs, goes through the scheduler, a remote window's server gets it).
- The bar shows the limit in force: `status::bar_rates(stats, [in_force(down), in_force(up)])`
  with `frontend::limits::in_force(prefs, schedule, scheduler.mode(), download)` gives
  "D: 1.2 MB/s (limit 500 kB/s) T: 3.4 GB".
- The parts have tooltips `frontend::limits::tooltip(download)`.
- The tray menu gains Set Download Limit / Set Upload Limit submenus (existing strings
  `MenuSetDownLimit`, `MenuSetUpLimit`) with the same choices and Custom... (BACKLOG "GTK
  desktop checks" noted the tray had no limits).
- Win32, GTK, the Mac app and the Web UI (nox) all do it; each checked on its platform.

## Checklist

- [x] `crates/frontend/src/limits.rs`, `bar_rates(s, caps)`, `Core::limit_menu`,
      `Core::set_global_limit`, `Core::limit_in_force`, `StatusBar::{down_tip, up_tip}`;
      strings `BarDownCap`, `BarUpCap`, `BarDownTip`, `BarUpTip`, `MenuLimitCustom` in all 34
      translations; tests.
- [x] Mac app (`crates/cocoa`): status bar click, tray (status item) menu; run here.
- [x] GTK (`crates/gtk`): status bar click, tray menu; UbuntuARM VM.
- [x] Win32 (`crates/win32`): status bar click, tray menu; Windows VM.
- [x] Web UI (`crates/nox`): status bar click.
- [x] Version bump, CHANGELOG, PLAN, BACKLOG tray note, wiki if it documents the status bar.

## Decisions

- A menu, not a dialog: one click to throttle. Presets are the per-torrent menu's
  (`actions::LIMITS`).
- Greyed while the scheduler limits: the configured limit would not take effect until its
  Limited hours end, which a checked item would hide. Its note is the bar's own
  ("Scheduler: limited").
- Keep ping low's automatic cap (D49) wins in the bar text over the configured limit (it is
  the tighter one in force).

## Outcome

Done in 1.3.4 (CHANGELOG). Left: a real tray host for GTK's dbusmenu submenus; GTK's popover
menus measure a few pixels short under Xvfb without a window manager (the torrent menu too), not
seen on a desktop. GTK draws no check on a disabled radio, so while the scheduler limits its
menu shows none (the tray reports it). nox with the alternative limits on: the menu edits the
normal limits, as its Bandwidth page does.

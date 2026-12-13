# Mac VM tools

Scripts for building and looking at the native macOS GUI (`crates/cocoa`, `rookparcel-mac`,
docs/MACOS_GUI.md "Test and VM workflow") on a macOS VM. Everything on the VM
lives under `~/rp/`: `~/rp/<SLICE>/src` (the pushed checkout), `out` (the built app), `run` (its
portable copy), `shots` (pictures and logs), and `~/rp/target` (the cargo target folder all
slices share). Type-check on Windows first; one VM build or run at a time.

| Script | Where | What |
|---|---|---|
| `bash add-tree.sh EXE` | VM | Runs the Mac executable twice in demo mode with temporary homes. Checks that a 5,000-file Add window responds to filtering and expansion, respects the initial folder state and omits free space for a missing volume. |
| `push.sh SLICE` | Windows (Git Bash) | copies the checkout (tracked and new files, including uncommitted changes) into `~/rp/SLICE/src`, excluding `docs/`, `site/`, `third_party/`, `.claude/`, and `.codegraph/`. The VM's scripts get LF line endings. |
| `build.sh SLICE [--release]` | VM | under the lock, `cargo build -j 1 -p rookparcel-mac` (at `nice 19`), then `macos_bundle.py native` makes `~/rp/SLICE/out/Rookparcel.app`, checked with `codesign --verify` and `plutil -lint` |
| `run.sh SLICE [SECONDS] [SCRIPT] [-- ARGS]` | VM | under the lock, starts a portable copy with `ROOKPARCEL_SNAPSHOTS=~/rp/SLICE/shots`, runs the AppleScript half way, prints CPU and memory, quits the app |
| `pull.sh SLICE DIR` | Windows (Git Bash) | copies `~/rp/SLICE/shots` into `DIR` |
| `header-menu.applescript` | VM, through `run.sh` | right-clicks, then Control-clicks, the torrent table's Status header with real mouse events (`~/rp/L/mouse`) and saves `header-rclick.png` / `header-click.png` (issue #4's column menu) |
| `peers-flags.applescript` | VM, through `run.sh` with `RP_INI='peers.resolve_country=1'` and `--demo` | selects the first torrent, opens Peers, saves `peers-flags.png` and the right-click menu's `peers-menu.png` (D82) |
| `view-strip.applescript` | VM, through `run.sh` with `--demo` | selects the first torrent and opens Files and Peers, opening their View pull-downs with real clicks and arrow keys; saves each menu (check marks) and the tab after Show Piece Bars, Tree View and Resolve Countries (`a-` to `i-*.png`) |
| `columns-tags.applescript` | VM, through `run.sh` with `--demo` | View > Columns ▸ (its check marks after Size off and on, the header menu agreeing; `script.log` lists the marks), then with `RP_TAGS="PLUS_X MINUS_X TAGS_Y TAG_Y TORRENTS_Y [ROW_X LIST_X]"` (window points; any language, `RP_INI='ui.language=he'` for right to left; `RP_NARROW` drags the sidebar narrow first, `RP_TAGNAME` names the tag; `RP_HOVER="X Y ..."` keeps a picture of the tooltip at each point, e.g. column headers) the sidebar's Tags "+" (New Tag dialog), the selected tag's "−", ⌫ and ⌘⌫ asking to delete the tag, not to remove a torrent (`a-` to `m-*.png`) |
| `fake-files.applescript` | VM, through `run.sh` with held torrents after `--` (and `RP_INI='ui.show_add_dialog=false'`) | for each of the first `RP_ROWS` rows (default 2) opens Why Suspicious? (`review-N.png`, its texts and file box in `script.log`) and closes it with Escape, then opens the Files tab (`files-tab.png`, the first row's `files-tab-1.png`; D93) |
| `menus.applescript` | VM, through `run.sh` | lists every menu (`menus.txt`) and tries Find, the Edit items in the search field, the View toggles, Full Screen, Minimize and Hide, keeping a snapshot per step |
| `lib.sh` | VM | the paths and the lock, sourced by `build.sh` and `run.sh` |

Configure an SSH alias locally with the VM address, user and identity file. For example,
with an alias named `mac-test`, run the following from the checkout.

```bash
export RP_VM=mac-test
tools/mac-vm/push.sh B
ssh "$RP_VM" 'bash ~/rp/B/src/tools/mac-vm/build.sh B'
ssh "$RP_VM" \
    'bash ~/rp/B/src/tools/mac-vm/run.sh B 60 ~/rp/B/src/tools/mac-vm/menus.applescript -- --demo 100000'
tools/mac-vm/pull.sh B /tmp/shots-B
```

`RP_APPEARANCE=dark` (or `light`) before `run.sh` switches the system appearance for the run and
puts the old one back afterwards. `RP_INI='key=value'` adds lines to the run's `rookparcel.ini`,
which marks the Setup Guide as seen unless `RP_FRESH=1` asks for a first start. `RP_ICONS=DIR`
copies a folder of icon packs (D91) into the run's `icons` folder. Both `push.sh` and `pull.sh` require `RP_VM`. If the key is outside your
SSH configuration, set `RP_KEY` and pass `-i "$RP_KEY"` to the direct SSH commands too.

## The lock

`~/rp/vm.lock` is a directory made with `mkdir`; its `owner` file names the slice, the process
and the time. `build.sh` and `run.sh` wait for it (and say who holds it); one older than 30
minutes is taken over as stale. A script removes only its own lock, also when interrupted.

## What works on the VM (macOS 15.8, VMware, over SSH)

- **Starting the app**: `open -n --env ROOKPARCEL_SNAPSHOTS=... --stdout LOG --stderr LOG
  Rookparcel.app --args ...` starts it in the logged-in GUI session from an SSH shell, as
  Finder would, with the variable and its output in the log. Nothing else was needed
  (`launchctl asuser` was not).
- **The locked screen**: the console session locks after a while
  (`ioreg -n Root -d1 | grep CGSSessionScreenIsLocked` says `Yes`); nobody types its password
  over SSH. While it is locked, `screencapture -x` gives a black picture, no application becomes
  active (so no window is key: Find, the Edit items, Minimize, Zoom and Full Screen stay
  greyed), and typed keys (`keystroke`, `key code`) go nowhere. Ask the owner to unlock the
  VM's screen for those checks.
- **Seeing it**: the windows come from `ROOKPARCEL_SNAPSHOTS` (`window-<n>.png`, drawn by the
  app itself, and `windows.txt` with every visible text); `menus.txt` from System Events holds
  the menus' items, their state and key equivalents. A snapshot's title bar and toolbar can lag
  behind a change of the toolbar (it is drawn in its own layer); the content is current.
- **Not seen right**: the VM draws no GPU effects. Symbols in a source list (the Preferences
  sidebar, Finder's own sidebar) come out nearly black in light and dark, whatever their tint;
  the same symbols elsewhere are right. Judge sidebar icon colours on a real Mac.
- **Driving it**: System Events works over SSH (Accessibility is granted), also while the screen
  is locked, through accessibility actions: opening menus and clicking their items, header
  buttons, selecting table rows, hiding the process. After the toolbar is hidden or shown the
  menu bar can be away from accessibility for a moment, so `menus.applescript` retries. The
  dark mode switch is System Events' appearance preferences.
- **Quitting**: `run.sh` clicks the application menu's Quit item through System Events (which
  goes through `applicationWillTerminate:`) and kills the process if it is still there after
  10 s. Telling the app itself to `quit` would need an Automation permission for it, which
  nobody can grant over SSH.

# Driving rookparcel-gtk's windows on Linux

Scripts that use the GTK client as a user would, with no desktop: an Xvfb display, a session
D-Bus of its own, and GTK 4's accessibility (AT-SPI) to find and press its widgets. Made for the
backup checks (D109, `docs/work/backup.md`); `rpdrive.py` works for any window of the program.

| File | What it does |
|---|---|
| `session.sh` | `up DIR` starts Xvfb, a session bus and writes `DIR/env.sh` (DISPLAY, the bus, a HOME of its own in `DIR/home`, GTK's own file dialogs instead of the portal); `down DIR` stops them and that session's programs |
| `rpdrive.py` | finds widgets by role and name (`button:Next >`, `menu item:Export Backup...`, `text:~Name`) and clicks, ticks, fills, reads them; `rpdrive.py -h` lists the commands |
| `backup_e2e.sh` | File > Export/Import end to end: export with and without passwords, two refused imports and Copy Report, Add, a new profile, Replace (the restart, `before-restore-<time>` in both folders, one window left), a Replace whose restart is killed and then finished by two starts at once, and other systems' backups mapped onto a local folder. Prints PASS/FAIL per step |

## Needs

Debian 13 / Ubuntu 24.04 or later: `xvfb`, `xdotool`, `dbus` (`dbus-daemon`), `at-spi2-core`,
`gir1.2-atspi-2.0`, `python3-gi`, plus `xclip`, `zip`, `unzip` for the backup script and
ImageMagick (`import`) for screenshots.

## Run

```sh
cargo build -p rookparcel-gtk
tools/gui-drive/linux/backup_e2e.sh target/debug/rookparcel-gtk TORRENTS DATA [ZIPS]
```

`TORRENTS` holds `single.torrent`, `folder.torrent` and `small.torrent` (private, with a tracker
that never answers), `DATA` their complete data, and `ZIPS` other systems' backups (`windows.zip`,
`macos.zip`) of the same three torrents. The script starts its own session in
`~/gui-drive-e2e` (or `$GUI_DRIVE_DIR`) and stops it at the end.

By hand:

```sh
tools/gui-drive/linux/session.sh up ~/gd && . ~/gd/env.sh
target/debug/rookparcel-gtk &
D="python3 -W ignore tools/gui-drive/linux/rpdrive.py"
$D windows
$D menu File Export/Import "Export Backup..."
$D tree "frame:Export Backup"
$D click "button:Save..."; $D savefile "$HOME/out.zip"
$D shot /tmp/screen.png
tools/gui-drive/linux/session.sh down ~/gd
```

## What GTK 4's accessibility gives, and the workarounds

- Popover menu items carry no name of their own; `rpdrive.py` reads their `labelled-by` label.
  The menu bar's titles and the torrent list's rows have no action: they get a real pointer
  click at their middle (positions come from AT-SPI within the window and from xdotool for the
  window; without a window manager every window sits at 0,0). A click is held for 120 ms:
  quicker ones are lost on a notebook's tabs.
- Lists (the torrent list, the Logger) only expose their visible rows: scroll first (click a
  row, then `key ctrl+End`).
- File dialogs: `GDK_DEBUG=no-portals` keeps them GTK's own, so `openfile`/`savefile` fill in the
  location and press Open/Save/Select.
- Two programs in one run: `--pid` picks one (each profile is an application of its own on the
  bus, `io.github.balls0fsteel.Rookparcel.profile_<name>`).

## Accessibility inspection

Run `rpdrive.py dump` with the desired tab, page or dialog open. The dump includes roles, names,
focus and values and flags focusable items without names as `UNNAMED`. Inspect the parent
and children too, since composite controls can share a label. Use a disposable test profile.
Secure fields are redacted but other values can include private data. Keep dumps local.

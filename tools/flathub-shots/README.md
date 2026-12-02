# Flathub screenshots

Window screenshots of the GTK GUI as a Flatpak on a headless GNOME Shell, the way Flathub's
quality guidelines ask for them: the default GNOME look, the window's own title bar and shadow
on a transparent background, no wallpaper, at most 1000 × 700 for the window. Used for
`packaging/flatpak/screenshots/` (2026-12-02, the 1.2.96 Flatpak on the Xubuntu VM's
GNOME Shell 50).

Copy the four scripts to `~/fh/` on a Linux machine with `gnome-shell`, `flatpak` and
`python3-gi` (no X server needed), then:

```bash
(setsid nohup dbus-run-session ~/fh/shell.sh >/dev/null 2>&1 &)   # headless Shell, 1600 × 1000
export DBUS_SESSION_BUS_ADDRESS=$(cat ~/fh/bus)
gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell \
  --method org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive "<false>"
flatpak install --user Rookparcel-<version>-x86_64.flatpak
~/fh/app.sh start                    # fresh ini: Setup Guide seen, no Add dialog
~/fh/app.sh add ~/fh/t/*.torrent     # some distribution ISOs give real activity
(setsid nohup python3 -u ~/fh/rd.py > ~/fh/rd.log 2>&1 &)   # input driver
echo "click 600 405" > ~/fh/rd.fifo  # also: move X Y, drag X0 Y0 X1 Y1, key SYM [MODS], type TEXT
~/fh/app.sh shot window speed        # the focused window -> ~/fh/shots/speed.png
~/fh/app.sh shot full s1             # the whole screen with the pointer, to find coordinates
```

- `shot.py` calls `org.gnome.Shell.Screenshot`, which only answers callers that own a name on
  its allow list; the script owns `org.gnome.SettingsDaemon.MediaKeys` (no settings daemon runs
  in this session). It must not take `org.freedesktop.impl.portal.desktop.gnome`, the other
  allowed name, or the app's portal calls fail.
- `rd.py` drives the pointer and keys through `org.gnome.Mutter.RemoteDesktop` with a screen
  cast stream of `Meta-0` (needs PipeWire running for the user). Coordinates are the screen's.
- The Shell starts in the overview: leave it (`OverviewActive` false) before the first window
  shot, or `ScreenshotWindow` fails.
- A shot taken right after a click can show the frame before it; wait 2-3 s.
- To resize the window drag its bottom edge from a pixel or two below the visible frame (the
  resize area is in the shadow).
- Dark style: `gsettings set org.gnome.desktop.interface color-scheme prefer-dark` on that bus,
  shot, then set it back (the setting is the user's own dconf, shared with their desktop).
- Afterwards: `~/fh/app.sh stop`, kill `rd.py` and the Shell by PID (a `pkill -f` pattern
  over SSH matches its own shell), delete the downloaded ISOs, `flatpak uninstall --user` and
  remove `~/.var/app/io.github.balls0fsteel.Rookparcel`.
- Check each screenshot for account names, local paths and peer addresses before publishing.
  Use the Speed tab for the main window and leave the Peers tab out.

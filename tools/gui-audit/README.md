# Cut-off text audits for the GTK and Mac GUIs

The counterpart of `tools/win32-shots/capture.ps1 -Audit` for the other two native GUIs. Both
snapshot aids (`crates/gtk/src/snapshots.rs`, `crates/cocoa/src/snapshots.rs`, started by
`ROOKPARCEL_SNAPSHOTS=<folder>`) measure the texts of every visible window when the folder also
holds a file `audit`, and write `cut.txt` there: every text, over the whole run, that needs more
room than it has, at its worst:

```
window [> tab or page] | class [(how)] | need, has (px or pt) | key | text
```

`key` is the string table key whose text it is in the run's language (`Key*`: a text with its
placeholders filled in; `-`: data, or a text put together). Texts in list rows are listed only
when they are translations; a window larger than the screen (Xvfb's 1280 x 800 in the Linux
VM, the tart VM's display) is listed too, with its title as the text. The module docs say
exactly what each one measures.

The `audit` file also starts a tour once the main window is up: it opens, one after the other
and through the app's own actions (no input events, no accessibility), Preferences (every
page), Add URL, Create Torrent, the Setup Guide, the RSS Downloader and its Add Feed,
Statistics, Donate, About, the notices, Search Sources, Properties, New Label, New Tag, New
Profile, the lock's Set PIN form and the Add New Torrent dialog of a sample torrent, shows every
page of each window's notebooks, stacks and tab views, and selects the first torrent to show
every detail tab. At the end it writes `audit-done`.

## Running it

For GTK, start the Debian VM and put your wrapper `vm.sh` on PATH or set `VM_SH` to its
path. It must support `debian ssh COMMAND`. For another Linux machine, set `LINUX_HOST` to a
working SSH target instead, and keep its address, user, key and known hosts in your local SSH
configuration. The machine needs Rust, the GTK 4 and OpenSSL headers, Xvfb, D-Bus and Python 3.
The script copies tracked files with tar over SSH to `~/rp/rp-src` and reuses the machine's
build cache.

```sh
tools/gui-audit/gtk.sh OUT [LANG...]      # build in the VM, one run per language, OUT/<lang>/
python3 tools/gui-audit/merge.py OUT gtk > gtk-findings.txt
```

For Mac, start the macOS 26 VM and put your wrapper `mac_vm.sh` on PATH or set
`MAC_VM_SH` to its path. It must support `ssh COMMAND`, `push LOCAL REMOTE` and
`pull REMOTE LOCAL`.

```sh
tools/gui-audit/mac.sh OUT [LANG...]      # build here, push, one run per language (--demo 12)
python3 tools/gui-audit/merge.py OUT mac > mac-findings.txt
```

Without languages both run every `crates/frontend/lang/*.lng`. A run takes about two minutes
(GTK) or one and a half (Mac). `gtk-vm-run.sh` and `mac-vm-run.sh` are the VM halves (one
language with a fresh profile and the sample torrent from `sample_torrent.py`); `KEEP_PNG=1`
keeps the last `window-<n>.png` pictures. `merge.py` prints one line per key (or text) and
class: `platform | place | class | how many: lang(need/has) ... | key: text (worst: ...)`.

## What it cannot see

- Texts the apps draw themselves (the General tab's bars, the Pieces map, the Scheduler's day
  names, the speed graph), menus and tooltips; entries and editable text fields (user data).
- On GTK, a label a container clips without the label knowing (a fixed-size parent with
  `overflow: hidden`); on the Mac, tab views are an estimate (labels plus 24 pt a tab).
- Windows the tour does not open: the file choosers, Why Suspicious? (no held torrent), Connect
  to Remote (a second process), the closing and Auto Shutdown windows, error messages, and
  texts that depend on a state (a running download's General tab with real data, a port in
  use). GTK has no `--demo`: its list holds only the sample torrent.

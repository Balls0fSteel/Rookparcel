# Driving the macOS GUI in the background

Scripts for hand checks of `rookparcel-mac` on a Mac where someone is working: nothing comes to
the front, the keyboard and mouse are left alone, and no copy touches the real profile.

- `rpmac.sh`: builds a dev `Rookparcel.app` (`bundle`), makes portable instances (`prep`: the
  app plus a `rookparcel.ini` beside it, so the profile lives in the instance folder, named
  profiles in its `profiles/`), starts them with `open -g -n` (`start`, environment through
  `RP_ENV`), finds them by executable path (`pids`), presses menu items by accessibility
  (`menu`), quits them through their Quit item (`quit`) and prints the frontmost app (`front`),
  to check that a start or a restart did not take the focus.
- `watch-procs.sh INST SECONDS OUT`: logs the instance's processes (pid, parent, arguments)
  whenever they change, every 0.1 s: the restart after Replace this profile, and that one copy
  is left.
- `clipboard.js save|restore FILE`, `clipboard.js text`: keeps the user's pasteboard (every item
  and type) around a step that writes to it (Copy Report) and reads the text that step put there.

The windows themselves are driven with an agent's background app tools (`app_menu`,
`app_click`, `app_type`, `app_screenshot`), which act through accessibility on a window that
stays behind the user's.

## What background driving cannot do, and the test aids used instead

- The system's save and open panels: a background agent may not type a path into them or
  confirm a save whose folder it cannot read. The app's test aids answer them instead:
  `ROOKPARCEL_TEST_SAVE=<zip>` (Export Backup's save panel) and
  `ROOKPARCEL_TEST_PICK=<zip>:<folder>` (the wizard's open panel takes the file, the folder
  page's Browse the folder). Copy the zip to pick to the fixed `<zip>` path before each import.
- Secure text fields (the UI lock PIN, the proxy password): an agent does not type into them. Put
  a test secret into the instance's `rookparcel.ini` while it is stopped (for example
  `lt.proxy_password=<test value>`; a plain value is read and sealed at the next save).

## A run

```sh
T=/path/to/scratch
tools/gui-drive/macos/rpmac.sh bundle "$T/out"
tools/gui-drive/macos/rpmac.sh prep "$T/A" "$T/out/Rookparcel.app" "dir.download=$T/dl" \
    "dir.autoload=true" "dir.autoload_dir=$T/watch" "ui.whats_new_seen=<version>"
RP_ENV="ROOKPARCEL_TEST_SAVE=$T/export.zip ROOKPARCEL_TEST_PICK=$T/pick.zip:$T/dl" \
    tools/gui-drive/macos/rpmac.sh start "$T/A"
# ... drive it ...
tools/gui-drive/macos/rpmac.sh quit "$T/A"
```

Copy `.torrent` files into the autoload folder to add them without the Add dialog.

## Gotchas

- A process started again by Replace this profile keeps `--after-restore` in its arguments:
  match the new pid, not the argument, when waiting for (or killing) the restart.
- The background tools see one process of the bundle id at a time: quit the other instance (or
  profile) to look at a window of the one started second.

## Accessibility inspection

Run `rpmac.sh dump INST` with the desired tab, page or dialog open. The dump includes roles, names,
focus and values and flags focusable items without names as `UNNAMED`. Inspect the parent
and children too, since composite controls can share a label. Use a disposable test profile.
Secure fields are redacted but other values can include private data. Keep dumps local.

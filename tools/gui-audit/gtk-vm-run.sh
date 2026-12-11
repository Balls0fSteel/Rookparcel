#!/bin/bash
# Runs on the Linux VM (tools/gui-audit/gtk.sh syncs it): one audit run of rookparcel-gtk in one
# language, under Xvfb :99 with a throwaway HOME (/tmp/rph-audit) and its own session bus, as
# ~/rp/run_gui.sh does; the snapshot folder OUT holds `audit`, the sample torrent is given on
# the command line (its Add New Torrent dialog). Waits for `audit-done` (at most WAIT seconds),
# then stops the app, the bus and Xvfb.
#   gtk-vm-run.sh EXE LANG OUT [WAIT]
set -u
EXE=$1 LANG_CODE=$2 OUT=$3 WAIT=${4:-240}
export HOME=/tmp/rph-audit
pkill -x rookparcel-gtk; sleep 0.5
rm -rf "$HOME" "$OUT"
mkdir -p "$HOME/.config/rookparcel/gtk" "$HOME/dl" "$OUT"
printf 'ui.setup_guide_seen=1\nui.language=%s\n' "$LANG_CODE" > "$HOME/.config/rookparcel/gtk/rookparcel.ini"
touch "$OUT/audit"
python3 "$(dirname "$0")/sample_torrent.py" "$OUT/audit-sample.torrent"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME
pkill -f 'Xvfb :99'; sleep 0.5
Xvfb :99 -screen 0 1280x800x24 > "$OUT/xvfb.log" 2>&1 &
xvfb=$!
sleep 1
export DISPLAY=:99 GDK_BACKEND=x11 NO_AT_BRIDGE=1 GSK_RENDERER=cairo
read -r bus bus_pid < <(dbus-daemon --session --fork --print-address=1 --print-pid=1 | tr '\n' ' ')
export DBUS_SESSION_BUS_ADDRESS=$bus
ROOKPARCEL_SNAPSHOTS=$OUT nice -n 19 "$EXE" "$OUT/audit-sample.torrent" > "$OUT/app.log" 2>&1 &
app=$!
i=0
while [ ! -f "$OUT/audit-done" ] && [ $i -lt "$WAIT" ] && kill -0 $app 2>/dev/null; do sleep 1; i=$((i + 1)); done
[ -f "$OUT/audit-done" ] || echo "$LANG_CODE: no audit-done after $i s" >&2
kill $app 2>/dev/null; sleep 1; kill -9 $app 2>/dev/null
kill "$bus_pid" "$xvfb" 2>/dev/null
[ -n "${KEEP_PNG:-}" ] || rm -f "$OUT"/window-*.png
exit 0

#!/bin/sh
# Runs on the macOS VM (tools/gui-audit/mac.sh pushes it): one audit run of rookparcel-mac in
# one language with a fresh profile (HOME=/tmp/rph-audit), the snapshot folder OUT holding
# `audit` and the sample torrent; waits for `audit-done` (at most WAIT seconds), then stops it.
#   mac-vm-run.sh EXE LANG OUT [WAIT]
set -u
EXE=$1 LANG_CODE=$2 OUT=$3 WAIT=${4:-150}
H=/tmp/rph-audit
pkill -x rookparcel-mac 2>/dev/null; sleep 0.5
rm -rf "$H" "$OUT"
CFG="$H/Library/Application Support/Rookparcel/mac"
mkdir -p "$CFG" "$OUT" "$H/Downloads"
printf 'ui.setup_guide_seen=true\nui.language=%s\n' "$LANG_CODE" > "$CFG/rookparcel.ini"
touch "$OUT/audit"
[ -f "$(dirname "$0")/audit-sample.torrent" ] && cp "$(dirname "$0")/audit-sample.torrent" "$OUT/"
(cd "$H" && HOME=$H ROOKPARCEL_SNAPSHOTS=$OUT nohup nice -n 19 "$EXE" --demo 12 > "$OUT/app.log" 2>&1 &)
i=0
while [ ! -f "$OUT/audit-done" ] && [ $i -lt "$WAIT" ]; do sleep 1; i=$((i + 1)); done
[ -f "$OUT/audit-done" ] || echo "$LANG_CODE: no audit-done after $WAIT s" >&2
pkill -x rookparcel-mac 2>/dev/null; sleep 1; pkill -9 -x rookparcel-mac 2>/dev/null
[ -n "${KEEP_PNG:-}" ] || rm -f "$OUT"/window-*.png
exit 0

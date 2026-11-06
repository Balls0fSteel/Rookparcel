#!/usr/bin/env bash
# pull.sh SLICE DIR (Git Bash on Windows): copies ~/rp/SLICE/shots from the Mac VM (the
# snapshots, windows.txt, the screen pictures, app.log, script.log) into DIR.
#
#   RP_VM   SSH host alias or user@host
#   RP_KEY  optional SSH identity file (otherwise use SSH configuration)
set -euo pipefail

SLICE=${1:?usage: pull.sh SLICE DIR}
DIR=${2:?usage: pull.sh SLICE DIR}
case "$SLICE" in *[!A-Za-z0-9_-]*) echo "pull.sh: SLICE is letters, digits, - and _" >&2; exit 2;; esac
VM=${RP_VM:?set RP_VM to the SSH target of the test VM}
opts=(-o BatchMode=yes)
if [[ -n ${RP_KEY:-} ]]; then opts+=(-i "$RP_KEY"); fi

mkdir -p "$DIR"
scp -q -r "${opts[@]}" "$VM:rp/$SLICE/shots/." "$DIR/"
ls -l "$DIR"

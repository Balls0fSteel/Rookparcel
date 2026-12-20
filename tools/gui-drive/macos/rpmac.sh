#!/bin/bash
# rpmac.sh: start, drive and stop portable copies of the macOS GUI (rookparcel-mac) on a Mac
# where someone is working, without bringing anything to the front. Each "instance" is a folder
# holding Rookparcel.app and a portable rookparcel.ini beside it (so nothing goes to
# ~/Library/Application Support); several instances can run at once, each found by its own
# executable path.
#
#   rpmac.sh bundle OUT_DIR [debug|release]   build rookparcel-mac (nice, no incremental) and
#                                             make OUT_DIR/Rookparcel.app
#   rpmac.sh prep INST APP [key=value ...]    a fresh instance: INST/Rookparcel.app and
#                                             INST/rookparcel.ini (Setup Guide seen, plus lines)
#   rpmac.sh start INST [-- ARGS]             `open -g -n` it (env RP_ENV="K=V K=V" passed on);
#                                             log in INST/app.log; prints the pid
#   rpmac.sh pids INST                        the pids running INST's executable
#   rpmac.sh dump INST                        dump all windows with roles, names, focus and values
#   rpmac.sh menu INST "File" "Sub" "Item"    presses a menu item by accessibility (no focus)
#   rpmac.sh quit INST                        Quit from the app menu; kill after 30 s
#   rpmac.sh front                            the frontmost application (to check nothing
#                                             came to the front)
#   rpmac.sh ini INST [key]                   the instance's settings (or one key)
set -euo pipefail

exe() { echo "$1/Rookparcel.app/Contents/MacOS/Rookparcel"; }
pids() { pgrep -f "^$(exe "$1")( |$)" || true; }
root() { cd "$(dirname "$0")/../../.." && pwd; }

cmd=${1:?usage: rpmac.sh bundle|prep|start|pids|dump|menu|quit|front|ini ...}
shift
case "$cmd" in
bundle)
    out=${1:?OUT_DIR}; profile=${2:-debug}
    r=$(root); cd "$r"
    flags=(-p rookparcel-mac); [ "$profile" = release ] && flags+=(--release)
    CARGO_INCREMENTAL=0 nice -n 19 cargo build "${flags[@]}"
    family=$(tr -d '[:space:]' < assets/patina-icons/app-icon.txt)
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
    mkdir -p "$out"; rm -rf "$out/Rookparcel.app"
    python3 .github/scripts/macos_bundle.py native --binary "target/$profile/rookparcel-mac" \
        --icon-dir "assets/patina-icons/exports/app/$family" --app-id io.github.balls0fsteel.Rookparcel \
        --version "$version-dev.gui-drive" --extra LICENSE.md --extra THIRD-PARTY-NOTICES.md \
        --out "$out/Rookparcel.app" >/dev/null
    codesign --verify "$out/Rookparcel.app"
    echo "$out/Rookparcel.app"
    ;;
prep)
    inst=${1:?INST}; app=${2:?APP}; shift 2
    [ -z "$(pids "$inst")" ] || { echo "prep: $inst is running" >&2; exit 1; }
    rm -rf "$inst"; mkdir -p "$inst"
    cp -R "$app" "$inst/"
    { echo "ui.setup_guide_seen=true"; for l in "$@"; do echo "$l"; done; } > "$inst/rookparcel.ini"
    ;;
start)
    inst=${1:?INST}; shift; [ "${1:-}" = "--" ] && shift
    envs=(); for kv in ${RP_ENV:-}; do envs+=(--env "$kv"); done
    open -g -n ${envs[@]+"${envs[@]}"} --stdout "$inst/app.log" --stderr "$inst/app.log" \
        "$inst/Rookparcel.app" --args "$@"
    for _ in $(seq 1 50); do p=$(pids "$inst"); [ -n "$p" ] && { echo "$p"; exit 0; }; sleep 0.2; done
    echo "start: it did not start" >&2; exit 1
    ;;
pids) pids "${1:?INST}" ;;
dump)
    pid=$(pids "${1:?INST}" | head -1)
    [ -n "$pid" ] || { echo "dump: not running" >&2; exit 1; }
    nice -n 19 swift "$(dirname "$0")/dump.swift" "$pid"
    ;;
menu)
    inst=${1:?INST}; shift
    pid=$(pids "$inst" | head -1); [ -n "$pid" ] || { echo "menu: not running" >&2; exit 1; }
    # menu bar item > menu > (menu item > menu)* > menu item, by name
    s="menu bar item \"$1\" of menu bar 1"; shift
    while [ $# -gt 1 ]; do s="menu item \"$1\" of menu 1 of $s"; shift; done
    osascript -e "tell application \"System Events\" to tell (first process whose unix id is $pid) to click menu item \"$1\" of menu 1 of $s"
    ;;
quit)
    inst=${1:?INST}
    for pid in $(pids "$inst"); do
        osascript -e "tell application \"System Events\" to tell (first process whose unix id is $pid) to click last menu item of menu 1 of menu bar item 2 of menu bar 1" >/dev/null 2>&1 || true
    done
    for _ in $(seq 1 150); do [ -z "$(pids "$inst")" ] && exit 0; sleep 0.2; done
    for pid in $(pids "$inst"); do kill "$pid" || true; done
    echo "quit: killed" >&2
    ;;
front) osascript -e 'tell application "System Events" to get name of first process whose frontmost is true' ;;
ini)
    inst=${1:?INST}
    if [ -n "${2:-}" ]; then grep -a "^$2=" "$inst/rookparcel.ini" || true; else cat "$inst/rookparcel.ini"; fi
    ;;
*) echo "unknown command $cmd" >&2; exit 2 ;;
esac

#!/bin/sh
# A headless desktop for driving rookparcel-gtk: an Xvfb display, a session D-Bus (as
# dbus-run-session gives one, but kept across commands) and the accessibility bus it starts on
# demand. See README.md.
#
#   session.sh up [DIR]     start them; DIR (default ~/gui-drive) gets env.sh, the logs and a
#                           HOME of its own for the program (DIR/home)
#   session.sh down [DIR]   stop them and every rookparcel-gtk started from them
#   . DIR/env.sh            in each later shell: DISPLAY, DBUS_SESSION_BUS_ADDRESS, HOME, ...
set -eu
cmd=${1:-up}
dir=${2:-$HOME/gui-drive}
mkdir -p "$dir"
dir=$(cd "$dir" && pwd)
case $cmd in
  up)
    [ -f "$dir/env.sh" ] && { echo "already up: $dir/env.sh (session.sh down first)"; exit 0; }
    n=77
    while [ -e /tmp/.X11-unix/X$n ]; do n=$((n + 1)); done
    Xvfb ":$n" -screen 0 1600x1000x24 -nolisten tcp >"$dir/xvfb.log" 2>&1 &
    echo $! >"$dir/xvfb.pid"
    i=0
    until [ -e /tmp/.X11-unix/X$n ]; do i=$((i + 1)); [ $i -gt 50 ] && exit 1; sleep 0.1; done
    # the bus's own environment: the program's HOME and XDG folders, so D-Bus-activated
    # helpers (the accessibility bus, portals) agree with it
    mkdir -p "$dir/home" "$dir/runtime"
    chmod 700 "$dir/runtime"
    env HOME="$dir/home" XDG_RUNTIME_DIR="$dir/runtime" DISPLAY=":$n" \
      dbus-daemon --session --fork --print-address=1 --print-pid=1 >"$dir/bus.txt"
    addr=$(sed -n 1p "$dir/bus.txt")
    pid=$(sed -n 2p "$dir/bus.txt")
    echo "$pid" >"$dir/bus.pid"
    cat >"$dir/env.sh" <<EOF
export DISPLAY=:$n
export DBUS_SESSION_BUS_ADDRESS='$addr'
export HOME='$dir/home'
export XDG_RUNTIME_DIR='$dir/runtime'
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME
# GTK 4 talks AT-SPI by itself; nothing may switch it off
unset NO_AT_BRIDGE
export GTK_A11Y=atspi
# no portal: the file pickers are GTK's own dialogs, which the driver can fill in
export GDK_DEBUG=no-portals
export GTK_USE_PORTAL=0
export GUI_DRIVE_DIR='$dir'
EOF
    echo "up: DISPLAY=:$n, . $dir/env.sh"
    ;;
  down)
    # this session's programs only (their environment names it)
    for p in $(pgrep -x rookparcel-gtk); do
      tr '\0' '\n' </proc/"$p"/environ 2>/dev/null | grep -qx "GUI_DRIVE_DIR=$dir" && kill "$p"
    done
    sleep 2
    for f in bus.pid xvfb.pid; do
      [ -f "$dir/$f" ] && kill "$(cat "$dir/$f")" 2>/dev/null || true
      rm -f "$dir/$f"
    done
    rm -f "$dir/env.sh"
    echo down
    ;;
  *) sed -n '2,10p' "$0"; exit 2 ;;
esac

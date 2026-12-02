#!/bin/bash
# app.sh start | add FILE... | shot window|full NAME | stop  -- Rookparcel Flatpak on the headless GNOME Shell
export DBUS_SESSION_BUS_ADDRESS=$(cat ~/fh/bus) WAYLAND_DISPLAY=fh-wl XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=GNOME LANG=en_US.UTF-8
unset DISPLAY
APP=io.github.balls0fsteel.Rookparcel
CFG=~/.var/app/$APP/config/rookparcel/gtk
case "$1" in
start)
  mkdir -p $CFG
  [ -f $CFG/rookparcel.ini ] || printf 'ui.setup_guide_seen=true\nui.show_add_dialog=false\n' > $CFG/rookparcel.ini
  setsid nohup flatpak run $APP > ~/fh/app.log 2>&1 < /dev/null &
  sleep 6; pgrep -af rookparcel-gtk | head -2 ;;
add) shift; for f in "$@"; do flatpak run $APP "$f" >> ~/fh/app.log 2>&1; sleep 1; done ;;
shot) mkdir -p ~/fh/shots; python3 ~/fh/shot.py "$2" ~/fh/shots/"$3".png ;;
stop) flatpak kill $APP ;;
esac

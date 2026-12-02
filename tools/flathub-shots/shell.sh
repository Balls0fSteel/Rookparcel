#!/bin/bash
# Headless GNOME Shell for the Flathub screenshots; start it as: dbus-run-session ~/fh/shell.sh
export LANG=en_US.UTF-8 XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=GNOME
echo "$DBUS_SESSION_BUS_ADDRESS" > ~/fh/bus
gnome-shell --headless --wayland --no-x11 --virtual-monitor 1600x1000 --debug-control --wayland-display=fh-wl > ~/fh/shell.log 2>&1

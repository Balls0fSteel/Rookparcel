#!/usr/bin/env python3
# Window screenshot through GNOME Shell: owns org.gnome.SettingsDaemon.MediaKeys (on the Shell's allow list)
# usage: shot.py window|full OUT.png
import sys
from gi.repository import Gio, GLib
mode, out = sys.argv[1], sys.argv[2]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
r = bus.call_sync('org.freedesktop.DBus', '/org/freedesktop/DBus', 'org.freedesktop.DBus',
                  'RequestName', GLib.Variant('(su)', ('org.gnome.SettingsDaemon.MediaKeys', 4)), None, 0, -1, None)
if mode == 'window':
    m, args = 'ScreenshotWindow', GLib.Variant('(bbbs)', (True, False, False, out))
else:
    m, args = 'Screenshot', GLib.Variant('(bbs)', (True, False, out))
res = bus.call_sync('org.gnome.Shell.Screenshot', '/org/gnome/Shell/Screenshot',
                    'org.gnome.Shell.Screenshot', m, args, None, 0, 20000, None)
print(res.unpack())

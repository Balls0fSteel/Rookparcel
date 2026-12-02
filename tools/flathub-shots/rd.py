#!/usr/bin/env python3
# Input driver for the headless GNOME Shell via org.gnome.Mutter.RemoteDesktop.
# Runs as a daemon reading lines from ~/fh/rd.fifo:
#   move X Y | drag X0 Y0 X1 Y1 | click X Y [button] | key KEYSYM(hex or name) [mods...] | type TEXT | scroll X Y DY
import os, sys, time
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
def call(dest, path, iface, m, args=None, rt=None):
    return bus.call_sync(dest, path, iface, m, args, rt, 0, 10000, None).unpack()
RD, SC = 'org.gnome.Mutter.RemoteDesktop', 'org.gnome.Mutter.ScreenCast'
rdpath, = call(RD, '/org/gnome/Mutter/RemoteDesktop', RD, 'CreateSession')
sid = call(RD, rdpath, 'org.freedesktop.DBus.Properties', 'Get', GLib.Variant('(ss)', (RD + '.Session', 'SessionId')))[0]
scpath, = call(SC, '/org/gnome/Mutter/ScreenCast', SC, 'CreateSession',
               GLib.Variant('(a{sv})', ({'remote-desktop-session-id': GLib.Variant('s', sid)},)))
stream, = call(SC, scpath, SC + '.Session', 'RecordMonitor', GLib.Variant('(sa{sv})', ('Meta-0', {})))
call(RD, rdpath, RD + '.Session', 'Start')
time.sleep(1)
S = RD + '.Session'
def kc(name):
    return int(name, 16) if name.startswith('0x') else Gdk_keyval(name)
def Gdk_keyval(name):
    import gi; gi.require_version('Gdk', '4.0'); from gi.repository import Gdk
    return Gdk.keyval_from_name(name)
def key(sym, down):
    call(RD, rdpath, S, 'NotifyKeyboardKeysym', GLib.Variant('(ub)', (sym, down)))
def move(x, y):
    call(RD, rdpath, S, 'NotifyPointerMotionAbsolute', GLib.Variant('(sdd)', (stream, float(x), float(y))))
fifo = os.path.expanduser('~/fh/rd.fifo')
if not os.path.exists(fifo): os.mkfifo(fifo)
print('ready', stream, flush=True)
while True:
    with open(fifo) as f:
        for line in f:
            p = line.split()
            if not p: continue
            try:
                if p[0] == 'move': move(p[1], p[2])
                elif p[0] == 'click':
                    move(p[1], p[2]); time.sleep(0.15)
                    b = {'1': 0x110, '3': 0x111}[p[3] if len(p) > 3 else '1']
                    call(RD, rdpath, S, 'NotifyPointerButton', GLib.Variant('(ib)', (b, True))); time.sleep(0.08)
                    call(RD, rdpath, S, 'NotifyPointerButton', GLib.Variant('(ib)', (b, False)))
                elif p[0] == 'drag':
                    x0, y0, x1, y1 = map(float, p[1:5]); move(x0, y0); time.sleep(0.2)
                    call(RD, rdpath, S, 'NotifyPointerButton', GLib.Variant('(ib)', (0x110, True))); time.sleep(0.2)
                    for i in range(1, 11):
                        move(x0 + (x1 - x0) * i / 10, y0 + (y1 - y0) * i / 10); time.sleep(0.05)
                    time.sleep(0.2)
                    call(RD, rdpath, S, 'NotifyPointerButton', GLib.Variant('(ib)', (0x110, False)))
                elif p[0] == 'key':
                    mods = [kc(m) for m in p[2:]]
                    for m in mods: key(m, True)
                    s = kc(p[1]); key(s, True); key(s, False)
                    for m in reversed(mods): key(m, False)
                elif p[0] == 'type':
                    for ch in line.split(' ', 1)[1].rstrip('\n'):
                        s = Gdk_keyval(ch) if ch.isalnum() else ord(ch)
                        key(s, True); key(s, False); time.sleep(0.02)
                elif p[0] == 'scroll':
                    move(p[1], p[2]); time.sleep(0.1)
                    call(RD, rdpath, S, 'NotifyPointerAxisDiscrete', GLib.Variant('(ui)', (0, int(p[3]))))
                print('ok', line.strip(), flush=True)
            except Exception as e:
                print('err', line.strip(), e, flush=True)
            time.sleep(0.2)

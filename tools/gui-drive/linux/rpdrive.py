#!/usr/bin/env python3
"""Drives rookparcel-gtk's windows through AT-SPI (GTK 4's accessibility), as a user would.

Run inside session.sh's desktop (`. DIR/env.sh` first). Every command finds widgets by their
accessible role and name (the label the user reads, mnemonic underscores left out), waits for
them up to --timeout seconds, and acts through AT-SPI's actions; keys and typing go through
xdotool to the focused window.

    rpdrive.py [--app NAME] [--pid PID] [--timeout S] COMMAND ARGS...

    dump [ROLE:NAME]          accessibility audit, with focusable unnamed controls flagged
    tree [ROLE:NAME]          print the application's tree (or one widget's)
    windows                   the application's windows
    wait ROLE:NAME            until such a widget is showing
    gone ROLE:NAME            until no such widget is showing
    click ROLE:NAME           the widget's first action (click, activate, press, toggle)
    press ROLE:NAME           a pointer click in its middle (rows, which have no action)
    rpress ROLE:NAME          the same with the right button (context menus)
    menu NAME NAME...         open the menu bar's menu NAME, then its items, in order
    check ROLE:NAME [on|off]  set a check box (or print its state without on/off)
    focus ROLE:NAME           give it the keyboard focus
    settext ROLE:NAME TEXT    replace an entry's text (EditableText, else select-all + typing)
    text ROLE:NAME            print a widget's text (a text view's, a label's name)
    key KEYS...               xdotool key to the focused window (ctrl+l, Return, Escape)
    type TEXT                 xdotool type
    shot FILE                 a screenshot of the whole display (ImageMagick's import)
    savefile PATH [BUTTON]    a GTK Save dialog is up: PATH in its Name field, then Save (or BUTTON)
    openfile PATH [BUTTON]    an Open (or folder) dialog: ctrl+L, PATH, then Open (or BUTTON)

ROLE:NAME: ROLE is AT-SPI's role name with spaces ("button", "check box", "menu item",
"label", "text", "radio button", "dialog", "frame"), or * for any; NAME is matched exactly,
or as a substring when it starts with ~. Several matches: the first showing one in tree order,
or the Nth with ROLE:NAME#N.
"""

import argparse
import os
import subprocess
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

TIMEOUT = 20.0


def label_text(acc):
    """A label's text: its name, else its Text (a labelled-by target can come with neither role
    nor name)."""
    name = acc.get_name() or ""
    if name:
        return name
    ti = acc.get_text_iface()
    return Atspi.Text.get_text(ti, 0, -1) if ti is not None else ""


def name_of(acc):
    """The accessible name, else what its labelled-by relation points at (GTK 4's popover menu
    items name themselves only that way)."""
    name = acc.get_name() or ""
    if name:
        return name
    try:
        for r in acc.get_relation_set():
            if r.get_relation_type() == Atspi.RelationType.LABELLED_BY:
                parts = [label_text(r.get_target(i)) for i in range(r.get_n_targets())]
                return " ".join(p for p in parts if p)
    except Exception:
        pass
    return ""


def clean(name):
    return (name or "").replace("_", "").replace("\u2026", "...").strip()


def spec_parts(spec):
    role, _, name = spec.partition(":")
    nth = 0
    if "#" in name and name.rsplit("#", 1)[1].isdigit():
        name, n = name.rsplit("#", 1)
        nth = int(n)
    return role.strip(), name, nth


def matches(acc, role, name):
    try:
        if role != "*" and acc.get_role_name() != role:
            return False
        have = clean(name_of(acc))
    except Exception:
        return False
    want = clean(name)
    if want.startswith("~"):
        return want[1:].lower() in have.lower()
    return have == want


def showing(acc):
    try:
        st = acc.get_state_set()
        return st.contains(Atspi.StateType.SHOWING) or st.contains(Atspi.StateType.VISIBLE)
    except Exception:
        return False


def walk(acc, depth=0, limit=60):
    """Every descendant (with its depth), tree order; hidden subtrees are skipped."""
    yield acc, depth
    if depth >= limit:
        return
    try:
        n = acc.get_child_count()
    except Exception:
        return
    for i in range(n):
        try:
            c = acc.get_child_at_index(i)
        except Exception:
            continue
        if c is None:
            continue
        if depth > 0 and not showing(c):
            continue
        yield from walk(c, depth + 1, limit)


class Driver:
    def __init__(self, app, pid, timeout):
        self.app_name = app
        self.pid = pid
        self.timeout = timeout

    def apps(self):
        desk = Atspi.get_desktop(0)
        out = []
        for i in range(desk.get_child_count()):
            a = desk.get_child_at_index(i)
            if a is None:
                continue
            try:
                if self.pid and a.get_process_id() != self.pid:
                    continue
                if not self.pid and self.app_name and self.app_name.lower() not in (a.get_name() or "").lower():
                    continue
            except Exception:
                continue
            out.append(a)
        return out

    def find_all(self, spec):
        role, name, _ = spec_parts(spec)
        found = []
        for a in self.apps():
            for acc, _ in walk(a):
                if acc is not a and matches(acc, role, name) and showing(acc):
                    found.append(acc)
        return found

    def find(self, spec, timeout=None):
        _, _, nth = spec_parts(spec)
        deadline = time.time() + (self.timeout if timeout is None else timeout)
        while True:
            found = self.find_all(spec)
            if len(found) > nth:
                return found[nth]
            if time.time() > deadline:
                raise SystemExit(f"not found: {spec}")
            time.sleep(0.25)

    def act(self, acc):
        try:
            ai = acc.get_action_iface()
        except Exception:
            ai = None
        if ai is not None:
            n = Atspi.Action.get_n_actions(ai)
            names = [Atspi.Action.get_action_name(ai, i) for i in range(n)]
            for want in ("click", "activate", "press", "toggle", "open", "select"):
                if want in names:
                    Atspi.Action.do_action(ai, names.index(want))
                    return
            if n:
                Atspi.Action.do_action(ai, 0)
                return
        # no action (the menu bar's titles, rows): a pointer click
        if acc.get_component_iface() is not None:
            mouse_click(acc)
            return
        raise SystemExit(f"no action on {acc.get_role_name()}:{acc.get_name()}")


def toplevel(acc):
    """The window (frame, dialog, window) holding acc."""
    a = acc
    while a is not None:
        try:
            if a.get_role_name() in ("frame", "dialog", "window", "alert", "file chooser"):
                return a
            a = a.get_parent()
        except Exception:
            return None
    return None


def window_origin(win):
    """Where the window is on the screen: GTK 4 gives positions within its window only, so the X
    window of that title is asked (xdotool)."""
    title = win.get_name() or ""
    r = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "^" + re_escape(title) + "$"],
                       capture_output=True, text=True)
    for wid in r.stdout.split():
        g = subprocess.run(["xdotool", "getwindowgeometry", "--shell", wid], capture_output=True, text=True)
        v = dict(line.split("=", 1) for line in g.stdout.split() if "=" in line)
        return int(v.get("X", 0)), int(v.get("Y", 0))
    return 0, 0


def re_escape(s):
    import re
    return re.escape(s)


def mouse_click(acc, button=1, double=False):
    """A real pointer click in the middle of the widget."""
    e = Atspi.Component.get_extents(acc.get_component_iface(), Atspi.CoordType.WINDOW)
    win = toplevel(acc)
    ox, oy = window_origin(win) if win is not None else (0, 0)
    x, y = ox + e.x + max(e.width // 2, 1), oy + e.y + max(e.height // 2, 1)
    # a press held for a moment: a quick click is lost on some widgets (a notebook's tabs)
    subprocess.run(["xdotool", "mousemove", "--sync", str(x), str(y)], check=True)
    for _ in range(2 if double else 1):
        subprocess.run(["xdotool", "mousedown", str(button)], check=True)
        time.sleep(0.12)
        subprocess.run(["xdotool", "mouseup", str(button)], check=True)
        time.sleep(0.05)
    time.sleep(0.3)


def key(*keys):
    subprocess.run(["xdotool", "key", "--clearmodifiers", *keys], check=True)
    time.sleep(0.2)


def typ(text):
    subprocess.run(["xdotool", "type", "--delay", "8", "--", text], check=True)
    time.sleep(0.2)


def describe(acc, depth, audit=False):
    try:
        role = acc.get_role_name()
        name = name_of(acc)
        st = acc.get_state_set()
        flags = [s for s, t in (("checked", Atspi.StateType.CHECKED), ("sensitive", Atspi.StateType.SENSITIVE),
                                ("focused", Atspi.StateType.FOCUSED)) if st.contains(t)]
        extra = ""
        ti = acc.get_text_iface()
        if audit:
            if st.contains(Atspi.StateType.FOCUSABLE):
                flags.append("focusable")
                if not name.strip():
                    flags.append("UNNAMED")
            if role == "password text":
                extra = " = [protected]"
            elif (vi := acc.get_value_iface()) is not None:
                extra = f" = {Atspi.Value.get_current_value(vi)!r}"
            elif ti is not None:
                extra = " = " + repr(Atspi.Text.get_text(ti, 0, min(200, Atspi.Text.get_character_count(ti))))
            elif st.contains(Atspi.StateType.CHECKABLE):
                extra = " = " + str(st.contains(Atspi.StateType.CHECKED))
            if description := acc.get_description():
                extra += f" description={description!r}"
        elif ti is not None and role in ("text", "entry", "terminal"):
            extra = " = " + repr(text_of(acc)[:200])
        return f"{'  ' * depth}{role}: {name!r} [{','.join(flags)}]{extra}"
    except Exception as e:  # a widget that went away
        return f"{'  ' * depth}? {e}"


def text_of(acc):
    ti = acc.get_text_iface()
    if ti is not None:
        return Atspi.Text.get_text(ti, 0, Atspi.Text.get_character_count(ti))
    return acc.get_name() or ""


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--app", default="rookparcel")
    p.add_argument("--pid", type=int, default=0)
    p.add_argument("--timeout", type=float, default=TIMEOUT)
    p.add_argument("command")
    p.add_argument("args", nargs="*")
    o = p.parse_args()
    d = Driver(o.app, o.pid, o.timeout)
    c, a = o.command, o.args

    if c in ("tree", "dump"):
        roots = [d.find(a[0])] if a else d.apps()
        for r in roots:
            for acc, depth in walk(r):
                print(describe(acc, depth, audit=c == "dump"))
    elif c == "windows":
        for app in d.apps():
            print(f"app {app.get_name()!r} pid {app.get_process_id()}")
            for i in range(app.get_child_count()):
                w = app.get_child_at_index(i)
                print("  " + describe(w, 0))
    elif c == "wait":
        d.find(a[0])
    elif c == "gone":
        deadline = time.time() + o.timeout
        while d.find_all(a[0]):
            if time.time() > deadline:
                raise SystemExit(f"still there: {a[0]}")
            time.sleep(0.25)
    elif c == "click":
        d.act(d.find(a[0]))
    elif c == "menu":
        # the menu bar's titles are "menu item"s too; the popover's entries come after
        # a press right after a window closed can be lost: the item not showing within a few
        # seconds presses the one before it again
        prev = None
        for name in a:
            try:
                acc = d.find(f"menu item:{name}", timeout=3)
            except SystemExit:
                if prev is None:
                    raise
                d.act(d.find(prev))
                time.sleep(0.4)
                acc = d.find(f"menu item:{name}")
            d.act(acc)
            prev = f"menu item:{name}"
            time.sleep(0.4)
    elif c == "press":
        mouse_click(d.find(a[0]))
    elif c == "rpress":
        mouse_click(d.find(a[0]), button=3)
    elif c == "check":
        acc = d.find(a[0])
        on = acc.get_state_set().contains(Atspi.StateType.CHECKED)
        if len(a) > 1:
            want = a[1] == "on"
            if on != want:
                d.act(acc)
                time.sleep(0.2)
        else:
            print("on" if on else "off")
    elif c == "focus":
        acc = d.find(a[0])
        Atspi.Component.grab_focus(acc.get_component_iface())
    elif c == "settext":
        acc = d.find(a[0])
        et = acc.get_editable_text_iface()
        if et is not None and Atspi.EditableText.set_text_contents(et, a[1]):
            return
        Atspi.Component.grab_focus(acc.get_component_iface())
        key("ctrl+a")
        typ(a[1])
    elif c == "text":
        print(text_of(d.find(a[0])))
    elif c == "key":
        key(*a)
    elif c == "type":
        typ(a[0])
    elif c == "shot":
        subprocess.run(["import", "-window", "root", a[0]], check=True)
    elif c in ("savefile", "openfile"):
        # GTK's own file dialog (session.sh turns the portal off): the path goes into its
        # location entry (Open: shown with ctrl+L; Save: the Name field takes a whole path)
        path = a[0]
        dlg = d.find("dialog:~")
        title = dlg.get_name() or ""
        wid = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "^" + re_escape(title) + "$"],
                             capture_output=True, text=True).stdout.split()
        if wid:
            subprocess.run(["xdotool", "windowfocus", "--sync", wid[0]], check=False)
        if c == "openfile":
            key("ctrl+l")
            time.sleep(0.4)
            entry = next(acc for acc, _ in walk(dlg) if acc.get_role_name() == "text"
                         and acc.get_state_set().contains(Atspi.StateType.FOCUSED))
        else:
            entry = d.find("text:Name:")
        Atspi.EditableText.set_text_contents(entry.get_editable_text_iface(), path)
        time.sleep(0.3)
        button = a[1] if len(a) > 1 else ("Open" if c == "openfile" else "Save")
        d.act(next(acc for acc, _ in walk(dlg) if acc.get_role_name() == "button"
                   and clean(name_of(acc)) == button))
    else:
        p.print_help()
        sys.exit(2)


if __name__ == "__main__":
    main()

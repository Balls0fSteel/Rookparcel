"""End-to-end check of Auto Shutdown for one torrent in rookparcel-nox (issue #44, D116, D117).

With ROOKPARCEL_POWER_DRY_RUN set no power action is made; nox says what it would have done.
Each action has its own nox, all at once (about 45 s): add a torrent whose file is missing,
choose the action before its first check, wait until it downloads, put the file there and check
it again. The countdown must run and the action must be carried out, not only announced. Quit
and Shut Down end nox, and the next start says why, once.

    python3 when_done.py <rookparcel-nox> [work folder]

Standby, Hibernate and Shut Down are offered only where the system allows them without a
password (Linux with logind, usually as root; Windows); elsewhere only Quit is checked.
"""
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor

NOX = os.path.abspath(sys.argv[1])
HERE = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else tempfile.mkdtemp(prefix="rp-done-e2e-")
PW = "e2e-when-done"
FORM = "application/x-www-form-urlencoded"
FLAGS = (0x40 | 0x08000000) if os.name == "nt" else 0  # IDLE_PRIORITY_CLASS | CREATE_NO_WINDOW


class Nox:
    def __init__(self, name, n):
        self.web, self.port = 19050 + n, 19550 + n
        self.dir = os.path.join(HERE, name)
        self.save = os.path.join(self.dir, "data")
        self.log = os.path.join(self.dir, "nox.log")
        os.makedirs(self.save, exist_ok=True)
        self.proc = self.cookie = None

    def start(self):
        env = dict(os.environ, ROOKPARCEL_POWER_DRY_RUN="1", ROOKPARCEL_LANG="en")
        with open(self.log, "ab") as out:
            self.proc = subprocess.Popen(
                [NOX, "run", "--state-dir", self.dir, "--config-dir", self.dir, "--save", self.save,
                 "--listen", f"127.0.0.1:{self.port}", "--webui", f"127.0.0.1:{self.web}",
                 "--webui-pass", PW, "--no-update-check"],
                stdin=subprocess.PIPE, stdout=out, stderr=out, env=env, creationflags=FLAGS)
        login = urllib.parse.urlencode({"username": "admin", "password": PW}).encode()
        for _ in range(100):
            try:
                self.cookie = self.req("/api/v2/auth/login", login, FORM)[1]["Set-Cookie"].split(";")[0]
                return
            except OSError:
                time.sleep(0.2)
        raise AssertionError("nox did not come up")

    def quit(self):
        self.proc.stdin.write(b"q\n")
        self.proc.stdin.flush()
        self.proc.wait(timeout=30)

    def req(self, path, body=None, ctype="application/json"):
        base = f"http://127.0.0.1:{self.web}"
        h = {"X-Requested-With": "Rookparcel", "Origin": base, "Content-Type": ctype}
        if self.cookie:
            h["Cookie"] = self.cookie
        r = urllib.request.Request(base + path, data=body, method="GET" if body is None else "POST", headers=h)
        with urllib.request.urlopen(r, timeout=20) as resp:
            return resp.read().decode(), resp.headers

    def text(self, at=0):
        with open(self.log, encoding="utf-8", errors="replace") as f:
            return f.read()[at:]

    def state(self):
        ts = json.loads(self.req("/api/v2/torrents/info")[0])
        return ts[0]["state"] if ts else ""


def until(what, f, secs=45):
    end = time.time() + secs
    while time.time() < end:
        if f():
            return
        time.sleep(0.2)
    raise AssertionError(what)


def bstr(b):
    return str(len(b)).encode() + b":" + b


def torrent(name, data):
    pieces = b"".join(hashlib.sha1(data[i:i + 16384]).digest() for i in range(0, len(data), 16384))
    info = (b"d6:lengthi%de4:name" % len(data) + bstr(name.encode()) + b"12:piece lengthi16384e6:pieces"
            + bstr(pieces) + b"e")
    return b"d4:info" + info + b"e", hashlib.sha1(info).hexdigest()


def check(action, nox):
    name, data = action + ".bin", os.urandom(200_000)
    meta, h = torrent(name, data)
    b = "e2e-boundary"
    body = (f'--{b}\r\nContent-Disposition: form-data; name="torrents"; filename="t.torrent"\r\n'
            "Content-Type: application/x-bittorrent\r\n\r\n").encode() + meta + f"\r\n--{b}--\r\n".encode()
    nox.start()
    nox.req("/api/v2/torrents/add", body, f"multipart/form-data; boundary={b}")
    until("the torrent is listed", nox.state)
    try:
        nox.req("/pa/torrents/when-done", json.dumps({"ids": [h], "action": action}).encode())
    except urllib.error.HTTPError as e:
        if e.code == 409 and action != "quit":
            return "SKIP (not offered on this computer)"
        raise
    until("it downloads", lambda: nox.state() in ("stalledDL", "downloading"))
    time.sleep(2)  # nox looks once a second
    with open(os.path.join(nox.save, name), "wb") as f:
        f.write(data)
    nox.req("/api/v2/torrents/recheck", f"hashes={h}".encode(), FORM)
    until("the countdown", lambda: "in 30 s" in nox.text(), 15)
    if action in ("quit", "shutdown"):
        nox.proc.wait(timeout=60)
    if action != "quit":
        until("the action is carried out", lambda: "ROOKPARCEL_POWER_DRY_RUN" in nox.text())
    if action in ("quit", "shutdown"):
        for told in (True, False):
            at = len(nox.text())
            nox.start()
            time.sleep(2)
            assert (f"when done: {name}" in nox.text(at)) == told, f"the next start's line, expected: {told}"
            nox.quit()
    return "PASS"


def run(n, action):
    nox = Nox(action, n)
    try:
        return check(action, nox)
    except Exception as e:  # noqa: BLE001
        return f"FAIL {e!r}\n{nox.text()[-1500:]}"
    finally:
        if nox.proc and nox.proc.poll() is None:
            nox.proc.kill()


ACTIONS = ("quit", "shutdown", "standby", "hibernate")
with ThreadPoolExecutor(len(ACTIONS)) as pool:
    results = list(pool.map(run, range(len(ACTIONS)), ACTIONS))
for a, r in zip(ACTIONS, results):
    print(a + ":", r)
sys.exit(any(r.startswith("FAIL") for r in results))

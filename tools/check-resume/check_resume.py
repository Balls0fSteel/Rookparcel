"""D83 end to end: a check that hashes the files continues where it stopped (issue #5).

A torrent of generated data is imported from a made-up qBittorrent BT_backup folder (imports
never trust the other client's pieces, so its files are hashed, as in a migration). The check
is interrupted one of several ways, rookparcel-nox is started again, and the run measures what
the second process read and what it found.

    python check_resume.py prepare WORK --gb 8 --files 6 [--nox NOX]
    python check_resume.py case WORK CASE --nox NOX [--rate MB] [--after S]
    python check_resume.py reboot-before WORK --nox NOX --unit UNIT [--rate MB] [--after S]
    python check_resume.py reboot-after WORK --nox NOX --unit UNIT

CASE: stop (Stop and Start through the Web UI), quit (a clean exit: `q` on stdin), kill (the
process killed: Windows TerminateProcess, Unix SIGKILL), tamper (a clean exit, then a file of
the checked part touched and one byte of the unchecked part changed). `reboot-before` starts
nox as the systemd unit UNIT, waits, and reboots; `reboot-after` (run after the boot, with the
unit started by systemd) finishes the measurement.

`--rate` caps the check (MB/s) so the interruption comes mid-check; `--after` is how long the
first run checks (at least 70 s for kill and reboot: the progress is saved once a minute).
Prints PASS/FAIL lines and writes WORK/result-<case>.json. Python standard library only; low
priority, no windows.
"""
import argparse
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import time
import urllib.parse
import urllib.request

WIN = os.name == "nt"
PW = "check-resume-pw"
WEB = 18431
PEER = 18432
NAME = "checkdata"
LOW = (0x00004000 | 0x08000000) if WIN else 0  # BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW
results = []


def note(ok, what, detail=""):
    results.append({"ok": bool(ok), "what": what, "detail": str(detail)})
    print(("PASS " if ok else "FAIL ") + what + (": " + str(detail) if detail != "" else ""), flush=True)


# ---- bencoding ---------------------------------------------------------------------------

def benc(v):
    if isinstance(v, int):
        return b"i%de" % v
    if isinstance(v, str):
        v = v.encode()
    if isinstance(v, bytes):
        return b"%d:%s" % (len(v), v)
    if isinstance(v, list):
        return b"l" + b"".join(benc(x) for x in v) + b"e"
    if isinstance(v, dict):
        items = sorted((k.encode() if isinstance(k, str) else k, x) for k, x in v.items())
        return b"d" + b"".join(benc(k) + benc(x) for k, x in items) + b"e"
    raise TypeError(type(v))


def bdec(b, i=0):
    c = b[i:i + 1]
    if c == b"i":
        j = b.index(b"e", i)
        return int(b[i + 1:j]), j + 1
    if c in (b"l", b"d"):
        i += 1
        out = [] if c == b"l" else {}
        while b[i:i + 1] != b"e":
            if c == b"l":
                v, i = bdec(b, i)
                out.append(v)
            else:
                k, i = bdec(b, i)
                v, i = bdec(b, i)
                out[k] = v
        return out, i + 1
    j = b.index(b":", i)
    n = int(b[i:j])
    return b[j + 1:j + 1 + n], j + 1 + n


def info_span(t):
    """The info dictionary's bytes in a .torrent, for its hash."""
    assert t[:1] == b"d"
    i = 1
    while t[i:i + 1] != b"e":
        k, i = bdec(t, i)
        start = i
        _, i = bdec(t, i)
        if k == b"info":
            return t[start:i]
    raise ValueError("no info")


# ---- the process -------------------------------------------------------------------------

def read_bytes(pid):
    """Bytes the process read (cached or not): Linux rchar, Windows ReadTransferCount."""
    if WIN:
        import ctypes
        from ctypes import wintypes

        class IO(ctypes.Structure):
            _fields_ = [(n, ctypes.c_ulonglong) for n in (
                "ReadOperationCount", "WriteOperationCount", "OtherOperationCount",
                "ReadTransferCount", "WriteTransferCount", "OtherTransferCount")]
        k = ctypes.windll.kernel32
        k.OpenProcess.restype = wintypes.HANDLE
        h = k.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            return None
        io = IO()
        ok = k.GetProcessIoCounters(wintypes.HANDLE(h), ctypes.byref(io))
        k.CloseHandle(wintypes.HANDLE(h))
        return io.ReadTransferCount if ok else None
    try:
        with open(f"/proc/{pid}/io") as f:
            for line in f:
                if line.startswith("rchar:"):
                    return int(line.split()[1])
    except OSError:
        return None


class Api:
    def __init__(self):
        self.cookie = None

    def call(self, path, data=None, json_body=None, timeout=10):
        url = f"http://127.0.0.1:{WEB}{path}"
        headers = {"Referer": f"http://127.0.0.1:{WEB}/"}
        body = None
        if json_body is not None:
            body = json.dumps(json_body).encode()
            headers["Content-Type"] = "application/json"
            headers["X-Requested-With"] = "Rookparcel"  # the native commands' CSRF header
        elif data is not None:
            body = urllib.parse.urlencode(data).encode()
            headers["Content-Type"] = "application/x-www-form-urlencoded"
        if self.cookie:
            headers["Cookie"] = self.cookie
        req = urllib.request.Request(url, data=body, headers=headers, method="POST" if body is not None else "GET")
        with urllib.request.urlopen(req, timeout=timeout) as r:
            sc = r.headers.get("Set-Cookie")
            if sc:
                self.cookie = sc.split(";")[0]
            return r.read()

    def login(self, deadline=60):
        end = time.time() + deadline
        while time.time() < end:
            try:
                if self.call("/api/v2/auth/login", {"username": "admin", "password": PW}) == b"Ok.":
                    return True
            except OSError:
                pass
            time.sleep(0.5)
        return False

    def torrent(self):
        rows = json.loads(self.call("/api/v2/torrents/info"))
        return rows[0] if rows else None


def nox_args(nox, work, extra=(), import_=True):
    imp = ["--import", "qbittorrent", "--import-dir", os.path.join(work, "BT_backup")] if import_ else []
    return [nox, "run", "--state-dir", os.path.join(work, "state"), "--save", os.path.join(work, "data"),
            "--listen", f"127.0.0.1:{PEER}", "--webui", f"127.0.0.1:{WEB}", "--webui-pass", PW,
            "--no-update-check", *imp, *extra]


class Nox:
    def __init__(self, nox, work, tag, import_=True):
        self.args = nox_args(nox, work, import_=import_)
        self.log_path = os.path.join(work, f"nox-{tag}.log")
        self.proc = None
        self.api = Api()

    def start(self):
        self.log = open(self.log_path, "ab")
        kw = {"creationflags": LOW} if WIN else {"preexec_fn": lambda: os.nice(19)}
        self.proc = subprocess.Popen(self.args, stdin=subprocess.PIPE, stdout=self.log, stderr=subprocess.STDOUT,
                                     cwd=os.path.dirname(self.log_path), **kw)
        if not self.api.login():
            raise SystemExit("nox did not answer: see " + self.log_path)

    def quit(self, timeout=120):
        self.proc.stdin.write(b"q\n")
        self.proc.stdin.flush()
        self.proc.wait(timeout)
        self.log.close()

    def kill(self):
        if WIN:
            self.proc.kill()  # TerminateProcess: nothing is saved
        else:
            os.kill(self.proc.pid, signal.SIGKILL)
        self.proc.wait(30)
        self.log.close()

    def text(self):
        with open(self.log_path, "rb") as f:
            return f.read().decode("utf-8", "replace")


def set_rate(api, mb):
    if mb:
        api.call("/pa/prefs", json_body={"check_rate_limit": True, "check_rate_mb": int(mb)})


def setup_state(nox, work, rate):
    """A fresh state folder with the check capped at `rate` MB/s: a run without the import
    sets it, so the import's check, which starts with the program, is capped from its start."""
    fresh_state(work)
    if rate:
        n = Nox(nox, work, "0", import_=False)
        n.start()
        set_rate(n.api, rate)
        n.quit()


# ---- the data ----------------------------------------------------------------------------

def prepare(a):
    work = os.path.abspath(a.work)
    data = os.path.join(work, "data", NAME)
    os.makedirs(data, exist_ok=True)
    total = int(a.gb * 1024 ** 3)
    per = total // a.files
    chunk = 8 * 1024 * 1024
    for i in range(a.files):
        path = os.path.join(data, f"part{i:02}.bin")
        size = per + (i * 12_345 % 999_999)  # files that do not end on piece boundaries
        if os.path.exists(path) and os.path.getsize(path) == size:
            continue
        with open(path, "wb") as f:
            left = size
            while left:
                n = min(chunk, left)
                f.write(os.urandom(n))
                left -= n
        print(f"made {path} ({size:,} bytes)", flush=True)
    torrent = os.path.join(work, f"{NAME}.torrent")
    if not os.path.exists(torrent):
        subprocess.run([a.nox, "create", data, "-o", torrent, "--piece-size", str(a.piece_kib)], check=True)
    t = open(torrent, "rb").read()
    ih = hashlib.sha1(info_span(t)).digest()
    bt = os.path.join(work, "BT_backup")
    os.makedirs(bt, exist_ok=True)
    shutil.copy(torrent, os.path.join(bt, ih.hex() + ".torrent"))
    resume = {
        "file-format": "libtorrent resume file", "file-version": 1, "info-hash": ih,
        "save_path": os.path.join(work, "data"), "qBt-name": NAME, "paused": 0, "auto_managed": 1,
    }
    with open(os.path.join(bt, ih.hex() + ".fastresume"), "wb") as f:
        f.write(benc(resume))
    print("prepared", work, ih.hex(), flush=True)


def layout(work):
    t = open(os.path.join(work, f"{NAME}.torrent"), "rb").read()
    info, _ = bdec(info_span(t))
    plen = info[b"piece length"]
    # (name, size, offset) of the real files; `nox create` makes hybrids, with pad files
    files, off = [], 0
    for f in info[b"files"]:
        if b"p" not in f.get(b"attr", b""):
            files.append((b"/".join(f[b"path"]).decode(), f[b"length"], off))
        off += f[b"length"]
    return plen, files, off


def fresh_state(work):
    shutil.rmtree(os.path.join(work, "state"), ignore_errors=True)
    for f in os.listdir(work):
        if f.startswith("nox-") and f.endswith(".log"):
            os.remove(os.path.join(work, f))


def wait_checking(api, seconds):
    """Lets the check run `seconds`; returns the progress then (None if it ended first)."""
    end = time.time() + seconds
    last = None
    while time.time() < end:
        t = api.torrent()
        if t and t["state"].startswith("checking"):
            last = t["progress"]
        elif t and last is not None:
            return None
        time.sleep(1)
    t = api.torrent()
    return t["progress"] if t and t["state"].startswith("checking") else None


def finish(api, timeout=6 * 3600):
    """The torrent once its check (which must begin within a minute) is over."""
    end = time.time() + timeout
    began = time.time() + 60
    seen = False
    while time.time() < end:
        t = api.torrent()
        state = t["state"] if t else ""
        seen = seen or state.startswith("checking")
        if (seen or time.time() > began) and t and not state.startswith("checking") and state not in (
                "queuedDL", "queuedUP", "metaDL"):
            return t
        time.sleep(1)
    return None


def continued(text):
    for line in text.splitlines():
        if "check continued:" in line:
            words = line.split("check continued:")[1].split()
            return int(words[0]), int(words[2]), line.strip()
    return None


def measure(work, nox, case, read, log_text, expect_bad=0, extra_read=0):
    """The second run's check: it said where it continued, read about what was left, and
    found every piece (or `expect_bad` fewer)."""
    plen, files, padded = layout(work)
    total = sum(f[1] for f in files)
    c = continued(log_text)
    note(c is not None, f"{case}: the check continued", c[2] if c else "no 'check continued' line")
    if c is None:
        return
    done, n, _ = c
    left = (n - done) * plen + extra_read
    slack = 64 * 1024 ** 2 + plen * 4
    note(read is not None and read <= left + slack, f"{case}: read no more than what was left",
         f"read {read:,} B, left {left:,} B of {total:,} B ({done}/{n} pieces done before)")
    note(read is not None and read >= left * 0.9, f"{case}: read what was left", f"read {read:,} B")


def check_final(case, t, plen, total, expect_bad):
    if t is None:
        note(False, f"{case}: the check finished")
        return
    missing = round((1 - t["progress"]) * total)
    if expect_bad:
        note(0 < missing <= expect_bad * plen, f"{case}: the spoilt piece failed", f"{missing:,} B missing")
    else:
        note(t["progress"] == 1, f"{case}: every piece passed", f"progress {t['progress']}, state {t['state']}")


def case(a):
    work = os.path.abspath(a.work)
    plen, files, padded = layout(work)
    total = sum(f[1] for f in files)
    setup_state(a.nox, work, a.rate)
    # first run: the import's check, interrupted
    n1 = Nox(a.nox, work, "1")
    n1.start()
    if a.case == "stop":
        p = wait_checking(n1.api, a.after)
        note(p is not None, "stop: stopped mid-check", p)
        t = n1.api.torrent()
        base = read_bytes(n1.proc.pid)
        n1.api.call("/api/v2/torrents/stop", {"hashes": t["hash"]})
        time.sleep(2)
        n1.api.call("/api/v2/torrents/start", {"hashes": t["hash"]})
        tf = finish(n1.api)
        read = read_bytes(n1.proc.pid) - base
        n1.quit()
        measure(work, a.nox, "stop", read, n1.text())
        check_final("stop", tf, plen, total, 0)
        return save(work, "stop")
    p = wait_checking(n1.api, a.after)
    note(p is not None, f"{a.case}: interrupted mid-check", p)
    extra, bad, path_last = 0, 0, None
    if a.case == "kill":
        n1.kill()
    else:
        n1.quit()
    if a.case == "tamper":
        # a file wholly in the checked part touched; a byte in the last file changed
        done_bytes = p * padded
        touched = None
        for name, size, off in files:
            if off + size < done_bytes - plen:
                touched = (name, size)
        path_last = os.path.join(work, "data", NAME, files[-1][0])
        with open(path_last, "r+b") as f:
            f.seek(files[-1][1] // 2)
            b = f.read(1)
            f.seek(files[-1][1] // 2)
            f.write(bytes([b[0] ^ 0xFF]))
        if touched:
            tp = os.path.join(work, "data", NAME, touched[0])
            now = time.time() + 5
            os.utime(tp, (now, now))
            extra = touched[1]
        bad = 1
        note(touched is not None, "tamper: a file of the checked part touched", touched)
    n2 = Nox(a.nox, work, "2")
    n2.start()
    tf = finish(n2.api)
    read = read_bytes(n2.proc.pid)
    n2.quit()
    measure(work, a.nox, a.case, read, n2.text(), bad)
    if a.case == "tamper" and touched:
        # the touched file's pieces left the hashed set: the count fell by about its size
        c = continued(n2.text())
        if c:
            fell = round(p * c[1]) - c[0]
            want = extra / plen
            note(abs(fell - want) <= 0.02 * c[1] + 3, "tamper: the touched file's pieces are hashed again",
                 f"{fell} pieces fewer, the file has {want:.0f}")
    if a.case == "tamper":
        note("changed files are checked again" in n2.text(), "tamper: the changed file was noticed")
        # the byte back, for the cases after this one
        with open(path_last, "r+b") as f:
            f.seek(files[-1][1] // 2)
            b = f.read(1)
            f.seek(files[-1][1] // 2)
            f.write(bytes([b[0] ^ 0xFF]))
    check_final(a.case, tf, plen, total, bad)
    save(work, a.case)


def reboot_before(a):
    work = os.path.abspath(a.work)
    setup_state(a.nox, work, a.rate)
    unit = a.unit
    args = nox_args(a.nox, work, ("--log", os.path.join(work, "nox-service.log")))
    with open(f"/etc/systemd/system/{unit}.service", "w") as f:
        f.write("[Unit]\nDescription=Rookparcel nox (D83 reboot test)\nAfter=network.target\n\n[Service]\n"
                f"ExecStart={' '.join(args)}\nNice=19\nKillMode=mixed\nTimeoutStopSec=120\n\n"
                "[Install]\nWantedBy=multi-user.target\n")
    subprocess.run(["systemctl", "daemon-reload"], check=True)
    subprocess.run(["systemctl", "enable", "--now", unit], check=True)
    api = Api()
    api.login()
    p = wait_checking(api, a.after)
    note(p is not None, "reboot: rebooting mid-check", p)
    save(work, "reboot-before")
    subprocess.run(["systemctl", "reboot"])


def reboot_after(a):
    work = os.path.abspath(a.work)
    plen, files, padded = layout(work)
    total = sum(f[1] for f in files)
    api = Api()
    note(api.login(300), "reboot: nox came back with the system")
    pid = int(subprocess.run(["systemctl", "show", "-p", "MainPID", "--value", a.unit],
                             capture_output=True, text=True).stdout.strip())
    tf = finish(api)
    read = read_bytes(pid)
    text = open(os.path.join(work, "nox-service.log"), "rb").read().decode("utf-8", "replace")
    # the log holds both boots: what the second one said
    marker = text.rfind("rookparcel-nox ")
    measure(work, a.nox, "reboot", read, text[marker:] if marker > 0 else text)
    check_final("reboot", tf, plen, total, 0)
    subprocess.run(["systemctl", "disable", "--now", a.unit])
    save(work, "reboot")


def save(work, name):
    with open(os.path.join(work, f"result-{name}.json"), "w") as f:
        json.dump(results, f, indent=1)
    if not all(r["ok"] for r in results):
        sys.exit(1)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("prepare")
    p.add_argument("work")
    p.add_argument("--gb", type=float, default=8)
    p.add_argument("--files", type=int, default=6)
    p.add_argument("--piece-kib", type=int, default=1024)
    p.add_argument("--nox", required=True)
    for name in ("case", "reboot-before", "reboot-after"):
        p = sub.add_parser(name)
        p.add_argument("work")
        if name == "case":
            p.add_argument("case", choices=["stop", "quit", "kill", "tamper"])
        p.add_argument("--nox", required=True)
        p.add_argument("--unit", default="rookparcel-check-test")
        p.add_argument("--rate", type=int, default=0)
        p.add_argument("--after", type=float, default=75)
    a = ap.parse_args()
    if not WIN:
        os.nice(19)
    {"prepare": prepare, "case": case, "reboot-before": reboot_before, "reboot-after": reboot_after}[a.cmd](a)


if __name__ == "__main__":
    main()

"""End-to-end check of the IP filter's Logger lines (issue #42) with real rookparcel-nox processes.

One seeder S and one leecher per language, all on 127.0.0.1. Each leecher starts with
ROOKPARCEL_LANG set to a language's .lng file and an ipfilter.dat in its config folder that
blocks 127.0.0.1 and has one line that is not a rule. It then checks, in the Web UI's Logger
(the WebSocket feed the page reads), that

1. at start, with the filter off, the list is named as not used;
2. turning the filter on (and the Advanced period to 1 minute) logs the rule count and the
   skipped line;
3. connecting to the seeder, several times and from both sides, logs the blocked address once;
4. after the period one summary line counts that address.

    python3 ipfilter_log.py <rookparcel-nox> <lang folder> [codes|all] [work folder] [parallel]

Codes are comma-separated (`en,de,ja,ar`) or `all` (every .lng in the folder). Low priority, no
windows: POSIX children inherit the script's `nice`; Windows children get IDLE_PRIORITY_CLASS.
"""
import base64
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

NOX = os.path.abspath(sys.argv[1])
LANG_DIR = os.path.abspath(sys.argv[2])
CODES = sys.argv[3] if len(sys.argv) > 3 else "all"
HERE = os.path.abspath(sys.argv[4]) if len(sys.argv) > 4 and sys.argv[4] else tempfile.mkdtemp(prefix="rp-ipf-e2e-")
PARALLEL = int(sys.argv[5]) if len(sys.argv) > 5 else 16
PW = "e2e-" + uuid.uuid4().hex[:10]
FLAGS = (0x40 | 0x08000000) if os.name == "nt" else 0  # IDLE_PRIORITY_CLASS | CREATE_NO_WINDOW
SUMMARY_WAIT = 150

print_lock = threading.Lock()


def say(*a):
    with print_lock:
        print(*a, flush=True)


def table(code):
    """The .lng file's texts by key (help lines skipped)."""
    out = {}
    with open(os.path.join(LANG_DIR, code + ".lng"), encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\r\n")
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            out[k] = v.replace("\\n", "\n")
    return out


def pattern(template, **values):
    """A regex for a filled template: `{path}` matches anything, the others their values."""
    parts = re.split(r"(\{[a-z]+\})", template)
    rx = ""
    for p in parts:
        m = re.fullmatch(r"\{([a-z]+)\}", p)
        if not m:
            rx += re.escape(p)
        elif m.group(1) == "path":
            rx += ".+"
        else:
            rx += re.escape(str(values[m.group(1)]))
    return re.compile(rx)


class Nox:
    def __init__(self, tag, web, port, save, env=None):
        self.tag, self.web, self.port = tag, web, port
        self.state = os.path.join(HERE, tag + "-state")
        self.out_path = os.path.join(HERE, tag + ".log")
        os.makedirs(self.state, exist_ok=True)
        os.makedirs(save, exist_ok=True)
        self.args = [NOX, "run", "--state-dir", self.state, "--config-dir", self.state, "--save", save,
                     "--listen", f"127.0.0.1:{port}", "--webui", f"127.0.0.1:{web}", "--webui-pass", PW,
                     "--no-update-check"]
        self.env = dict(os.environ, **(env or {}))
        self.proc = None
        self.cookie = None

    def start(self):
        self.out = open(self.out_path, "ab")
        self.proc = subprocess.Popen(self.args, stdin=subprocess.PIPE, stdout=self.out, stderr=subprocess.STDOUT,
                                     creationflags=FLAGS, cwd=HERE, env=self.env)
        for _ in range(150):
            try:
                self.login()
                return
            except Exception:
                time.sleep(0.2)
        raise RuntimeError(self.tag + " did not come up")

    def stop(self):
        if self.proc and self.proc.poll() is None:
            try:
                self.proc.stdin.write(b"q\n")
                self.proc.stdin.flush()
                self.proc.wait(timeout=30)
            except Exception:
                self.proc.kill()
        self.out.close()

    def req(self, method, path, body=None, ctype=None):
        h = {"X-Requested-With": "Rookparcel", "Origin": f"http://127.0.0.1:{self.web}"}
        if self.cookie:
            h["Cookie"] = self.cookie
        if ctype:
            h["Content-Type"] = ctype
        r = urllib.request.Request(f"http://127.0.0.1:{self.web}{path}", data=body, method=method, headers=h)
        try:
            with urllib.request.urlopen(r, timeout=20) as resp:
                return resp.status, resp.read().decode("utf-8", "replace"), resp.headers
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode("utf-8", "replace"), e.headers

    def login(self):
        body = urllib.parse.urlencode({"username": "admin", "password": PW}).encode()
        st, text, hdr = self.req("POST", "/api/v2/auth/login", body, "application/x-www-form-urlencoded")
        if text.strip() != "Ok.":
            raise RuntimeError(f"login: {st} {text}")
        self.cookie = hdr["Set-Cookie"].split(";")[0]

    def get(self, path):
        _, text, _ = self.req("GET", path)
        return json.loads(text) if text[:1] in "[{" else text

    def prefs(self, values):
        v = dict(values, **{"webui.current_password": PW})
        return self.req("POST", "/pa/prefs", json.dumps(v).encode(), "application/json")[:2]

    def form(self, path, **kv):
        return self.req("POST", path, urllib.parse.urlencode(kv).encode(), "application/x-www-form-urlencoded")[:2]

    def add_file(self, torrent, savepath):
        b = "----e2e" + uuid.uuid4().hex
        parts = [f'--{b}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n'.encode()
                 for k, v in (("savepath", savepath), ("paused", "false"))]
        parts.append((f'--{b}\r\nContent-Disposition: form-data; name="torrents"; filename="t.torrent"\r\n'
                      'Content-Type: application/x-bittorrent\r\n\r\n').encode() + open(torrent, "rb").read() + b"\r\n")
        parts.append(f"--{b}--\r\n".encode())
        return self.req("POST", "/api/v2/torrents/add", b"".join(parts), f"multipart/form-data; boundary={b}")[:2]

    def torrents(self):
        return self.get("/api/v2/torrents/info")


class Logger:
    """The Web UI's Logger tab through its WebSocket (`/pa/ws`, docs/WEBUI.md)."""

    def __init__(self, nox, hash_hex):
        self.lines = []
        self.nox, self.hash = nox, hash_hex
        self.reconnects = []
        self.connect()

    def connect(self):
        nox = self.nox
        self.sock = socket.create_connection(("127.0.0.1", nox.web), timeout=5)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall((f"GET /pa/ws HTTP/1.1\r\nHost: 127.0.0.1:{nox.web}\r\nUpgrade: websocket\r\n"
                           f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
                           f"Origin: http://127.0.0.1:{nox.web}\r\nCookie: {nox.cookie}\r\n\r\n").encode())
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise RuntimeError("the WebSocket closed during the handshake")
            head += chunk
        status = head.split(b"\r\n", 1)[0]
        if b" 101 " not in status:
            raise RuntimeError(f"no WebSocket: {status!r}")
        self.buf = head.split(b"\r\n\r\n", 1)[1]
        self.send({"t": "detail", "id": self.hash, "tab": "logger"})

    def send(self, obj, op=1):
        data = json.dumps(obj).encode() if op == 1 else obj
        mask = os.urandom(4)
        n = len(data)
        head = bytes([0x80 | op]) + (bytes([0x80 | n]) if n < 126 else bytes([0x80 | 126]) + struct.pack(">H", n))
        self.sock.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def _need(self, n):
        while len(self.buf) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise EOFError
            self.buf += chunk

    def _frame(self):
        self._need(2)
        op, ln = self.buf[0] & 0x0F, self.buf[1] & 0x7F
        at = 2
        if ln == 126:
            self._need(4)
            ln, at = struct.unpack(">H", self.buf[2:4])[0], 4
        elif ln == 127:
            self._need(10)
            ln, at = struct.unpack(">Q", self.buf[2:10])[0], 10
        self._need(at + ln)
        payload, self.buf = self.buf[at:at + ln], self.buf[at + ln:]
        return op, payload

    def pump(self, secs):
        """Reads messages for up to `secs`, keeping the Logger's lines."""
        end = time.time() + secs
        while time.time() < end:
            self.sock.settimeout(max(0.05, end - time.time()))
            try:
                op, payload = self._frame()
            except (socket.timeout, TimeoutError):
                return
            except (EOFError, ConnectionError, OSError) as e:
                # as the page does: connect again; the first message has the whole tail
                self.reconnects.append(f"{time.strftime('%H:%M:%S')} {e!r}")
                self.close()
                time.sleep(0.5)
                self.connect()
                continue
            if op == 1:
                msg = json.loads(payload.decode("utf-8"))
                if msg.get("t") == "detail" and msg.get("tab") == "logger":
                    lines = [text for _, text in msg.get("lines", [])]
                    if msg.get("all"):
                        self.lines = lines
                    else:
                        self.lines.extend(lines)
            elif op == 9:  # ping: the server closes a client that does not answer
                self.send(payload, op=10)
            elif op == 8:
                self.reconnects.append(f"{time.strftime('%H:%M:%S')} close {payload[:2].hex()} {payload[2:]!r}")
                self.close()
                time.sleep(0.5)
                self.connect()

    def close(self):
        try:
            self.sock.close()
        except Exception:
            pass


def run_language(code, n, torrent, seeder, results):
    t = table(code)
    tag = f"leech-{code}"
    save = os.path.join(HERE, tag + "-data")
    L = Nox(tag, 19100 + n, 19600 + n, save, {"ROOKPARCEL_LANG": os.path.join(LANG_DIR, code + ".lng")})
    with open(os.path.join(L.state, "ipfilter.dat"), "w", encoding="utf-8") as f:
        f.write("127.0.0.1\nnot a rule\n")
    fails = []

    def check(ok, what, detail=""):
        if not ok:
            fails.append(what + (f": {detail}" if detail else ""))

    log = None
    try:
        L.start()
        st, text = L.add_file(torrent, save)
        check(st == 200, "add the torrent", text)
        h = None
        for _ in range(60):
            ts = L.torrents()
            if ts:
                h = ts[0]["hash"]
                break
            time.sleep(0.5)
        if not h:
            check(False, "the torrent is listed")
            return
        log = Logger(L, h)
        log.pump(2)
        unused = pattern(t["LogIpFilterUnused"])
        check(any(unused.fullmatch(x) for x in log.lines), "1 unused list named at start", log.lines[-5:])

        st, text = L.prefs({"ipfilter.enable": True, "ip_filter_log_minutes": 1})
        check(st in (200, 204), "2 filter on", text)
        log.pump(2)
        rules = pattern(t["LogIpFilterRules"], count=1)
        skipped = pattern(t["LogIpFilterSkipped"], count=1)
        i_rules = next((i for i, x in enumerate(log.lines) if rules.fullmatch(x)), None)
        i_skip = next((i for i, x in enumerate(log.lines) if skipped.fullmatch(x)), None)
        check(i_rules is not None, "2 the rule count", log.lines[-5:])
        check(i_skip is not None and (i_rules is None or i_skip == i_rules + 1), "2 the skipped line right after",
              log.lines[-5:])

        # blocked: outgoing to the seeder twice, and the seeder connecting in
        for _ in range(3):
            L.form("/api/v2/torrents/addPeers", hashes=h, peers=f"127.0.0.1:{seeder.port}")
            seeder.form("/api/v2/torrents/addPeers", hashes=h, peers=f"127.0.0.1:{L.port}")
            log.pump(1.5)
        blocked = pattern(t["LogIpFilterBlocked"], addr="127.0.0.1")
        n_blocked = sum(1 for x in log.lines if re.search(blocked.pattern + "$", x))
        check(n_blocked == 1, "3 the blocked address once", f"{n_blocked} lines; {log.lines[-6:]}")

        summary = pattern(t["LogIpFilterBlockedSummary"], minutes=1, count=1)
        end = time.time() + SUMMARY_WAIT
        while time.time() < end and not any(summary.fullmatch(x) for x in log.lines):
            log.pump(2)
        check(any(summary.fullmatch(x) for x in log.lines), "4 the summary", log.lines[-6:])
        # the raw English line must not appear any more
        check(not any(re.search(r"peer 127\.0\.0\.1:\d+ blocked \(IpFilter\)", x) for x in log.lines),
              "no per-block engine line")
    except Exception as e:  # noqa: BLE001
        check(False, "run", repr(e))
    finally:
        keys = ("LogIpFilterUnused", "LogIpFilterRules", "LogIpFilterSkipped", "LogIpFilterBlocked",
                "LogIpFilterBlockedSummary")
        prefixes = [t[k].split("{")[0] for k in keys]
        sample = [x for x in (log.lines if log else []) if any(x.startswith(p) for p in prefixes)][:8]
        if log:
            log.close()
        L.stop()
        if log and log.reconnects:
            sample.append("reconnects: " + "; ".join(log.reconnects))
        results[code] = (fails, sample)
        say(("PASS " if not fails else "FAIL ") + code + ("" if not fails else ": " + "; ".join(fails)))


def main():
    if CODES == "all":
        codes = sorted(f[:-4] for f in os.listdir(LANG_DIR) if f.endswith(".lng"))
    else:
        codes = [c.strip() for c in CODES.split(",") if c.strip()]
    say(f"work folder {HERE}; {len(codes)} languages, {PARALLEL} at a time")
    seed_dir = os.path.join(HERE, "seed-data")
    os.makedirs(seed_dir, exist_ok=True)
    data = os.path.join(seed_dir, "ipf-e2e.bin")
    with open(data, "wb") as f:
        f.write(os.urandom(256 * 1024))
    torrent = os.path.join(HERE, "t.torrent")
    subprocess.run([NOX, "create", data, "-o", torrent, "--v1"], check=True, creationflags=FLAGS,
                   stdout=subprocess.DEVNULL)
    S = Nox("seed", 19098, 19598, seed_dir)
    results = {}
    try:
        S.start()
        st, text = S.add_file(torrent, seed_dir)
        if st != 200:
            raise RuntimeError(f"seeder add: {st} {text}")
        pending = list(enumerate(codes))
        threads = []
        while pending or threads:
            while pending and len(threads) < PARALLEL:
                n, code = pending.pop(0)
                th = threading.Thread(target=run_language, args=(code, n, torrent, S, results))
                th.start()
                threads.append(th)
            for th in threads[:]:
                th.join(0.2)
                if not th.is_alive():
                    threads.remove(th)
    finally:
        S.stop()
    bad = {c: r for c, r in results.items() if r[0]}
    say(f"\n{len(results) - len(bad)}/{len(codes)} languages passed")
    for c in ("en", "de", "hu", "ja", "ar", "zh-Hans"):
        if c in results:
            say(f"  {c}: {results[c][1]}")
    for c, (fails, _) in sorted(bad.items()):
        say(f"  FAIL {c}: {fails}")
    if not bad:
        shutil.rmtree(HERE, ignore_errors=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()

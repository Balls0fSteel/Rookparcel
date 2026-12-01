#!/usr/bin/env python3
"""uTP against TCP between two machines (tools/utp-test/README.md).

One seeder on machine A, one leecher on machine B, one torrent, one peer connection. The
leecher's machine drives everything: it runs the seeder side on A over SSH (`ssh A python3
utp_test.py seed ...`), downloads, samples the bytes it has every half second, and writes one
JSON line per case with the rate, the transport each peer connection used, the UDP receive
buffer drops and retransmits on both machines and the clients' CPU time.

    utp_test.py prepare --gib 4                 # on A: payload, torrent, tracker
    utp_test.py run A_IP CASE... [--seconds 60] # on B: the cases, results to results.jsonl
    utp_test.py seed CLIENT TRANSPORT [KEY=VAL...] / utp_test.py stop    # called over SSH

A case is SEED>LEECH:TRANSPORT[,KEY=VAL...], clients rp (Rookparcel nox), qbt (qBittorrent,
libtorrent) and tr (Transmission, libutp); transports tcp, utp, both. KEY=VAL pairs are engine
settings for Rookparcel (lt.<name>) applied to both ends, e.g. rp>rp:utp,lt.utp_target_delay=50.
"""
import base64
import hashlib
import http.cookiejar
import http.server
import json
import os
import random
import shutil
import signal
import socket
import struct
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.error
import urllib.request
import uuid

HERE = os.path.dirname(os.path.abspath(__file__))
# overridable for a downloader that is not a rented Linux server (FreeBSD, a Mac): the work and
# download folders, the key that reaches A, and where utp_test.py lies on A
W = os.environ.get("UT_W", "/root/ut")
PAY = "/srv/pay"
LEECH = os.environ.get("UT_LEECH", "/srv/leech")
REMOTE = os.environ.get("UT_REMOTE_DIR", "/root/utp-test")
REMOTE_W = "/root/ut"  # A's work folder
NOX = os.environ.get("UT_NOX", "/root/src/target/release/rookparcel-nox")
TRACKER_PORT = 6969
PEER_PORT = 50413
API_PORT = 18080
PASSWORD = "benchpass123"
SSH = ["ssh", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-i", os.environ.get("UT_SSH_KEY", "/root/.ssh/id_ut")]
if os.environ.get("UT_SSH_KNOWN"):
    SSH[1:1] = ["-o", f"UserKnownHostsFile={os.environ['UT_SSH_KNOWN']}"]


# ------------------------------------------------------------------------------- bencoding


def bencode(v):
    if isinstance(v, int):
        return b"i%de" % v
    if isinstance(v, str):
        v = v.encode()
    if isinstance(v, bytes):
        return b"%d:%s" % (len(v), v)
    if isinstance(v, list):
        return b"l" + b"".join(bencode(x) for x in v) + b"e"
    if isinstance(v, dict):
        items = sorted((k.encode() if isinstance(k, str) else k, x) for k, x in v.items())
        return b"d" + b"".join(bencode(k) + bencode(x) for k, x in items) + b"e"
    raise TypeError(type(v))


def prepare(gib, piece=1 << 20):
    """The payload (one file of random data) in PAY and its torrent in W/pay.torrent, announcing
    to the tracker on this machine's public address."""
    os.makedirs(W, exist_ok=True)
    path = os.path.join(PAY, "payload.bin")
    hashes = []
    rnd = random.Random(42)
    with open(path, "wb") as f:
        for _ in range(gib * 1024):
            block = rnd.randbytes(piece)
            hashes.append(hashlib.sha1(block).digest())
            f.write(block)
    os.chmod(PAY, 0o777)
    os.chmod(path, 0o666)
    ip = public_ip()
    info = {"name": "payload.bin", "piece length": piece, "length": gib << 30, "pieces": b"".join(hashes)}
    t = {"announce": f"http://{ip}:{TRACKER_PORT}/announce", "info": info}
    with open(os.path.join(W, "pay.torrent"), "wb") as f:
        f.write(bencode(t))
    print(hashlib.sha1(bencode(info)).hexdigest())


def info_hash(torrent):
    # the info dict is the last key of what prepare() writes: "4:infod...ee"
    i = torrent.index(b"4:info") + 6
    return hashlib.sha1(torrent[i:-1]).hexdigest()


def public_ip():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.connect(("192.0.2.1", 9))
        return s.getsockname()[0]


# ------------------------------------------------------------------------------- tracker


def tracker():
    """Every peer of a torrent gets the others (address as seen, port as announced)."""
    swarms = {}
    lock = threading.Lock()

    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            q = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query, encoding="latin-1")
            ih = q.get("info_hash", [""])[0]
            me = (self.client_address[0], int(q.get("port", ["0"])[0]))
            with lock:
                peers = swarms.setdefault(ih, set())
                if q.get("event", [""])[0] == "stopped":
                    peers.discard(me)
                else:
                    peers.add(me)
                others = [p for p in peers if p != me]
            body = bencode({"interval": 30, "peers": b"".join(
                socket.inet_aton(a) + struct.pack(">H", p) for a, p in others)})
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *a):
            pass

    http.server.ThreadingHTTPServer(("0.0.0.0", TRACKER_PORT), H).serve_forever()


# ------------------------------------------------------------------------------- clients


def wait_for(what, check, timeout, every=0.2):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            if check():
                return
        except Exception:
            pass
        time.sleep(every)
    raise RuntimeError(f"timed out waiting for {what}")


class Client:
    def __init__(self, transport, opts):
        self.transport, self.opts = transport, opts
        self.work = os.path.join(W, self.name)

    def fresh(self):
        shutil.rmtree(self.work, ignore_errors=True)
        os.makedirs(self.work)

    def spawn(self, cmd):
        log = open(os.path.join(self.work, "stdout.log"), "ab")
        # env.NAME=VALUE options are environment variables (the engine's RP_EXP_* switches)
        env = dict(os.environ, **{k[4:]: v for k, v in self.opts.items() if k.startswith("env.")})
        p = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                             cwd=self.work, start_new_session=True, env=env)
        with open(os.path.join(W, "pid"), "w") as f:
            f.write(str(p.pid))
        return p


class QbtApi(Client):
    def _op(self):
        if not hasattr(self, "op"):
            self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        return self.op

    def call(self, path, data=None, files=None):
        url = f"http://127.0.0.1:{API_PORT}/api/v2/{path}"
        headers = {"Referer": f"http://127.0.0.1:{API_PORT}"}
        body = None
        if files is not None:
            b = uuid.uuid4().hex
            parts = [f'--{b}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n'.encode()
                     for k, v in (data or {}).items()]
            parts.append(f'--{b}\r\nContent-Disposition: form-data; name="torrents"; filename="t.torrent"\r\n'
                         f'Content-Type: application/x-bittorrent\r\n\r\n'.encode() + files + b"\r\n")
            body = b"".join(parts) + f"--{b}--\r\n".encode()
            headers["Content-Type"] = f"multipart/form-data; boundary={b}"
        elif data is not None:
            body = urllib.parse.urlencode(data).encode()
        with self._op().open(urllib.request.Request(url, body, headers), timeout=60) as r:
            return r.read()

    def login(self):
        r = self.call("auth/login", {"username": "admin", "password": PASSWORD})
        if r.strip() != b"Ok.":
            raise RuntimeError(f"login: {r!r}")

    def add(self, torrent, save, seeding):
        data = {"savepath": save}
        if seeding:
            data["skip_checking"] = "true"
        r = self.call("torrents/add", data, torrent)
        if r.strip() != b"Ok.":
            raise RuntimeError(f"add: {r!r}")

    def info(self, ih):
        i = json.loads(self.call(f"torrents/info?hashes={ih}"))
        return i[0] if i else None

    def have(self, ih):
        i = self.info(ih)
        return (i["completed"], i["size"]) if i else (0, 1)

    def seeding(self, ih):
        i = self.info(ih)
        return bool(i) and i["progress"] >= 1 and i["state"] in ("uploading", "stalledUP", "forcedUP")

    def peers(self, ih):
        p = json.loads(self.call(f"sync/torrentPeers?hash={ih}&rid=0")).get("peers", {})
        return [{"addr": k, "connection": v.get("connection"), "dl": v.get("dl_speed"), "ul": v.get("up_speed"),
                 "flags": v.get("flags")} for k, v in p.items()]


class Rookparcel(QbtApi):
    name = "rp"

    def cmd(self, save):
        st = os.path.join(self.work, "state")
        return [NOX, "run", "--state-dir", st, "--config-dir", st, "--save", save,
                "--webui", f"127.0.0.1:{API_PORT}", "--webui-pass", PASSWORD, "--port", str(PEER_PORT),
                "--no-update-check"] + (["--verbose"] if self.opts.get("x.verbose") else [])

    def start(self, save):
        self.fresh()
        p = self.spawn(self.cmd(save))
        wait_for("rp API", lambda: p.poll() is None and (self.login() or True), 60)
        self.call("app/setPreferences", {"json": json.dumps({"dht": False, "lsd": False, "upnp": False})})
        os.killpg(p.pid, signal.SIGTERM)
        p.wait(60)
        path = os.path.join(self.work, "state", "webui.json")
        with open(path) as f:
            cfg = json.load(f)
        o = cfg.setdefault("options", {})
        o["bt.pex"] = "0"
        tcp, utp = self.transport in ("tcp", "both"), self.transport in ("utp", "both")
        for k, on in (("enable_outgoing_tcp", tcp), ("enable_incoming_tcp", tcp),
                      ("enable_outgoing_utp", utp), ("enable_incoming_utp", utp)):
            o[f"lt.{k}"] = "true" if on else "false"
        for k, v in self.opts.items():
            if not k.startswith(("env.", "x.")):
                o[k] = v
        with open(path, "w") as f:
            json.dump(cfg, f)
        if hasattr(self, "op"):
            del self.op
        p = self.spawn(self.cmd(save))
        wait_for("rp API", lambda: p.poll() is None and (self.login() or True), 60)
        return p


class Qbittorrent(QbtApi):
    name = "qbt"

    def start(self, save):
        self.fresh()
        conf = os.path.join(self.work, "qBittorrent", "config")
        os.makedirs(conf)
        proto = {"tcp": "TCP", "utp": "UTP", "both": "Both"}[self.transport]
        with open(os.path.join(conf, "qBittorrent.conf"), "w") as f:
            f.write(f"""[LegalNotice]
Accepted=true

[BitTorrent]
Session\\DHTEnabled=false
Session\\LSDEnabled=false
Session\\PeXEnabled=false
Session\\Port={PEER_PORT}
Session\\DefaultSavePath={save}
Session\\BTProtocol={proto}
Session\\QueueingSystemEnabled=false

[Preferences]
Connection\\UPnP=false
General\\Locale=en
WebUI\\Address=127.0.0.1
WebUI\\Port={API_PORT}
WebUI\\LocalHostAuth=false
WebUI\\CSRFProtection=false
WebUI\\HostHeaderValidation=false
""")
        p = self.spawn(["qbittorrent-nox", f"--profile={self.work}", f"--webui-port={API_PORT}"])
        wait_for("qbt API", lambda: p.poll() is None and bool(self.call("app/version")), 60)
        return p

    def login(self):
        pass


class Transmission(Client):
    name = "tr"

    def start(self, save):
        self.fresh()
        self.sid = ""
        with open(os.path.join(self.work, "settings.json"), "w") as f:
            json.dump({"dht-enabled": False, "lpd-enabled": False, "pex-enabled": False,
                       "port-forwarding-enabled": False, "peer-port": PEER_PORT, "peer-port-random-on-start": False,
                       "rpc-port": API_PORT, "rpc-bind-address": "127.0.0.1", "rpc-authentication-required": False,
                       "rpc-whitelist-enabled": False, "rpc-host-whitelist-enabled": False,
                       "download-dir": save, "incomplete-dir-enabled": False,
                       "utp-enabled": self.transport != "tcp", "message-level": 2,
                       "speed-limit-up-enabled": False, "speed-limit-down-enabled": False}, f)
        p = self.spawn(["transmission-daemon", "-f", "-g", self.work])
        wait_for("tr RPC", lambda: p.poll() is None and self.rpc("session-get") is not None, 60)
        return p

    def rpc(self, method, args=None):
        body = json.dumps({"method": method, "arguments": args or {}}).encode()
        for _ in range(2):
            req = urllib.request.Request(f"http://127.0.0.1:{API_PORT}/transmission/rpc", body,
                                         {"X-Transmission-Session-Id": self.sid})
            try:
                with urllib.request.urlopen(req, timeout=60) as r:
                    return json.loads(r.read())["arguments"]
            except urllib.error.HTTPError as e:
                if e.code != 409:
                    raise
                self.sid = e.headers["X-Transmission-Session-Id"]

    def add(self, torrent, save, seeding):
        self.rpc("torrent-add", {"metainfo": base64.b64encode(torrent).decode(), "download-dir": save})

    def get(self, ih, fields):
        t = self.rpc("torrent-get", {"ids": [ih], "fields": fields})["torrents"]
        return t[0] if t else None

    def have(self, ih):
        t = self.get(ih, ["haveValid", "haveUnchecked", "totalSize"])
        return (t["haveValid"] + t["haveUnchecked"], t["totalSize"]) if t else (0, 1)

    def seeding(self, ih):
        t = self.get(ih, ["percentDone", "status"])
        return bool(t) and t["percentDone"] >= 1 and t["status"] == 6

    def peers(self, ih):
        t = self.get(ih, ["peers"]) or {"peers": []}
        return [{"addr": f"{p['address']}:{p['port']}", "connection": "uTP" if p.get("isUTP") else "TCP",
                 "dl": p.get("rateToClient"), "ul": p.get("rateToPeer"), "flags": p.get("flagStr")}
                for p in t["peers"]]


CLIENTS = {"rp": Rookparcel, "qbt": Qbittorrent, "tr": Transmission}


# ------------------------------------------------------------------------------- counters


def counters():
    """Kernel UDP/TCP counters of this machine (nstat names; on the BSDs and macOS, which have no
    nstat, `netstat -s -p udp`'s "dropped due to full socket buffers" as UdpRcvbufErrors)."""
    if not shutil.which("nstat"):
        out = subprocess.run(["netstat", "-s", "-p", "udp"], capture_output=True, text=True).stdout
        c = {}
        for line in out.splitlines():
            f = line.split()
            if "dropped due to full socket buffers" in line and f and f[0].isdigit():
                c["UdpRcvbufErrors"] = int(f[0])
            elif line.strip().endswith("datagrams received") and f and f[0].isdigit():
                c["UdpInDatagrams"] = int(f[0])
        return c
    out = subprocess.run(["nstat", "-az"], capture_output=True, text=True).stdout
    want = ("UdpInDatagrams", "UdpOutDatagrams", "UdpRcvbufErrors", "UdpSndbufErrors", "UdpInErrors",
            "Udp6RcvbufErrors", "TcpRetransSegs", "TcpOutSegs", "TcpExtTCPLostRetransmit")
    c = {}
    for line in out.splitlines():
        f = line.split()
        if len(f) >= 2 and f[0] in want:
            c[f[0]] = int(f[1])
    return c


def cpu_of(pid):
    try:
        with open(f"/proc/{pid}/stat") as f:
            s = f.read().rsplit(")", 1)[1].split()
        return (int(s[11]) + int(s[12])) / os.sysconf("SC_CLK_TCK")
    except OSError:
        return None


def stop_local():
    try:
        with open(os.path.join(W, "pid")) as f:
            pid = int(f.read())
    except (OSError, ValueError):
        return
    try:
        os.killpg(pid, signal.SIGTERM)
        for _ in range(100):
            os.kill(pid, 0)
            time.sleep(0.1)
        os.killpg(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    except PermissionError:
        # macOS: the group of an exited (zombie, unreaped) child refuses signals
        pass
    os.remove(os.path.join(W, "pid"))


def parse_opts(items):
    return dict(i.split("=", 1) for i in items)


# ------------------------------------------------------------------------------- the two sides


def seed(client, transport, opts):
    """On A: start `client` seeding the payload; prints its counters and CPU as JSON."""
    stop_local()
    with open(os.path.join(W, "pay.torrent"), "rb") as f:
        t = f.read()
    ih = info_hash(t)
    c = CLIENTS[client](transport, opts)
    p = c.start(PAY)
    c.add(t, PAY, True)
    wait_for("seeding", lambda: c.seeding(ih), 300, 0.5)
    print(json.dumps({"ready": True, "pid": p.pid}))


def leech(client, transport, torrent, opts):
    """On A: start `client` downloading `torrent` into LEECH, from a peer the tracker names (a
    machine that is driven from outside, such as Windows in win_test.py)."""
    stop_local()
    subprocess.run(f"rm -rf {LEECH}/*", shell=True)
    with open(torrent, "rb") as f:
        t = f.read()
    c = CLIENTS[client](transport, opts)
    p = c.start(LEECH)
    c.add(t, LEECH, False)
    print(json.dumps({"ready": True, "pid": p.pid}))


def leech_many(per_torrent_kib):
    """On A: qBittorrent (no queue, no slot limits) downloads every torrent of prepare_many into
    LEECH at `per_torrent_kib` KiB/s each, from whichever machine seeds them."""
    stop_local()
    subprocess.run(f"rm -rf {LEECH}/*", shell=True)
    c = Qbittorrent("both", {})
    c.start(LEECH)
    c.call("app/setPreferences", {"json": json.dumps({"max_uploads": -1, "max_uploads_per_torrent": -1,
                                                      "max_connec": -1, "max_connec_per_torrent": -1,
                                                      "queueing_enabled": False})})
    d = os.path.join(W, "many")
    hashes = []
    for n in sorted(os.listdir(d)):
        with open(os.path.join(d, n), "rb") as f:
            t = f.read()
        c.add(t, LEECH, False)
        hashes.append(info_hash(t))
    time.sleep(2)
    c.call("torrents/setDownloadLimit", {"hashes": "|".join(hashes), "limit": per_torrent_kib * 1024})
    print(json.dumps({"ready": True}))


def leech_status():
    """On A: the leecher's download rate and how many torrents are receiving."""
    c = Qbittorrent("both", {})
    c.login()
    info = json.loads(c.call("torrents/info"))
    print(json.dumps({"leech_MBps": round(sum(i["dlspeed"] for i in info) / 1e6, 2),
                      "leech_receiving": sum(1 for i in info if i["dlspeed"] > 50_000)}))


def seed_stats(pid):
    print(json.dumps({"counters": counters(), "cpu": cpu_of(int(pid))}))


def run(a_ip, cases, seconds):
    t = subprocess.run(SSH + [f"root@{a_ip}", "cat", f"{REMOTE_W}/pay.torrent"], capture_output=True, check=True).stdout
    ih = info_hash(t)
    out = open(os.path.join(W, "results.jsonl"), "a")
    for case in cases:
        pair, _, rest = case.partition(":")
        seed_c, leech_c = pair.split(">")
        transport, *extra = rest.split(",")
        opts = parse_opts(extra)
        print(f"== {time.strftime('%H:%M:%S')} {case}", flush=True)
        stop_local()
        subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "stop"], check=False)
        r = subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "seed", seed_c, transport]
                           + extra, capture_output=True, text=True)
        if r.returncode:
            print("seed failed:", r.stdout[-2000:], r.stderr[-2000:], flush=True)
            continue
        seed_pid = json.loads(r.stdout.strip().splitlines()[-1])["pid"]
        shutil.rmtree(LEECH, ignore_errors=True) if False else subprocess.run(f"rm -rf {LEECH}/*", shell=True)
        c = CLIENTS[leech_c](transport, opts)
        p = c.start(LEECH)
        a0 = json.loads(subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "seedstats",
                                              str(seed_pid)], capture_output=True, text=True).stdout)
        b0, cpu0 = counters(), cpu_of(p.pid)
        c.add(t, LEECH, False)
        t0 = time.monotonic()
        samples, peers_seen = [], {}
        done = False
        while time.monotonic() - t0 < seconds:
            time.sleep(0.5)
            try:
                have, want = c.have(ih)
            except Exception:
                continue
            samples.append((round(time.monotonic() - t0, 2), have))
            if len(samples) % 4 == 0:
                try:
                    for pr in c.peers(ih):
                        peers_seen.setdefault(pr["addr"], pr["connection"])
                except Exception:
                    pass
            if have >= want:
                done = True
                break
        elapsed = time.monotonic() - t0
        a1 = json.loads(subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "seedstats",
                                              str(seed_pid)], capture_output=True, text=True).stdout)
        b1, cpu1 = counters(), cpu_of(p.pid)
        # the rate after the first byte arrived plus 3 s of ramp-up, to the last sample
        first = next((s for s in samples if s[1] > 0), None)
        rate = steady = None
        if first:
            last = samples[-1]
            rate = (last[1] - first[1]) / max(last[0] - first[0], 0.5)
            ramp = [s for s in samples if s[0] >= first[0] + 3]
            if len(ramp) >= 2:
                steady = (ramp[-1][1] - ramp[0][1]) / max(ramp[-1][0] - ramp[0][0], 0.5)
        per_sec = []
        for i in range(2, len(samples), 2):
            dt = samples[i][0] - samples[i - 2][0]
            per_sec.append(round((samples[i][1] - samples[i - 2][1]) / dt / 1e6, 1))
        # Keep distinct connections and their transports without publishing addresses.
        transports = {f"peer-{i}": kind for i, kind in enumerate(peers_seen.values(), 1)}
        res = {"case": case, "seed": seed_c, "leech": leech_c, "transport": transport, "opts": opts,
               "done": done, "seconds": round(elapsed, 1), "bytes": samples[-1][1] if samples else 0,
               "first_byte_s": first[0] if first else None,
               "rate_MBps": round(rate / 1e6, 2) if rate else None,
               "steady_MBps": round(steady / 1e6, 2) if steady else None,
               "per_s_MBps": per_sec, "peers": transports,
               "leech_delta": {k: b1.get(k, 0) - b0.get(k, 0) for k in b1},
               "seed_delta": {k: a1["counters"].get(k, 0) - a0["counters"].get(k, 0) for k in a1["counters"]},
               "leech_cpu_s": round(cpu1 - cpu0, 2) if cpu1 is not None and cpu0 is not None else None,
               "seed_cpu_s": round(a1["cpu"] - a0["cpu"], 2) if a1["cpu"] is not None and a0["cpu"] is not None
               else None}
        print(json.dumps({k: res[k] for k in ("case", "done", "seconds", "rate_MBps", "steady_MBps", "peers",
                                              "leech_cpu_s", "seed_cpu_s")}), flush=True)
        print("   leech", {k: v for k, v in res["leech_delta"].items() if v}, flush=True)
        print("   seed ", {k: v for k, v in res["seed_delta"].items() if v}, flush=True)
        out.write(json.dumps(res) + "\n")
        out.flush()
        stop_local()
        subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "stop"], check=False)
    subprocess.run(f"rm -rf {LEECH}/*", shell=True)


def prepare_many(count, mib):
    """`count` torrents of `mib` MiB each in PAY/many (issue #8: many seeds, slow peers)."""
    d = os.path.join(PAY, "many")
    os.makedirs(d, exist_ok=True)
    os.makedirs(os.path.join(W, "many"), exist_ok=True)
    ip = public_ip()
    for i in range(count):
        name = f"m{i:03}.bin"
        rnd = random.Random(1000 + i)
        hashes = []
        with open(os.path.join(d, name), "wb") as f:
            for _ in range(mib):
                b = rnd.randbytes(1 << 20)
                hashes.append(hashlib.sha1(b).digest())
                f.write(b)
        info = {"name": name, "piece length": 1 << 20, "length": mib << 20, "pieces": b"".join(hashes)}
        with open(os.path.join(W, "many", f"{i:03}.torrent"), "wb") as f:
            f.write(bencode({"announce": f"http://{ip}:{TRACKER_PORT}/announce", "info": info}))


def seed_many(opts):
    """On A: Rookparcel seeding every torrent of prepare_many, with `opts` (qBittorrent API
    preferences as KEY=VAL, e.g. max_active_uploads=-1) on top of its defaults."""
    stop_local()
    c = Rookparcel("both", {k: v for k, v in opts.items() if k.startswith(("lt.", "bt.", "env."))})
    c.start(os.path.join(PAY, "many"))
    prefs = {k: json.loads(v) for k, v in opts.items() if not k.startswith(("lt.", "bt.", "env."))}
    if prefs:
        c.call("app/setPreferences", {"json": json.dumps(prefs)})
    d = os.path.join(W, "many")
    for n in sorted(os.listdir(d)):
        with open(os.path.join(d, n), "rb") as f:
            c.add(f.read(), os.path.join(PAY, "many"), True)
    time.sleep(3)
    print(json.dumps({"ready": True}))


def many_status():
    """On A: Rookparcel's torrents by state, and its upload rate."""
    c = Rookparcel("both", {})
    c.login()
    info = json.loads(c.call("torrents/info"))
    states = {}
    for t in info:
        states[t["state"]] = states.get(t["state"], 0) + 1
    print(json.dumps({"states": states, "up_MBps": round(sum(t["upspeed"] for t in info) / 1e6, 2),
                      "peers": sum(t.get("num_leechs", 0) for t in info)}))


def run_many(a_ip, label, opts, seconds, per_torrent_kib):
    """On B: qBittorrent (no queue, no slot limits) downloads every torrent of A at
    `per_torrent_kib` KiB/s each; samples A's state and upload every 5 s."""
    names = subprocess.run(SSH + [f"root@{a_ip}", "ls", f"{REMOTE_W}/many"], capture_output=True, text=True,
                           check=True).stdout.split()
    torrents = [subprocess.run(SSH + [f"root@{a_ip}", "cat", f"{REMOTE_W}/many/{n}"], capture_output=True,
                               check=True).stdout for n in names]
    stop_local()
    subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "stop"], check=False)
    r = subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "seedmany"]
                       + [f"{k}={v}" for k, v in opts.items()], capture_output=True, text=True)
    if r.returncode:
        print("seed failed:", r.stdout[-2000:], r.stderr[-2000:], flush=True)
        return
    subprocess.run(f"rm -rf {LEECH}/*", shell=True)
    c = Qbittorrent("both", {})
    c.start(LEECH)
    c.call("app/setPreferences", {"json": json.dumps({"max_uploads": -1, "max_uploads_per_torrent": -1,
                                                      "max_connec": -1, "max_connec_per_torrent": -1})})
    for t in torrents:
        c.add(t, LEECH, False)
    time.sleep(2)
    hashes = [info_hash(t) for t in torrents]
    c.call("torrents/setDownloadLimit", {"hashes": "|".join(hashes), "limit": per_torrent_kib * 1024})
    t0 = time.monotonic()
    samples = []
    while time.monotonic() - t0 < seconds:
        time.sleep(5)
        s = json.loads(subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "manystatus"],
                                      capture_output=True, text=True).stdout)
        info = json.loads(c.call("torrents/info"))
        s["t"] = round(time.monotonic() - t0)
        s["leech_receiving"] = sum(1 for i in info if i["dlspeed"] > 50_000)
        s["leech_MBps"] = round(sum(i["dlspeed"] for i in info) / 1e6, 2)
        samples.append(s)
        print(json.dumps(s), flush=True)
    late = samples[len(samples) // 2:]
    res = {"case": f"many:{label}", "opts": opts, "per_torrent_kib": per_torrent_kib,
           "avg_up_MBps_2nd_half": round(sum(s["leech_MBps"] for s in late) / len(late), 2),
           "avg_receiving_2nd_half": round(sum(s["leech_receiving"] for s in late) / len(late), 1),
           "samples": samples}
    print(json.dumps({k: res[k] for k in ("case", "avg_up_MBps_2nd_half", "avg_receiving_2nd_half")}), flush=True)
    with open(os.path.join(W, "results.jsonl"), "a") as f:
        f.write(json.dumps(res) + "\n")
    stop_local()
    subprocess.run(SSH + [f"root@{a_ip}", "python3", f"{REMOTE}/utp_test.py", "stop"], check=False)
    subprocess.run(f"rm -rf {LEECH}/*", shell=True)


def main():
    a = sys.argv[1:]
    if not a:
        print(__doc__)
        return
    os.makedirs(W, exist_ok=True)
    if a[0] == "prepare":
        prepare(int(a[a.index("--gib") + 1]) if "--gib" in a else 4)
    elif a[0] == "tracker":
        tracker()
    elif a[0] == "seed":
        seed(a[1], a[2], parse_opts(a[3:]))
    elif a[0] == "leech":
        # leech CLIENT TRANSPORT TORRENT [KEY=VAL...]
        leech(a[1], a[2], a[3], parse_opts(a[4:]))
    elif a[0] == "leechmany":
        leech_many(int(a[1]))
    elif a[0] == "leechstatus":
        leech_status()
    elif a[0] == "seedstats":
        seed_stats(a[1])
    elif a[0] == "stop":
        stop_local()
    elif a[0] == "preparemany":
        prepare_many(int(a[1]), int(a[2]))
    elif a[0] == "seedmany":
        seed_many(parse_opts(a[1:]))
    elif a[0] == "manystatus":
        many_status()
    elif a[0] == "many":
        # many A_IP LABEL SECONDS KIB [KEY=VAL...]
        run_many(a[1], a[2], parse_opts(a[5:]), int(a[3]), int(a[4]))
    elif a[0] == "run":
        secs = 60
        if "--seconds" in a:
            i = a.index("--seconds")
            secs = int(a[i + 1])
            del a[i:i + 2]
        run(a[1], a[2:], secs)
    else:
        sys.exit(f"unknown command {a[0]}")


if __name__ == "__main__":
    main()

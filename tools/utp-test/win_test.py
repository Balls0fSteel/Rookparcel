#!/usr/bin/env python3
"""uTP and seeding on Windows (tools/utp-test/README.md): a fresh Hetzner Windows server
(tools/hetzner-windows/new-windows-vm.ps1) against one Linux server of
`launch-hetzner.ps1 -Roles a` that has run `prepare`, `preparemany 16 256` and `tracker`.

Runs on the PC that launched both and drives them over SSH: Rookparcel nox builds for Windows
(`--build NAME=PATH`) are copied to the Windows server, its API is reached through an SSH tunnel.

    win_test.py setup  W_IP L_IP --wkey K --wknown F --lkey K --lknown F --build old=... --build new=...
    win_test.py down   ... CASE...   # Linux seeds, Windows downloads: BUILD:TRANSPORT[,KEY=VAL...]
    win_test.py up     ... CASE...   # Windows seeds (the payload a `down` case completed), Linux rp downloads
    win_test.py many   ... LABEL BUILD SECONDS KIB [KEY=VAL...]   # Windows seeds 16 torrents to qBittorrent

KEY=VAL are Rookparcel options for the Windows side (lt.<setting>=..., as utp_test.py). Results
are appended to --out (JSON lines).
"""
import argparse
import http.cookiejar
import json
import os
import re
import socket
import subprocess
import tempfile
import time
import urllib.parse
import urllib.request
import uuid

PASSWORD = "benchpass123"
PEER_PORT = 50413
W_API = 18080
LOCAL_API = 18091
UT = "C:/ut"
LT = "/root/utp-test/utp_test.py"


class Box:
    def __init__(self, user, ip, key, known):
        self.dest = f"{user}@{ip}"
        self.opts = ["-i", key, "-o", f"UserKnownHostsFile={known}", "-o", "StrictHostKeyChecking=accept-new",
                     "-o", "BatchMode=yes", "-o", "ConnectTimeout=20", "-o", "ServerAliveInterval=30"]

    def run(self, cmd, check=True, timeout=600):
        r = subprocess.run(["ssh"] + self.opts + [self.dest, cmd], capture_output=True, text=True,
                           timeout=timeout)
        if check and r.returncode:
            raise RuntimeError(f"{self.dest}: {cmd[:80]}: {r.stdout[-800:]} {r.stderr[-800:]}")
        return r.stdout

    def put(self, src, dst):
        subprocess.run(["scp", "-q"] + self.opts + [src, f"{self.dest}:{dst}"], check=True, timeout=1800)

    def get(self, src, dst):
        subprocess.run(["scp", "-q"] + self.opts + [f"{self.dest}:{src}", dst], check=True, timeout=600)

    def tunnel(self, local, remote):
        p = subprocess.Popen(["ssh", "-N"] + self.opts + ["-L", f"{local}:127.0.0.1:{remote}", self.dest],
                             stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        end = time.monotonic() + 30
        while time.monotonic() < end:
            try:
                socket.create_connection(("127.0.0.1", local), 1).close()
                return p
            except OSError:
                time.sleep(0.5)
        p.kill()
        raise RuntimeError("tunnel did not open")


class Api:
    """The qBittorrent API of the Windows nox, through the tunnel."""

    def __init__(self, port):
        self.base = f"http://127.0.0.1:{port}"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def call(self, path, data=None, files=None):
        headers = {"Referer": self.base}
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
        with self.op.open(urllib.request.Request(f"{self.base}/api/v2/{path}", body, headers), timeout=60) as r:
            return r.read()

    def login(self):
        if self.call("auth/login", {"username": "admin", "password": PASSWORD}).strip() != b"Ok.":
            raise RuntimeError("login refused")

    def add(self, torrent, save, seeding):
        data = {"savepath": save}
        if seeding:
            data["skip_checking"] = "true"
        if self.call("torrents/add", data, torrent).strip() != b"Ok.":
            raise RuntimeError("add refused")

    def info(self):
        return json.loads(self.call("torrents/info"))

    def peers(self, ih):
        p = json.loads(self.call(f"sync/torrentPeers?hash={ih}&rid=0")).get("peers", {})
        return {f"peer-{i}": v.get("connection") for i, v in enumerate(p.values(), 1)}


def wait_for(what, check, timeout, every=0.5):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            if check():
                return
        except Exception:
            pass
        time.sleep(every)
    raise RuntimeError(f"timed out waiting for {what}")


class Windows:
    def __init__(self, box):
        self.box = box
        self.tun = None

    def stop(self):
        if self.tun:
            self.tun.kill()
            self.tun = None
        self.box.run("Get-Process rookparcel-nox -ErrorAction SilentlyContinue | Stop-Process -Force; "
                     "Start-Sleep 1", check=False)

    def _spawn(self, build, save):
        exe = f"{UT}/{build}/rookparcel-nox.exe".replace("/", "\\")
        st = f"{UT}/st".replace("/", "\\")
        line = (f'cmd /c ""{exe}" run --state-dir {st} --config-dir {st} --save {save.replace("/", chr(92))} '
                f"--webui 127.0.0.1:{W_API} --webui-pass {PASSWORD} --port {PEER_PORT} --no-update-check "
                f'>> {UT.replace("/", chr(92))}\\nox.log 2>&1"')
        # a process made through WMI is outside the SSH session's job, so it outlives the session
        self.box.run(f"$a = @{{CommandLine = '{line}'; CurrentDirectory = 'C:\\ut'}}; "
                     "(Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments $a).ReturnValue")
        if not self.tun:
            self.tun = self.box.tunnel(LOCAL_API, W_API)
        api = Api(LOCAL_API)
        wait_for("nox API", lambda: api.login() or True, 90)
        return api

    def start(self, build, transport, opts, save, fresh_save=True):
        """nox as utp_test.py's Rookparcel.start: no DHT/LSD/UPnP/PEX, the transport, opts."""
        self.stop()
        # a fresh log, so buffer_log reports this run's sockets only
        rm = f"Remove-Item -Recurse -Force -ErrorAction SilentlyContinue {UT}/st, {UT}/nox.log"
        if fresh_save:
            rm += f", {save}"
        self.box.run(f"{rm}; New-Item -ItemType Directory -Force {UT}/st, {save} | Out-Null")
        api = self._spawn(build, save)
        api.call("app/setPreferences", {"json": json.dumps({"dht": False, "lsd": False, "upnp": False})})
        self.stop()
        with tempfile.TemporaryDirectory() as d:
            local = os.path.join(d, "webui.json")
            self.box.get(f"{UT}/st/webui.json", local)
            with open(local, encoding="utf-8-sig") as f:
                cfg = json.load(f)
            o = cfg.setdefault("options", {})
            o["bt.pex"] = "0"
            tcp, utp = transport in ("tcp", "both"), transport in ("utp", "both")
            for k, on in (("enable_outgoing_tcp", tcp), ("enable_incoming_tcp", tcp),
                          ("enable_outgoing_utp", utp), ("enable_incoming_utp", utp)):
                o[f"lt.{k}"] = "true" if on else "false"
            o.update(opts)
            with open(local, "w", encoding="utf-8") as f:
                json.dump(cfg, f)
            self.box.put(local, f"{UT}/st/webui.json")
        return self._spawn(build, save)

    def udp_errors(self):
        """Windows' IPv4 UDP 'Receive Errors' counter (receive buffer overflows among them)."""
        out = self.box.run("netstat -s -p udp", check=False)
        m = re.search(r"Receive Errors\s*=\s*(\d+)", out)
        return int(m.group(1)) if m else None

    def buffer_log(self):
        out = self.box.run(f"Select-String -Path {UT}/nox.log -Pattern 'UDP socket on' | "
                           "Select-Object -Last 2 | ForEach-Object { $_.Line }", check=False)
        return [l.strip() for l in out.splitlines() if l.strip()]


def info_hash(t):
    import hashlib
    i = t.index(b"4:info") + 6
    return hashlib.sha1(t[i:-1]).hexdigest()


def linux(lbox, *args, check=True):
    return lbox.run("python3 " + LT + " " + " ".join(args), check=check)


def measure(sample, seconds, done_at=None):
    """Samples (t, bytes) every 0.5 s; the rate from the first byte + 3 s to the last sample."""
    t0 = time.monotonic()
    samples = []
    done = False
    while time.monotonic() - t0 < seconds:
        time.sleep(0.5)
        try:
            v = sample()
        except Exception:
            continue
        samples.append((round(time.monotonic() - t0, 2), v))
        if done_at is not None and v >= done_at:
            done = True
            break
    first = next((s for s in samples if s[1] > 0), None)
    steady = None
    if first:
        ramp = [s for s in samples if s[0] >= first[0] + 3]
        if len(ramp) >= 2:
            steady = (ramp[-1][1] - ramp[0][1]) / max(ramp[-1][0] - ramp[0][0], 0.5)
    per_sec = [round((samples[i][1] - samples[i - 2][1]) / (samples[i][0] - samples[i - 2][0]) / 1e6, 1)
               for i in range(2, len(samples), 2)]
    return {"done": done, "bytes": samples[-1][1] if samples else 0, "first_byte_s": first[0] if first else None,
            "steady_MBps": round(steady / 1e6, 2) if steady else None, "per_s_MBps": per_sec}


def parse_case(case):
    build, _, rest = case.partition(":")
    transport, *extra = rest.split(",")
    return build, transport, dict(e.split("=", 1) for e in extra)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd")
    ap.add_argument("w_ip")
    ap.add_argument("l_ip")
    ap.add_argument("rest", nargs="*")
    ap.add_argument("--wkey", required=True)
    ap.add_argument("--wknown", required=True)
    ap.add_argument("--lkey", required=True)
    ap.add_argument("--lknown", required=True)
    ap.add_argument("--build", action="append", default=[])
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--out", default="win-results.jsonl")
    a = ap.parse_args()
    wbox = Box("Administrator", a.w_ip, a.wkey, a.wknown)
    lbox = Box("root", a.l_ip, a.lkey, a.lknown)
    win = Windows(wbox)
    out = open(a.out, "a")

    def record(res):
        print(json.dumps({k: v for k, v in res.items() if k not in ("per_s_MBps", "samples")}), flush=True)
        out.write(json.dumps(res) + "\n")
        out.flush()

    if a.cmd == "setup":
        wbox.run(f"New-Item -ItemType Directory -Force {UT} | Out-Null; "
                 f"New-NetFirewallRule -DisplayName ut-tcp -Direction Inbound -Protocol TCP -LocalPort {PEER_PORT} "
                 f"-Action Allow -Profile Any | Out-Null; "
                 f"New-NetFirewallRule -DisplayName ut-udp -Direction Inbound -Protocol UDP -LocalPort {PEER_PORT} "
                 f"-Action Allow -Profile Any | Out-Null; 'ok'")
        for b in a.build:
            name, path = b.split("=", 1)
            wbox.run(f"New-Item -ItemType Directory -Force {UT}/{name} | Out-Null")
            wbox.put(path, f"{UT}/{name}/rookparcel-nox.exe")
        with tempfile.TemporaryDirectory() as d:
            lbox.get("/root/ut/pay.torrent", os.path.join(d, "pay.torrent"))
            wbox.put(os.path.join(d, "pay.torrent"), f"{UT}/pay.torrent")
        print(wbox.run("Get-ChildItem C:/ut -Recurse -File | ForEach-Object { $_.FullName + ' ' + $_.Length }"))
        return

    with tempfile.TemporaryDirectory() as d:
        lbox.get("/root/ut/pay.torrent", os.path.join(d, "pay.torrent"))
        with open(os.path.join(d, "pay.torrent"), "rb") as f:
            torrent = f.read()
    ih = info_hash(torrent)

    if a.cmd == "down":
        for case in a.rest:
            build, transport, opts = parse_case(case)
            print(f"== {time.strftime('%H:%M:%S')} down {case}", flush=True)
            linux(lbox, "stop", check=False)
            linux(lbox, "seed", "rp", transport)
            api = win.start(build, transport, opts, f"{UT}/dl")
            e0 = win.udp_errors()
            api.add(torrent, f"{UT}/dl", False)
            peers = {}

            def have():
                i = next(t for t in api.info() if t["hash"] == ih)
                if not peers:
                    peers.update(api.peers(ih))
                return i["completed"]

            m = measure(have, a.seconds, done_at=4 << 30)
            res = {"case": f"down:{case}", "dir": "linux>windows", **m, "peers": peers,
                   "win_udp_receive_errors": (win.udp_errors() or 0) - (e0 or 0), "buffers": win.buffer_log()}
            record(res)
            win.stop()
        linux(lbox, "stop", check=False)
    elif a.cmd == "up":
        # the payload a `down` case completed becomes the seed's data
        wbox.run(f"if (-not (Test-Path {UT}/seed/payload.bin)) {{ New-Item -ItemType Directory -Force {UT}/seed | "
                 f"Out-Null; Move-Item {UT}/dl/payload.bin {UT}/seed/payload.bin }}")
        for case in a.rest:
            build, transport, opts = parse_case(case)
            print(f"== {time.strftime('%H:%M:%S')} up {case}", flush=True)
            linux(lbox, "stop", check=False)
            api = win.start(build, transport, opts, f"{UT}/seed", fresh_save=False)
            api.add(torrent, f"{UT}/seed", True)
            wait_for("seeding", lambda: next(t for t in api.info() if t["hash"] == ih)["progress"] >= 1, 120)
            linux(lbox, "leech", "rp", transport, "/root/ut/pay.torrent")
            peers = {}

            def uploaded():
                i = next(t for t in api.info() if t["hash"] == ih)
                if not peers:
                    peers.update(api.peers(ih))
                return i["uploaded"]

            m = measure(uploaded, a.seconds, done_at=4 << 30)
            record({"case": f"up:{case}", "dir": "windows>linux", **m, "peers": peers, "buffers": win.buffer_log()})
            win.stop()
            linux(lbox, "stop", check=False)
    elif a.cmd == "fetchmany":
        # the 16 torrents of preparemany onto Windows, over TCP with no queue limits
        build = a.rest[0]
        linux(lbox, "stop", check=False)
        linux(lbox, "seedmany")
        api = win.start(build, "tcp", {"lt.active_downloads": "-1", "lt.active_seeds": "-1",
                                       "lt.unchoke_slots_limit": "-1"}, f"{UT}/many")
        names = lbox.run("ls /root/ut/many").split()
        torrents = []
        with tempfile.TemporaryDirectory() as d:
            for n in names:
                lbox.get(f"/root/ut/many/{n}", os.path.join(d, n))
                wbox.put(os.path.join(d, n), f"{UT}/{n}")
                with open(os.path.join(d, n), "rb") as f:
                    torrents.append(f.read())
        for t in torrents:
            api.add(t, f"{UT}/many", False)
        wait_for("all 16 complete", lambda: sum(1 for t in api.info() if t["progress"] >= 1) == len(torrents),
                 900, 5)
        print("fetched", len(torrents), flush=True)
        win.stop()
        linux(lbox, "stop", check=False)
    elif a.cmd == "many":
        label, build, seconds, kib, *extra = a.rest
        opts = dict(e.split("=", 1) for e in extra)
        linux(lbox, "stop", check=False)
        api = win.start(build, "both", opts, f"{UT}/many", fresh_save=False)
        names = sorted(n for n in wbox.run(f"Get-ChildItem {UT} -Filter *.torrent -Name").split()
                       if n != "pay.torrent")
        with tempfile.TemporaryDirectory() as d:
            for n in names:
                wbox.get(f"{UT}/{n}", os.path.join(d, n))
                with open(os.path.join(d, n), "rb") as f:
                    api.add(f.read(), f"{UT}/many", True)
        time.sleep(3)
        linux(lbox, "leechmany", kib)
        t0 = time.monotonic()
        samples = []
        while time.monotonic() - t0 < int(seconds):
            time.sleep(5)
            try:
                info = api.info()
                ls = json.loads(linux(lbox, "leechstatus"))
            except Exception as e:
                print("sample failed:", e, flush=True)
                continue
            states = {}
            for t in info:
                states[t["state"]] = states.get(t["state"], 0) + 1
            s = {"t": round(time.monotonic() - t0), "states": states,
                 "up_MBps": round(sum(t["upspeed"] for t in info) / 1e6, 2), **ls}
            samples.append(s)
            print(json.dumps(s), flush=True)
        late = samples[len(samples) // 2:]
        record({"case": f"many:{label}", "build": build, "opts": opts, "per_torrent_kib": int(kib),
                "avg_up_MBps_2nd_half": round(sum(s["leech_MBps"] for s in late) / max(len(late), 1), 2),
                "avg_receiving_2nd_half": round(sum(s["leech_receiving"] for s in late) / max(len(late), 1), 1),
                "samples": samples})
        win.stop()
        linux(lbox, "stop", check=False)
    elif a.cmd == "udpdrops":
        # udpdrops COUNT [BUFFER]: a receiver on Windows with BUFFER bytes of SO_RCVBUF (0: the
        # default) that reads nothing for 6 s while Linux sends COUNT 1200-byte datagrams; then
        # it drains. Shows what arrived against Windows' own UDP counters.
        count, buffer = int(a.rest[0]), int(a.rest[1]) if len(a.rest) > 1 else 0
        port = 50500
        wbox.run(f"if (-not (Get-NetFirewallRule -DisplayName ut-drops -ErrorAction SilentlyContinue)) {{ "
                 f"New-NetFirewallRule -DisplayName ut-drops -Direction Inbound -Protocol UDP -LocalPort {port} "
                 f"-Action Allow -Profile Any | Out-Null }}")
        ps = (
            "$s = New-Object System.Net.Sockets.Socket([Net.Sockets.AddressFamily]::InterNetwork, "
            "[Net.Sockets.SocketType]::Dgram, [Net.Sockets.ProtocolType]::Udp); "
            "'default_rcvbuf ' + $s.ReceiveBufferSize; "
            f"if ({buffer} -gt 0) {{ $s.ReceiveBufferSize = {buffer} }}; 'rcvbuf ' + $s.ReceiveBufferSize; "
            f"$s.Bind((New-Object Net.IPEndPoint([Net.IPAddress]::Any, {port}))); "
            "$c0 = Get-Counter '\\UDPv4\\Datagrams Received Errors','\\UDPv4\\Datagrams Received/sec' -ErrorAction SilentlyContinue; "
            "$n0 = (netstat -s -p udp | Select-String 'Receive Errors|Datagrams Received') -join ' | '; "
            "'before ' + $n0; 'ready'; [Console]::Out.Flush(); Start-Sleep 6; "
            "$s.ReceiveTimeout = 1500; $b = New-Object byte[] 65536; $n = 0; "
            "try { while ($true) { [void]$s.Receive($b); $n++ } } catch {}; 'received ' + $n; "
            "$n1 = (netstat -s -p udp | Select-String 'Receive Errors|Datagrams Received') -join ' | '; "
            "'after ' + $n1; "
            "(Get-Counter '\\UDPv4\\Datagrams Received Errors').CounterSamples | ForEach-Object { 'perf ' + $_.Path + ' ' + $_.CookedValue }"
        )
        recv = subprocess.Popen(["ssh"] + wbox.opts + [wbox.dest, ps], stdout=subprocess.PIPE,
                                stderr=subprocess.STDOUT, text=True)
        lines = []
        for line in recv.stdout:
            lines.append(line.rstrip())
            if line.strip() == "ready":
                break
        send = (f"python3 -c \"import socket,time;s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);"
                f"d=b'x'*1200;t=time.time()\n"
                f"for i in range({count}): s.sendto(d,('{a.w_ip}',{port}))\n"
                f"print('sent',{count},'in',round(time.time()-t,3),'s')\"")
        lines.append(lbox.run(send).strip())
        lines += [l.rstrip() for l in recv.stdout]
        recv.wait()
        res = {"case": f"udpdrops:{count}:{buffer}", "lines": lines}
        print("\n".join(lines), flush=True)
        out.write(json.dumps(res) + "\n")
        out.flush()
    else:
        raise SystemExit(f"unknown command {a.cmd}")


if __name__ == "__main__":
    main()

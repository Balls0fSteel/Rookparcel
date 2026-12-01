"""Screenshot of a Hetzner Cloud server console: request_console -> RFB over websocket -> PNG.

usage: vncshot.py <server_id> <out.png> <token file with a "MAIN TOKEN: ..." line>
Needs websockets, cryptography and pillow.
"""
import asyncio, json, re, struct, sys, urllib.request

import websockets
from cryptography.hazmat.decrepit.ciphers.algorithms import TripleDES
from cryptography.hazmat.primitives.ciphers import Cipher, modes
from PIL import Image


def token(path):
    m = re.search(r"MAIN TOKEN:\s*([A-Za-z0-9]{64})", open(path, encoding="utf-8").read())
    if not m:
        raise SystemExit(f"no MAIN TOKEN in {path}")
    return m.group(1)


def request_console(sid, token_file):
    req = urllib.request.Request(
        f"https://api.hetzner.cloud/v1/servers/{sid}/actions/request_console",
        method="POST", headers={"Authorization": f"Bearer {token(token_file)}"})
    with urllib.request.urlopen(req) as r:
        d = json.load(r)
    return d["wss_url"], d["password"]


def vnc_response(password, challenge):
    key = bytes(int(f"{b:08b}"[::-1], 2) for b in password.encode()[:8].ljust(8, b"\0"))
    enc = Cipher(TripleDES(key * 3), modes.ECB()).encryptor()
    return enc.update(challenge) + enc.finalize()


class Stream:
    def __init__(self, ws):
        self.ws, self.buf = ws, b""

    async def read(self, n):
        while len(self.buf) < n:
            m = await self.ws.recv()
            self.buf += m if isinstance(m, bytes) else m.encode()
        out, self.buf = self.buf[:n], self.buf[n:]
        return out


async def shot(sid, out, token_file):
    url, pw = request_console(sid, token_file)
    async with websockets.connect(url, subprotocols=["binary"], max_size=None) as ws:
        s = Stream(ws)
        ver = await s.read(12)
        await ws.send(b"RFB 003.008\n")
        n = (await s.read(1))[0]
        types = await s.read(n)
        if 2 in types:
            await ws.send(bytes([2]))
            await ws.send(vnc_response(pw, await s.read(16)))
        elif 1 in types:  # the websocket URL already authorizes
            await ws.send(bytes([1]))
        else:
            raise SystemExit(f"no usable security type: {list(types)} ({ver!r})")
        if struct.unpack(">I", await s.read(4))[0] != 0:
            raise SystemExit("VNC auth failed")
        await ws.send(b"\x01")
        w, h = struct.unpack(">HH", await s.read(4))
        await s.read(16)
        await s.read(struct.unpack(">I", await s.read(4))[0])
        pf = struct.pack(">BBBBHHHBBB3x", 32, 24, 0, 1, 255, 255, 255, 16, 8, 0)
        await ws.send(b"\x00\x00\x00\x00" + pf)
        await ws.send(struct.pack(">BxHi", 2, 1, 0))  # raw only
        await ws.send(struct.pack(">BBHHHH", 3, 0, 0, 0, w, h))
        img = Image.new("RGB", (w, h))
        while True:
            t = (await s.read(1))[0]
            if t == 0:
                break
            if t == 2:  # bell
                continue
            raise SystemExit(f"unexpected server message {t}")
        await s.read(1)
        (nrect,) = struct.unpack(">H", await s.read(2))
        for _ in range(nrect):
            x, y, rw, rh, enc = struct.unpack(">HHHHi", await s.read(12))
            if enc == -223:  # DesktopSize
                w, h = rw, rh
                img = Image.new("RGB", (w, h))
                continue
            if enc != 0:
                raise SystemExit(f"unexpected encoding {enc}")
            data = await s.read(rw * rh * 4)
            img.paste(Image.frombuffer("RGB", (rw, rh), data, "raw", "BGRX", 0, 1), (x, y))
        img.save(out)
        print(f"{out} {w}x{h}")


if __name__ == "__main__":
    asyncio.run(shot(sys.argv[1], sys.argv[2], sys.argv[3]))

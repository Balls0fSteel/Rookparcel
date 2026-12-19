"""Deterministic test data and v1 .torrent files for the D109 cross-OS checks."""
import hashlib, os, sys
root = sys.argv[1]
data, tdir = os.path.join(root, "data"), os.path.join(root, "torrents")
os.makedirs(tdir, exist_ok=True)
def be(x):
    if isinstance(x, int): return b"i%de" % x
    if isinstance(x, str): x = x.encode()
    if isinstance(x, bytes): return b"%d:%s" % (len(x), x)
    if isinstance(x, list): return b"l" + b"".join(be(i) for i in x) + b"e"
    return b"d" + b"".join(be(k) + be(x[k]) for k in sorted(x)) + b"e"
def content(name, size):
    out, i = bytearray(), 0
    while len(out) < size:
        out += hashlib.sha256(f"{name}:{i}".encode()).digest(); i += 1
    return bytes(out[:size])
PIECE = 32768
def make(tname, files):  # files: [(relpath, size)]; one entry without "/" = single-file torrent
    blob = b""
    for rel, size in files:
        p = os.path.join(data, *rel.split("/")); os.makedirs(os.path.dirname(p), exist_ok=True)
        c = content(rel, size); open(p, "wb").write(c); blob += c
    pieces = b"".join(hashlib.sha1(blob[i:i+PIECE]).digest() for i in range(0, len(blob), PIECE))
    if len(files) == 1 and "/" not in files[0][0]:
        info = {"name": files[0][0], "length": files[0][1]}
    else:
        top = files[0][0].split("/")[0]
        info = {"name": top, "files": [{"length": s, "path": r.split("/")[1:]} for r, s in files]}
    info.update({"piece length": PIECE, "pieces": pieces, "private": 1})
    t = {"announce": "http://127.0.0.1:9/announce", "info": info, "comment": "D109 cross-OS check"}
    open(os.path.join(tdir, tname + ".torrent"), "wb").write(be(t))
    print(tname, hashlib.sha1(be(info)).hexdigest())
make("single", [("xos-single.bin", 300000)])
make("folder", [("xos-folder/a.txt", 70000), ("xos-folder/sub/b.bin", 150000), ("xos-folder/sub/c.bin", 1)])
make("small", [("xos-small.txt", 1000)])

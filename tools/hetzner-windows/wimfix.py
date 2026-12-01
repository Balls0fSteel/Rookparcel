"""Copy a WIM off a flaky CD and repair the unreadable parts from another WIM.

    wimfix.py copy <src> <dst> <bad.json>     copy, zero-filling unreadable 2 KiB sectors
    wimfix.py repair <dst> <donor> <bad.json>  splice blobs hit by bad ranges from the donor

Hetzner's Server 2025 English ISO (id 115603) sometimes returns I/O errors for one MiB (2048-byte
LBAs 417280-417791, inside Defender's MpAsBase.vdm) on some hosts. The German ISO of the same build
holds the same blob (same SHA-1), so its stored bytes replace the damaged ones. Runs in the rescue
system (Debian python3, standard library only); wimlib-imagex verify is the final check.
"""
import hashlib, json, os, struct, sys

SECTOR = 2048
CHUNK = 16 << 20


def read_tolerant(fd, off, n, bad):
    try:
        b = os.pread(fd, n, off)
        if len(b) == n:
            return b
    except OSError:
        pass
    if n > SECTOR:
        step = 64 << 10 if n > (64 << 10) else SECTOR
        return b"".join(read_tolerant(fd, o, min(step, off + n - o), bad) for o in range(off, off + n, step))
    for _ in range(3):
        try:
            b = os.pread(fd, n, off)
            if len(b) == n:
                return b
        except OSError:
            pass
    bad.append([off, off + n])
    return b"\0" * n


def copy(src, dst, bad_json):
    fi = os.open(src, os.O_RDONLY)
    fo = os.open(dst, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    size, bad = os.fstat(fi).st_size, []
    for off in range(0, size, CHUNK):
        os.pwrite(fo, read_tolerant(fi, off, min(CHUNK, size - off), bad), off)
    os.close(fo)
    merged = []
    for a, b in sorted(bad):
        if merged and a <= merged[-1][1]:
            merged[-1][1] = max(merged[-1][1], b)
        else:
            merged.append([a, b])
    json.dump(merged, open(bad_json, "w"))
    print(f"copied {size} bytes, unreadable: {sum(b - a for a, b in merged)} bytes in {len(merged)} ranges")


def blob_table(path):
    """{sha1: (offset, stored size, original size, flags)} from the WIM's lookup table."""
    with open(path, "rb") as f:
        hdr = f.read(208)
        if hdr[:8] != b"MSWIM\0\0\0":
            raise SystemExit(f"{path}: not a WIM")
        size_flags, off, _orig = struct.unpack_from("<QQQ", hdr, 48)
        if (size_flags >> 56) & 0x04:
            raise SystemExit(f"{path}: compressed lookup table not supported")
        f.seek(off)
        table = f.read(size_flags & 0x00FFFFFFFFFFFFFF)
    blobs = {}
    for i in range(0, len(table) - 49, 50):
        sf, o, orig, _part, _refs = struct.unpack_from("<QQQHI", table, i)
        blobs[table[i + 30:i + 50]] = (o, sf & 0x00FFFFFFFFFFFFFF, orig, sf >> 56)
    return blobs


def repair(dst, donor, bad_json):
    bad = json.load(open(bad_json))
    mine, theirs = blob_table(dst), blob_table(donor)
    hit = {h: e for h, e in mine.items() if any(e[0] < b and a < e[0] + e[1] for a, b in bad)}
    covered = [r for r in bad if any(e[0] <= r[0] and r[1] <= e[0] + e[1] for e in hit.values())]
    if len(covered) != len(bad):
        raise SystemExit("a bad range is not inside a single blob (header, table or metadata?)")
    fo = os.open(dst, os.O_WRONLY)
    with open(donor, "rb") as d:
        for h, (o, stored, orig, flags) in hit.items():
            e = theirs.get(h)
            if not e or e[1] != stored or e[2] != orig or (e[3] ^ flags) & 0x14:
                raise SystemExit(f"blob {h.hex()} not in the donor with the same stored form")
            d.seek(e[0])
            data = d.read(stored)
            if len(data) != stored:
                raise SystemExit("short read from the donor")
            if not flags & 0x04 and hashlib.sha1(data).digest() != h:
                raise SystemExit(f"donor blob {h.hex()} does not match its hash")
            os.pwrite(fo, data, o)
            print(f"replaced blob {h.hex()} ({stored} bytes at {o})")
    os.fsync(fo)
    os.close(fo)


if __name__ == "__main__":
    cmd, *a = sys.argv[1:]
    {"copy": copy, "repair": repair}[cmd](*a)

#!/usr/bin/env python3
"""Reassembles one direction of a uTP connection from a pcap (Ethernet, IPv4/UDP) and reports
what a receiver would have trouble with: resends whose bytes differ from the first copy,
extension chains, and where the BitTorrent message framing breaks.

    utp_pcap.py capture.pcap
"""
import struct
import sys
from collections import Counter


def packets(path):
    with open(path, "rb") as f:
        hdr = f.read(24)
        magic = struct.unpack("<I", hdr[:4])[0]
        endian = "<" if magic in (0xA1B2C3D4, 0xA1B23C4D) else ">"
        linktype = struct.unpack(endian + "I", hdr[20:24])[0]
        while True:
            rh = f.read(16)
            if len(rh) < 16:
                return
            ts, tus, incl, orig = struct.unpack(endian + "IIII", rh)
            data = f.read(incl)
            off = 14 if linktype == 1 else 16 if linktype == 113 else 0
            ip = data[off:]
            if ip[0] >> 4 != 4:
                continue
            ihl = (ip[0] & 15) * 4
            if ip[9] != 17:
                continue
            udp = ip[ihl:]
            ulen = struct.unpack(">H", udp[4:6])[0]
            yield ts + tus / 1e6, udp[8:ulen], orig - off - ihl - 8 != ulen - 8


def main(path):
    first = {}   # seq -> payload of the first copy
    diff = []
    ext_kinds = Counter()
    types = Counter()
    truncated = 0
    for t, d, cut in packets(path):
        if len(d) < 20:
            continue
        typ, ver = d[0] >> 4, d[0] & 15
        if ver != 1:
            continue
        types[typ] += 1
        ext = d[1]
        seq, ack = struct.unpack(">HH", d[16:20])
        p = 20
        chain = []
        while ext:
            nxt, ln = d[p], d[p + 1]
            chain.append((ext, ln))
            p += 2 + ln
            ext = nxt
        ext_kinds[tuple(chain)] += 1
        if typ != 0:
            continue
        payload = d[p:]
        if cut:
            truncated += 1
        if seq in first:
            if first[seq] != payload and not cut:
                diff.append((t, seq, first[seq][:24].hex(), payload[:24].hex(), len(first[seq]), len(payload)))
        else:
            first[seq] = payload
    print("types", dict(types), "data seqs", len(first), "truncated", truncated)
    print("extension chains", ext_kinds.most_common(8))
    print("resends that differ:", len(diff))
    for x in diff[:10]:
        print("  ", x)
    # the stream, from the lowest sequence number up (wrap-aware)
    seqs = sorted(first)
    if seqs and seqs[-1] - seqs[0] > 0x8000:
        seqs = sorted(first, key=lambda s: (s + 0x8000) & 0xFFFF)
    gaps = [(a, b) for a, b in zip(seqs, seqs[1:]) if (b - a) & 0xFFFF != 1]
    print("seq range", seqs[0], seqs[-1], "gaps", gaps[:10])
    stream = b"".join(first[s] for s in seqs)
    i = stream.find(b"\xff\xff\xff\xff")
    print("stream bytes", len(stream), "first ffffffff at", i)
    if i >= 0:
        # which packet holds it
        pos = 0
        for s in seqs:
            if pos + len(first[s]) > i:
                print("  in packet seq", s, "offset", i - pos, "len", len(first[s]), first[s][:48].hex())
                break
            pos += len(first[s])


if __name__ == "__main__":
    main(sys.argv[1])

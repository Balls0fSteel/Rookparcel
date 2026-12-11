#!/usr/bin/env python3
"""Writes a small single-file .torrent (made-up pieces) to argv[1]: the Add New Torrent dialog's
sample for the GUI audits. Nothing is downloaded from it: it has no tracker."""
import sys

def benc(v):
    if isinstance(v, int):
        return b"i%de" % v
    if isinstance(v, str):
        v = v.encode()
    if isinstance(v, bytes):
        return b"%d:%s" % (len(v), v)
    if isinstance(v, dict):
        return b"d" + b"".join(benc(k) + benc(v[k]) for k in sorted(v)) + b"e"
    raise TypeError(v)

info = {"name": "audit-sample-file.iso", "length": 4 * 262144, "piece length": 262144,
        "pieces": bytes(range(80))}
with open(sys.argv[1], "wb") as f:
    f.write(benc({"info": info, "comment": "Rookparcel GUI audit sample"}))

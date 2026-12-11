#!/usr/bin/env python3
"""Groups the cut.txt files of one audit (OUT/<lang>/cut.txt, from mac.sh or gtk.sh) by widget
and string: one line per string table key (or per text, for texts that are no translation)
and class, with the languages it is cut in, the worst need/has, the place and the text in the
worst language.

    python3 tools/gui-audit/merge.py OUT [PLATFORM] > findings.txt
"""
import os
import re
import sys


def main():
    out = sys.argv[1]
    platform = sys.argv[2] if len(sys.argv) > 2 else os.path.basename(os.path.normpath(out))
    groups = {}
    missing = []
    for lang in sorted(os.listdir(out)):
        path = os.path.join(out, lang, "cut.txt")
        if not os.path.isdir(os.path.join(out, lang)):
            continue
        if not os.path.exists(path):
            missing.append(lang)
            continue
        for line in open(path, encoding="utf-8"):
            parts = [p.strip() for p in line.rstrip("\n").split(" | ")]
            if len(parts) < 5:
                continue
            place, cls, nh, key = parts[:4]
            text = " | ".join(parts[4:])
            need, has = (float(x) for x in nh.split(","))
            ident = (cls, key) if key != "-" else (cls, re.sub(r"\d+", "#", text))
            g = groups.setdefault(ident, {})
            old = g.get(lang)
            if old is None or need - has > old[0] - old[1]:
                g[lang] = (need, has, place, text)
    rows = []
    for (cls, ident), langs in groups.items():
        worst_lang, (need, has, place, text) = max(langs.items(), key=lambda kv: kv[1][0] - kv[1][1])
        is_key = re.fullmatch(r"[A-Za-z0-9]+\*?", ident) is not None
        langs_text = " ".join(
            f"{l}({v[0]:.0f}/{v[1]:.0f})" for l, v in sorted(langs.items(), key=lambda kv: kv[1][1] - kv[1][0])
        )
        rows.append((
            -len(langs),
            f"{platform} | {place} | {cls} | {len(langs)}: {langs_text} | "
            f"{ident if is_key else '-'}: {text} (worst: {worst_lang} {need:.0f}/{has:.0f})",
        ))
    for _, r in sorted(rows):
        print(r)
    if missing:
        print(f"# no cut.txt for: {' '.join(missing)}")


if __name__ == "__main__":
    main()

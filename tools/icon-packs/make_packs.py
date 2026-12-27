#!/usr/bin/env python3
"""Builds the icon packs that ship beside a release (D91, docs/ICON-PACKS.md).

  rookparcel-icons-<version>.zip         every built-in icon in the pack layout, to start a
                                         pack from (pack id "builtin-copy")
  rookparcel-icon-pack-bold-<version>.zip  "Bold 1.2": the toolbar Rookparcel had before
                                         1.2.99, from the bold set (pack id "bold-1-2")

Each zip holds one folder, `<pack id>/`, to unpack into the `icons` folder beside the
settings. The IDs are read from `crates/frontend/src/icons.rs`, the programs' own list, so a
pack never names an icon the programs do not know.

  python3 tools/icon-packs/make_packs.py --out DIR [--version X.Y.Z]
  python3 tools/icon-packs/make_packs.py --ids       # the ID tables, as Markdown
  python3 tools/icon-packs/make_packs.py --sheet PNG # a picture of every icon with its ID
                                                     # (needs Pillow; for the wiki)

Standard library only, except --sheet.
"""

import argparse
import io
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ICONS_RS = ROOT / "crates" / "frontend" / "src" / "icons.rs"
TOOLBAR_DIR = ROOT / "assets" / "toolbar-icons"
BOLD_DIR = ROOT / "assets" / "ui-icon-explorations"

TOOLBAR_SIZES = [16, 20, 24, 32, 48]
STATE_SIZES = [16, 20, 24, 32]
# a zip entry's fixed time, so the same sources give the same bytes
STAMP = (2026, 1, 1, 0, 0, 0)


def ids():
    """(toolbar, states, ui) artwork IDs, in the programs' order."""
    src = ICONS_RS.read_text(encoding="utf-8")

    def block(start):
        i = src.index(start)
        j = src.index("}", i)
        entries = []
        for line in src[i + len(start):j].splitlines():
            line = line.partition("//")[0].strip()
            if not line:
                continue
            match = re.fullmatch(r'\w+\s*=>\s*"([a-z0-9-]+)",?', line)
            if not match or match[1] in entries:
                raise ValueError(f"Unexpected or duplicate icon in {start}: {line}")
            entries.append(match[1])
        if not entries:
            raise ValueError(f"No icons found in {start}")
        return entries

    toolbar = block("toolbar_icons! {")
    states = block("    StateIcon {")
    ui = block("    UiIcon {")
    return toolbar, states, ui


def version():
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'\[workspace\.package\][^\[]*?version\s*=\s*"([^"]+)"', text, re.S)
    return m.group(1)


def add(z, name, data):
    info = zipfile.ZipInfo(name, STAMP)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = 0o644 << 16
    z.writestr(info, data)


def pack_ini(name, ver, notes):
    lines = [
        f"name={name}",
        "author=Rookparcel",
        f"version={ver}",
        "license=PolyForm Noncommercial 1.0.0 (as Rookparcel's artwork)",
        "url=https://github.com/Balls0fSteel/Rookparcel/wiki/Icon-packs",
        "",
    ]
    return "\n".join([f"; {n}" for n in notes] + lines)


def builtin_zip(ver):
    toolbar, states, ui = ids()
    pid = "builtin-copy"
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as z:
        add(z, f"{pid}/pack.ini", pack_ini(
            "Built-in (copy)", ver,
            ["Rookparcel's own icons in the pack layout: copy this folder, rename it (a-z, 0-9, -)",
             "and change the name below, then replace the PNG files you want to change.",
             "Delete the files you keep as they are: an icon a pack lacks stays the built-in one."]))
        for dark in (False, True):
            sub = "png-dark" if dark else "png"
            suffix = "-dark" if dark else ""
            for size in TOOLBAR_SIZES:
                for i in toolbar:
                    add(z, f"{pid}/toolbar{suffix}/{size}/{i}.png",
                        (TOOLBAR_DIR / sub / str(size) / f"{i}.png").read_bytes())
            for size in STATE_SIZES:
                for folder, names in (("states", states), ("ui", ui)):
                    for i in names:
                        add(z, f"{pid}/{folder}{suffix}/{size}/{i}.png",
                            (BOLD_DIR / sub / "bold" / str(size) / f"{i}.png").read_bytes())
    return buf.getvalue()


def bold_zip(ver):
    toolbar, _, _ = ids()
    pid = "bold-1-2"
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as z:
        add(z, f"{pid}/pack.ini", pack_ini(
            "Bold 1.2", ver,
            ["The toolbar of Rookparcel 1.2.98 and earlier (the bold set, with the magnet for",
             "Add Torrent from URL). Toolbar icons only: everything else stays built in."]))
        for dark in (False, True):
            sub = "png-dark" if dark else "png"
            suffix = "-dark" if dark else ""
            for size in TOOLBAR_SIZES:
                for i in toolbar:
                    add(z, f"{pid}/toolbar{suffix}/{size}/{i}.png",
                        (BOLD_DIR / sub / "bold" / str(size) / f"{i}.png").read_bytes())
    return buf.getvalue()


def markdown():
    toolbar, states, ui = ids()
    out = []
    for title, names in (("toolbar", toolbar), ("states", states), ("ui", ui)):
        out.append(f"`{title}/` ({len(names)}): " + ", ".join(f"`{n}`" for n in names))
        out.append("")
    return "\n".join(out)


def sheet(path):
    from PIL import Image, ImageDraw, ImageFont

    toolbar, states, ui = ids()
    font_path = next((p for p in (Path("C:/Windows/Fonts/segoeui.ttf"),
                                  Path("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")) if p.exists()), None)
    font = ImageFont.truetype(str(font_path), 13) if font_path else ImageFont.load_default()
    head = ImageFont.truetype(str(font_path), 16) if font_path else font
    cols, cell_w, cell_h = 5, 215, 34
    sections = [("toolbar/", toolbar, TOOLBAR_DIR / "png" / "24", 24),
                ("states/", states, BOLD_DIR / "png" / "bold" / "24", 24),
                ("ui/", ui, BOLD_DIR / "png" / "bold" / "24", 24)]
    rows = sum(1 + -(-len(n) // cols) for _, n, _, _ in sections)
    img = Image.new("RGBA", (cols * cell_w + 20, rows * cell_h + 20), (255, 255, 255, 255))
    d = ImageDraw.Draw(img)
    y = 10
    for title, names, folder, px in sections:
        d.text((10, y + 8), title, fill=(0, 0, 0, 255), font=head)
        y += cell_h
        for n, name in enumerate(names):
            x = 10 + (n % cols) * cell_w
            icon = Image.open(folder / f"{name}.png").convert("RGBA")
            img.alpha_composite(icon, (x, y + (cell_h - px) // 2))
            d.text((x + px + 8, y + 9), name, fill=(40, 40, 40, 255), font=font)
            if n % cols == cols - 1 or n == len(names) - 1:
                y += cell_h
    img.convert("RGB").save(path, optimize=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", type=Path, help="write the two zips here")
    ap.add_argument("--version", help="the release version (default: Cargo.toml's)")
    ap.add_argument("--ids", action="store_true", help="print the ID lists as Markdown")
    ap.add_argument("--sheet", type=Path, help="write a picture of every icon with its ID")
    a = ap.parse_args()
    if a.ids:
        print(markdown())
    if a.sheet:
        sheet(a.sheet)
    if a.out:
        ver = a.version or version()
        a.out.mkdir(parents=True, exist_ok=True)
        for name, data in ((f"rookparcel-icons-{ver}.zip", builtin_zip(ver)),
                           (f"rookparcel-icon-pack-bold-{ver}.zip", bold_zip(ver))):
            (a.out / name).write_bytes(data)
            print(f"{name}: {len(data)} bytes")
    if not (a.ids or a.sheet or a.out):
        ap.print_help()
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())

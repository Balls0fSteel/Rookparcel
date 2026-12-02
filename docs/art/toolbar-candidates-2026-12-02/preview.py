"""Slices the four candidate sheets into the 11 toolbar icons and draws them at toolbar sizes
beside the icons Rookparcel ships now, on a light and a dark background."""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

REPO = Path(__file__).resolve().parents[3]
# python preview.py <folder with the sheets> <output folder>: writes icons/ (128 px slices)
# and preview-{light,dark}-{1x,2x}.png there
OUT_SHEETS = Path(sys.argv[1])
DEST = Path(sys.argv[2])
NAMES = ["add-torrent", "add-url", "create-torrent", "remove", "start", "pause", "stop",
         "queue-up", "queue-down", "rss", "preferences"]
SIZES = [16, 20, 24, 32]


def grid_boxes(w, h, rows=3, cols=4, bands=None):
    out = []
    for i in range(11):
        r, c = divmod(i, cols)
        x0, x1 = c * w // cols, (c + 1) * w // cols
        if bands:
            y0, y1 = bands[r]
        else:
            y0, y1 = r * h // rows, (r + 1) * h // rows
        out.append((x0, y0, x1, y1))
    return out


SETS = {
    "A Gemini duotone": ("gemini-a-duotone.jpg", None),
    "B Gemini classic": ("gemini-b-classic.jpg", [
        (40, 30, 225, 228), (290, 35, 480, 228), (552, 30, 735, 228), (808, 30, 985, 228),
        (45, 285, 212, 478), (300, 285, 462, 478), (548, 290, 732, 474), (800, 282, 990, 476),
        (32, 538, 222, 732), (288, 545, 482, 732), (542, 545, 738, 732)]),
    "C Gemini bold glyph": ("gemini-c-bold-glyph.jpg", "C"),
    "D GPT crisp": ("gpt-d-crisp.png", None),
}


def color_to_alpha(img):
    """White to transparent, keeping anti-aliased edges (GIMP's color-to-alpha against white)."""
    img = img.convert("RGB")
    px = img.load()
    out = Image.new("RGBA", img.size)
    po = out.load()
    for y in range(img.height):
        for x in range(img.width):
            r, g, b = px[x, y]
            a = max(255 - r, 255 - g, 255 - b)
            if a < 12:
                po[x, y] = (0, 0, 0, 0)
                continue
            f = a / 255
            un = lambda c: max(0, min(255, round((c - 255 * (1 - f)) / f)))
            po[x, y] = (un(r), un(g), un(b), a)
    return out


def icon_from(cell):
    a = color_to_alpha(cell)
    bbox = a.getchannel("A").point(lambda v: 255 if v > 40 else 0).getbbox()
    a = a.crop(bbox)
    side = max(a.size)
    sq = Image.new("RGBA", (side, side))
    sq.paste(a, ((side - a.width) // 2, (side - a.height) // 2))
    return sq


def at_size(icon, s):
    inner = s - 2 if s >= 20 else s - 1
    small = icon.resize((inner, inner), Image.LANCZOS)
    canvas = Image.new("RGBA", (s, s))
    canvas.paste(small, ((s - inner) // 2, (s - inner) // 2))
    return canvas


def main():
    (DEST / "icons").mkdir(parents=True, exist_ok=True)
    rows = {}
    for label, (fname, boxes) in SETS.items():
        sheet = Image.open(OUT_SHEETS / fname)
        w, h = sheet.size
        if boxes is None:
            boxes = grid_boxes(w, h)
        elif boxes == "C":
            boxes = grid_boxes(w, h, bands=[(55, 260), (395, 595), (715, 915)])
            boxes = [(x0 + 25, y0, x1 - 25, y1) for (x0, y0, x1, y1) in boxes]
        key = label.split()[0]
        icons = []
        for name, box in zip(NAMES, boxes):
            ic = icon_from(sheet.crop(box))
            ic.resize((128, 128), Image.LANCZOS).save(DEST / "icons" / f"{key}-{name}-128.png")
            icons.append(ic)
        rows[label] = icons

    font = ImageFont.load_default()
    for theme, bg, fg, src in (("light", (243, 243, 243), (30, 30, 30), "png"),
                               ("dark", (32, 32, 32), (230, 230, 230), "png-dark")):
        cur = [Image.open(REPO / "assets/ui-icon-explorations" / src / "bold/64" / f"{n}.png")
               .convert("RGBA") for n in NAMES]
        all_rows = [("Now (bold)", None, cur)] + [(k, None, v) for k, v in rows.items()]
        pad, gap, label_w = 6, 4, 130
        widths = [len(NAMES) * (s + gap) + 12 for s in SIZES]
        W = label_w + sum(widths) + pad
        rh = max(SIZES) + 10
        H = 18 + len(all_rows) * rh + pad
        img = Image.new("RGBA", (W, H), bg + (255,))
        d = ImageDraw.Draw(img)
        x = label_w
        for s, wdt in zip(SIZES, widths):
            d.text((x, 4), f"{s} px", fill=fg, font=font)
            x += wdt
        for ri, (label, _, icons) in enumerate(all_rows):
            y = 18 + ri * rh
            d.text((pad, y + rh // 2 - 6), label, fill=fg, font=font)
            x = label_w
            for s, wdt in zip(SIZES, widths):
                for i, ic in enumerate(icons):
                    if label.startswith("Now"):
                        p = REPO / "assets/ui-icon-explorations" / src / "bold" / str(s) / f"{NAMES[i]}.png"
                        small = Image.open(p).convert("RGBA")
                    else:
                        small = at_size(ic, s)
                    img.alpha_composite(small, (x + i * (s + gap), y + (max(SIZES) - s) // 2 + 4))
                x += wdt
        img.save(DEST / f"preview-{theme}-1x.png")
        img.resize((img.width * 2, img.height * 2), Image.NEAREST).save(DEST / f"preview-{theme}-2x.png")
    print("ok")


main()

# Changelog archive: 2026-12-02 (1.2.99)

Moved verbatim from the root `CHANGELOG.md` on 2026-12-04_002712_1796340432.

## 2026-12-02_234352_1796251432: 1.2.99 on the Mac VM; icon packs planned (D91 proposed)

- **The owner asked** to test on the Mac VM, then to explore and plan icon pack theming.
- **Mac VM (macOS 15.8, demo of 40):** 1.2.99 built and ran; the toolbar shows SF Symbols in light and dark (the new PNGs are only its fallback), the General tab's address label is whole, a saved `ui.files_order` came back (# Pieces after Name). The screen was unlocked after a fresh boot, with display sleep and the screen saver already off.
- **Icon packs:** a survey of every icon kind and loader (subagent, checked against the source), then [ICON-PACKS.md](docs/ICON-PACKS.md): PNG folders in our export layout, per-icon fallback, `ui.icon_pack` per profile, Win32/GTK/Mac scope, no Web UI, and a hardened decoder first: today's `decode_png` has no size cap (a small file can ask for gigabytes) and reads only RGBA and palette PNGs. Four choices wait for the owner.

## 2026-12-02_232012_1796250012: 1.2.99, the toolbar's new icons (candidate C, D90)

- **The owner chose** candidate C of the toolbar candidates ("I like the Gemini bold glyph") and asked for it as the toolbar on Windows, GTK and the Mac.
- **Built:** `assets/toolbar-icons/` (`build.cjs`, Sharp): the 11 icons redrawn as vectors in C's style, solid shapes, one colour each, light and dark palettes. Each has a 16 px grid drawing (exported at 16 and 32 px) and a 24 px one (20, 24, 48), so the sizes the toolbars use land on whole pixels; the fold, the badge's gap and its plus are masks, so they show the toolbar behind. `frontend::icons::Icon` embeds them instead of the bold set's toolbar PNGs; the bold set's other 128 icons are unchanged. The Mac keeps SF Symbols (these are its fallback).
- **Found while drawing:** a group-level `stroke` grew every filled shape by half a pixel (the queue bars merged, the plus cut became a ring); only line shapes take a stroke now. At 16 px a 1.5 px plus blurs into a dot, so 16 px keeps a 2 px one and 32 px gets C's thin one. C's chain link replaces D38's magnet (D90): its two links now overlap with a gap cut where one crosses the other.
- **Checked:** frontend icon tests (sizes, ink, transparent corner, the manifest's list); the Win32 `--demo` toolbar on the hidden desktop in light and dark; the GTK window on the Xubuntu VM (remote, against a mock nox, Xvfb): light, `Adwaita:dark` (the dark palette) and `GDK_SCALE=2`, all sharp. Not run on the Mac (SF Symbols there) or at 125/150 % in Win32.

# Toolbar icons

The 11 toolbar buttons' icons, from 1.2.99 on (D90): candidate C of
[docs/art/toolbar-candidates-2026-12-02](../../docs/art/toolbar-candidates-2026-12-02/README.md),
which the owner chose, redrawn as vectors. Solid shapes, one colour each, a light and a dark
palette. The rest of the UI artwork (state icons, menus, categories) stays in
`assets/ui-icon-explorations` (D27).

![The icons at 16, 20, 24, 32 and 48 px, light and dark](preview-2x.png)

## Drawing

`build.cjs` holds every drawing. Each icon has two:

- a **16 px grid** drawing, exported at 16 and 32 px;
- a **24 px grid** drawing, exported at 20, 24 and 48 px.

So the sizes the toolbars use most (Win32: 24, 32 and 48 px at 100, 150 and 200 %; GTK: the
32 px image at 16 logical px; the Mac's fallback: 24 and 48) are drawn on whole pixels, not
scaled. Cut-outs (a page's fold, the gap round a badge, the badge's plus or sparkle, where one
chain link crosses the other) are SVG masks, so they show the toolbar behind them in either
theme.

- Only line shapes (`stroke(...)`, the chain) take a stroke. A stroke set on a whole group
  grows every filled shape by half a pixel: the queue bars merged and the plus became a ring.
- At 16 px the badge keeps a 2 px plus (a 1.5 px one blurs into a dot); 32 px gets the thinner
  plus C draws.
- Colours: `PALETTES` in `build.cjs`, also in `manifest.json`.

## Files

| Path | Contents |
|---|---|
| `build.cjs` | the drawings, the palettes, the export and the preview |
| `svg{,-dark}/<size>/<id>.svg` | the SVG rendered at each size |
| `png{,-dark}/<size>/<id>.png` | the PNGs `crates/frontend/src/icons.rs` embeds |
| `manifest.json` | the IDs in toolbar order (a test compares them with `Icon::ALL`), labels, colours |
| `preview-1x.png`, `preview-2x.png` | every icon at every size on light and dark toolbar colours; `-2x` doubled with nearest neighbour |

## Rebuild

Sharp is the only dependency (not in the repository; see the bold set's README):

```text
node build.cjs --sharp <absolute path to sharp>
```

The build checks every PNG's size, that it has ink and that its corner is transparent. Renaming
or removing an export breaks the application build.

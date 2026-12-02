# Toolbar icon candidates (2026-12-02)

The owner found the toolbar's icons (the bold set in `assets/ui-icon-explorations`) hard to read
("still look very potato"). These are four generated candidate styles for the 11 toolbar
buttons, for choosing a direction. Nothing here is wired into the programs.

| Set | Made with | Style asked for | Sheet |
| --- | --- | --- | --- |
| A | Gemini (agy, `gemini-4-hydrogen-low`) | flat duotone, Fluent-like: dark outline, soft fills | [gemini-a-duotone.jpg](gemini-a-duotone.jpg) |
| B | Gemini (agy) | classic XP/7-era glossy toolbar icons | [gemini-b-classic.jpg](gemini-b-classic.jpg) |
| C | Gemini (agy) | bold solid glyphs, one colour each | [gemini-c-bold-glyph.jpg](gemini-c-bold-glyph.jpg) |
| D | GPT (Codex image generation) | crisp single-colour line and solid icons | [gpt-d-crisp.png](gpt-d-crisp.png) |

Each sheet's exact prompt is beside it (`*.prompt.txt`). B and C drew labels into the sheet
although the prompt said not to, and B drew the gear twice; the slices leave those out.

## Previews at toolbar sizes

[preview-light-2x.png](preview-light-2x.png) and [preview-dark-2x.png](preview-dark-2x.png)
show the current icons ("Now (bold)") above each candidate at 16, 20, 24 and 32 px, doubled
with nearest-neighbour so single pixels stay visible; the `-1x` files are the true size.
`slices/` holds every candidate icon cut from its sheet at 128 px.

The candidates were cut out with a colour-to-alpha against white, so on the dark background a
grey or dark part (A's outlines, the stop squares, the gears) nearly disappears. That shows
what a dark-theme variant has to change, not how a dark variant would look: whichever set is
chosen needs its own dark colours, as the bold set has `png-dark`.

What the previews show:

- **C** and **D** stay the most legible at 16 px: solid or heavy shapes with one colour each.
  D's page outlines are thin at 16 px; C's filled pages read better there.
- **A**'s soft fills turn pale and its outlines blur at 16 px; it needs 24 px or more.
- **B** carries the most detail (gloss, pencils, stacked bars) and turns muddy at 16 px,
  though it looks the most like a classic desktop client at 24-32 px.
- All four fix what the bold set is criticised for: the narrow add/create pages that read as a
  "D" and the add-URL magnet that reads as headphones (the 2026-11-05 review in
  `docs/art/rookparcel-ui-2026-11-05/README.md`).

## Chosen: C (2026-12-02, D90)

The owner chose C. It is redrawn as vectors in `assets/toolbar-icons` and is the toolbar from 1.2.99 on.

## Next step, once a direction is chosen (as planned before the choice)

Redraw the chosen set as vectors in the existing pipeline (`assets/ui-icon-explorations`,
`build.cjs`), with light and dark colours, and check real 16/20/24 px exports on every
platform. A raster sheet like these is not used as is: its sizes and stroke weights are not
consistent enough between icons.

`preview.py` rebuilds the previews from the sheets (Pillow, run from the repository's Python
environment).

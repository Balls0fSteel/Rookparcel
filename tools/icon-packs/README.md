# Icon packs

`make_packs.py` builds the icon packs that ship beside each release (D91,
[ICON-PACKS.md](../../docs/ICON-PACKS.md)); the release job runs it.

| File | Pack ID | What |
|---|---|---|
| `rookparcel-icons-<version>.zip` | `builtin-copy` | every built-in icon (toolbar, states, ui; light and dark; every embedded size) in the pack layout, to start a pack from |
| `rookparcel-icon-pack-bold-<version>.zip` | `bold-1-2` | "Bold 1.2": the toolbar of 1.2.98 and earlier, from the bold set in `assets/ui-icon-explorations` |

```sh
python3 tools/icon-packs/make_packs.py --out dist            # the two zips (Cargo.toml's version)
python3 tools/icon-packs/make_packs.py --ids                 # the ID lists as Markdown
python3 tools/icon-packs/make_packs.py --sheet docs/wiki/images/icon-pack-ids.png
```

The IDs come from `crates/frontend/src/icons.rs`, the programs' own lists. The zips are
reproducible (fixed entry times). `--sheet` needs Pillow and draws the light icons at 24 px with
their IDs for the wiki's [Icon packs](../../docs/wiki/Icon-packs.md) page; redraw it when an
icon or ID changes.

µTorrent 2.2.1 skins (`toolbar.bmp`, `tstatus.bmp`) are not converted yet: the converter waits
for a real skin to confirm their tile order.

# Icon packs (D91, approved 2026-12-03)

The owner's wish (PLAN item H, D56): included and third-party icon sets, with no extra resource
use for anyone who does not use one. The owner approved this design as proposed
(D91); slices 1-5 are built (1.2.100). The µTorrent converter is not written: no sample skin
could be found, and today's `.btskin` files also carry colours (see "µTorrent skins").

## What there is today

Every icon is compiled into the programs (`crates/frontend/src/icons.rs`, `include_bytes!`);
nothing is read from disk.

| Icons | How many | Win32 | GTK | Mac | Web UI |
|---|---|---|---|---|---|
| Toolbar (`Icon`, D90, `assets/toolbar-icons`) | 11 × 16/20/24/32/48 px, light and dark | image lists from DIBs; the disabled look is computed; mirrored back in RTL | the 32 px image at 16 logical px | SF Symbols; the PNGs only as a fallback | text buttons |
| States (`StateIcon`, D27): torrent list, Trackers tab, status bar | 24 × 16/20/24/32, light and dark | Windows' icon loader into image lists | GDK textures (32 px) | `NSImage` (16 + 32) | row colours |
| Navigation (`UiIcon`, D27): categories, detail tabs, Preferences pages, Win32 menus | 69 × 16/20/24/32, light and dark | image lists; menu bitmaps | category list, tabs, Preferences | the sidebar only; Preferences and menus are SF Symbols (D61) | none |
| Flags (D82) | 250 countries × 3 strip sizes | image list per DPI | textures | bitmaps | CSS sprites |
| App and tray icon | 8 sizes | the exe's icon resource | an icon theme folder it writes | the bundle's icon | favicon |

Win32 rebuilds every image list on a DPI or theme change (`apply_dpi`), and GTK repaints its
themed images when the theme turns dark or light (`follow_theme`), so both already have the place
where a pack switch would hook in. The Mac caches its images forever (`images.rs` `CACHE`).

µTorrent 2.2.1 read `toolbar.bmp` and `tstatus.bmp` (horizontal strips) from its settings
folder, and people shared such skins. Their tiles are documented in µTorrent's own manual (see
"µTorrent skins" below); no loose-BMP skin could be found online any more (2026-12-03).

## Proposal

### What a pack is

A folder with one PNG per icon, in the same layout as our own exports, so a pack can start
as a copy of the built-in icons:

```text
icons/<pack-id>/
  pack.ini                      name=, author=, version=, license=, url=
  toolbar/24/start.png          the toolbar, any of 16 20 24 32 48
  toolbar-dark/24/start.png     optional dark variants
  states/16/seeding.png         the 24 state icons, any of 16 20 24 32
  states-dark/16/seeding.png
  ui/16/all-torrents.png        the 69 navigation icons
  ui-dark/16/all-torrents.png
```

- **Any subset.** A missing icon, size or dark variant falls back to the built-in one, icon by
  icon. A pack of toolbar icons alone is valid.
- **Sizes.** The programs take the exact size when it is there. Otherwise they take the
  nearest larger size and shrink it (area averaging in premultiplied alpha, `icon_pack::fit`); with only smaller sizes, the largest is enlarged (a 16 px image centred in a 32 px
  slot would draw at half size on a Retina or 200 % screen). One 32 px set covers every DPI
  acceptably.
- **Dark.** Without `-dark` files the light ones are used in both themes. The author decides
  whether that is readable.
- **The IDs** are the artwork IDs (`start`, `seeding`, `all-torrents` …). The author's guide lists
  them with a picture each, generated from the manifests, and offers the built-in icons as a
  zip to start from.

### Where packs live and how one is chosen

- **The folder.** `icons/` in the application root that every profile shares (Win32 `app_root`:
  `%APPDATA%\Rookparcel`, or beside the program when portable; GTK and the Mac their default
  profile's settings folder), so a pack is installed once.
- **The choice.** `ui.icon_pack`, kept per profile as `ui.theme` is (`base_data_dir`), and taken
  over by remote windows as the theme is, so a remote window shows the icons this computer
  chose. Pick it on **Preferences > UI Settings**, beside Theme where there is one: "Icons: Built-in / <each pack's
  name>". It applies at once, through the same rebuild a theme change does.
- **No pack, no cost.** With "Built-in" chosen nothing is read; the folder is listed only
  while Preferences is open. A chosen pack's PNGs are read once, decoded at the sizes in use
  and kept as bitmaps (about 0.5 MB for every icon at three sizes, less for most packs), and
  read again only when the DPI or the theme changes. A pack that is gone at start falls back
  to Built-in and says so once in the log.

### What each front end does

- **Win32 and GTK:** the toolbar, the state icons and the navigation icons, including the
  Win32 menus. The disabled look and RTL mirroring stay computed, as now.
- **Mac:** the state icons and the sidebar. When a pack brings toolbar icons, the toolbar shows
  them instead of SF Symbols: choosing a pack is the user asking for its look. Preferences
  pages and menus keep SF Symbols.
- **Web UI:** nothing. It has no icons to replace; its look is its themes (D63).
- **Not in packs:** flags (data, not style) and the app icon (it is in the exe, the bundle and
  the desktop's icon theme, which a file in the settings folder cannot replace).

### Reading user files safely

Today's `decode_png` was written for our own embedded files. It has no limit on width and
height, so a small hostile file can ask for gigabytes, and it accepts only 8-bit RGBA and
palette PNGs. Before it reads anything from disk:

- **Caps:** at most 256 × 256 px per image, 1 MiB per file, 600 files and 16 MiB per pack;
  checked arithmetic throughout; the inflate output capped at the declared size.
- **Formats:** also RGB, grey and grey-with-alpha, the PNGs common editors write by
  default. 16-bit and interlaced PNGs are refused with a log line that says why.
- **A fuzz target** for `decode_png`, beside the existing `puff` targets.
- **One decoder:** every platform decodes pack files with it. Windows' and GDK's loaders,
  which accept other formats, are kept for our own embedded files only.
- **Folder rules:** a pack ID like the Web UI themes' (`[a-z0-9-]`, at most 40 characters);
  only the listed subfolders and `.png` files are read; no links followed.

### µTorrent skins

Not read by the programs: a BMP decoder, a tile-order table and key-colour handling would add
code and attack surface for files that come in one size, without dark variants, and cover only
the toolbar and some states. Instead, a small converter (`tools/utorrent-skin/`, Python) would
turn a skin into a pack folder.

**What survives (looked up 2026-12-03).** The skins still shared are µTorrent 2.2+ `.btskin`
files (DeviantArt, the µTorrent forums; most downloads need a sign-in or are gone). A `.btskin`
is a renamed ZIP. The µTorrent forum's 3.0 thread
([page 31](https://forum.utorrent.com/topic/70656-%C2%B5torrent-30-32-bit-stable-release/page/31/))
lists what one may hold:

- `toolbar.bmp`, `tstatus.bmp`, `tabs.bmp`: strips of 24 px and 16 px tiles, no gaps, magenta
  (`#FF00FF`) for transparency in 24-bit files; a 32-bit file may carry alpha.
- `main.ico`, `maindoc.ico`, `tray.ico`: the window, `.torrent` file and tray icons.
- `btskin`: a text file of about 150 `key:RRGGBB` colours. This is what makes `.btskin` skins
  "change more": progress bars and their text per state (`download_progress`,
  `seed_progress` …), the speed and network statistics graphs, the pieces bar, the
  scheduler grid, and the lists, sidebar, toolbar and menu backgrounds and text
  (`list_background`, `list_text`, `sidebar_background`, `toolbar_background` …).

The manual ([Settings Directory](https://documentation.help/uTorrent/AppendixB_01.html)) gives
the tile order, which maps onto our IDs:

| µTorrent file | Tiles in order | Our pack files |
|---|---|---|
| `toolbar.bmp`, 12 × 24 px | Add Torrent, Add URL, Create, Remove, Start, Pause, Stop, Up, Down, Search, Add RSS Feed, Preferences | `toolbar/24/`: `add-torrent`, `add-url`, `create-torrent`, `remove`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, (none: search), `rss`, `preferences` |
| `tstatus.bmp`, 19 × 16 px | Downloading, Seeding, Stopped, Paused, Downloading (tracker error), Seeding (tracker error), Error, Stopped and finished, Queued download, Queued seed, Active, All, Inactive, RSS × 3 (animation), RSS invalid, RSS item new, RSS item downloaded | `states/16/`: `downloading` (and `force-`), `seeding` (and `force-`), `stopped-incomplete`, `paused-incomplete` and `paused-complete`, (none: tracker errors are a column of their own here), `error`, `stopped-complete`, `queued-download`, `queued-seed`; `ui/16/`: `active`, `all-torrents`, `inactive`, `rss` (the first frame), `feed-disabled`; the RSS items have no icon here |
| `tabs.bmp`, 14 × 16 px | General, Trackers, Peers, Pieces, Files, Speed, Logger, then the same seven inactive | `ui/16/`: `general`, `trackers`, `peers`, `pieces`, `files`, `speed`, `logger` (the inactive half is not used) |

The `.ico` files are app icons, which packs do not replace. The colours have no counterpart yet:
the GUIs' colours come from the system and the theme (D63), and packs hold icons only. Taking
them over would be a colour theme, a feature of its own.

## Work, in slices

1. **Frontend:** the pack reader (`frontend::icon_pack`: listing, `pack.ini`, the per-icon,
   per-size fallback), the hardened decoder with its fuzz target, the scaler, and tests.
2. **Win32:** pack bitmaps into the toolbar, state, navigation and menu image lists; the
   Preferences combo; a live switch.
3. **GTK:** textures from pack bitmaps, the combo, the switch through `follow_theme`'s path.
4. **Mac:** the cache keyed by pack, the toolbar override, the combo.
5. **The rest:** the combo's text in 34 languages; the wiki page (five languages); the author's
   guide with the ID sheet; a built-in icons zip; one example pack. Optionally, the
   µTorrent converter, once a skin is at hand.

## The owner's choices (approved as proposed)

1. **Scope of the first version:** toolbar, states and navigation, as proposed; or the toolbar
   alone, which is about a third of the work.
2. **The Mac toolbar:** a pack replaces SF Symbols when it brings toolbar icons (proposed), or
   packs never touch the Mac toolbar.
3. **Included packs:** ship packs as downloads beside the release (proposed: the earlier bold
   toolbar as "Bold 1.2" and one more), or embed them in the programs (about 50 KB each, paid
   by everyone).
4. **µTorrent skins:** the offline converter (proposed, needs a sample skin), reading them in
   the programs, or not at all.

# Icon packs

An icon pack replaces some or all of Rookparcel's toolbar, torrent state and list icons with your own pictures. This page says how to install and choose a pack, and how to make one.

*New in 1.2.100, not in a published release yet.*

## What a pack changes

| Program | What a pack can replace |
|---|---|
| Windows | the toolbar, the torrent states (the list, the Trackers tab, the status bar's network icon), the category list, the detail tabs, the Preferences page list and the menu icons |
| Linux and the BSDs (GTK) | the toolbar, the torrent states, the category list, the detail tabs and the Preferences page list |
| macOS | the torrent states, the sidebar, and the toolbar when the pack has toolbar icons; menus and the Preferences pages keep the system's symbols |
| Web UI | nothing: it has its own themes ([Web UI](Web-UI)) |

The flags of the Peers tab and the Rookparcel program icon are not part of packs. A pack does not have to replace everything: an icon it does not have stays the built-in one.

## Installing a pack

1. Open the folder where Rookparcel keeps its settings: **File > Profiles > Open Profile Folder** while the default profile runs, or see [Where Rookparcel keeps its files](Where-Rookparcel-keeps-its-files).
2. Make a folder named `icons` there, if there is none.
3. Unpack the pack into it, so that its folder (for example `bold-1-2`) is directly inside `icons`.

| Program | The `icons` folder |
|---|---|
| Windows | `%APPDATA%\Rookparcel\icons`; beside `rookparcel.exe` in portable mode |
| Linux and the BSDs | `~/.config/rookparcel/gtk/icons` |
| macOS | `~/Library/Application Support/Rookparcel/mac/icons` |

Every [profile](Profiles) uses the packs of this one folder, and remote windows ([Remote control](Remote-control)) show the icons chosen on this computer.

## Choosing a pack

Choose the pack in **Options > Preferences > UI Settings > Icons** (on macOS **Rookparcel > Preferences > UI Settings**). **Built-in** is Rookparcel's own icons. The change shows at once, without a restart. The list shows each pack by the name its `pack.ini` gives, and is read again each time Preferences opens.

If the chosen pack's folder is gone when Rookparcel starts, the built-in icons are used and the **Logger** tab says why. A picture that cannot be used (see the limits below) is also named there, and its built-in icon is shown instead.

## Packs from the release page

Each release on [GitHub](https://github.com/Balls0fSteel/Rookparcel/releases) has two packs beside the programs:

- `rookparcel-icon-pack-bold-<version>.zip`, **Bold 1.2**: the toolbar icons of Rookparcel 1.2.98 and earlier.
- `rookparcel-icons-<version>.zip`, **Built-in (copy)**: every built-in icon in the pack layout, light and dark, at every size. Start your own pack from it.

## Making a pack

A pack is a folder of PNG files. Its name is the pack's ID: 1 to 40 characters of `a` to `z`, `0` to `9` and `-`. Inside:

```text
icons/my-pack/
  pack.ini
  toolbar/24/start.png        the toolbar
  toolbar-dark/24/start.png   the toolbar in a dark theme (optional)
  states/16/seeding.png       the torrent, tracker and network states
  states-dark/16/seeding.png
  ui/16/all-torrents.png      the categories, tabs, Preferences pages and menus
  ui-dark/16/all-torrents.png
```

- **Sizes.** The number folder is the size in pixels. The built-in icons come at 16, 20, 24 and 32 pixels (the toolbar also at 48). Rookparcel takes the size it needs; when the pack does not have it, it shrinks the next larger picture, or else enlarges the largest smaller one. One set at 32 pixels covers every screen scale acceptably; separate small sizes look sharper.
- **Dark.** The `-dark` folders are used while the window is dark ([Dark mode](Dark-mode)). An icon without a dark picture uses its light one in both.
- **Names.** Each file is named after the icon's ID, below. Other files are left alone.
- **`pack.ini`** (optional) describes the pack, one `key=value` per line:

  ```ini
  name=My Pack
  author=Your name
  version=1.0
  license=CC BY 4.0
  url=https://example.org/my-pack
  ```

  Without a `name`, the folder name is shown.

The easiest start is the **Built-in (copy)** pack: rename its folder and its `name`, replace the pictures you want to change, and delete the ones you keep as they are.

### Limits

Rookparcel reads pack files carefully, as they may come from anyone:

- PNG files of at most 256 by 256 pixels and 1 MB each, at most 600 files and 16 MB per pack.
- 8-bit colour: RGBA, RGB, greyscale, with or without transparency, or a palette. 16-bit and interlaced PNGs are not read: save them with 8 bits per channel and without interlacing.
- Links (shortcuts, symbolic links, junctions) inside the pack are not followed.

### The icon IDs

![Every icon with its ID](images/icon-pack-ids.png)

`toolbar/` (11): `add-torrent`, `add-url`, `create-torrent`, `remove`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `preferences`, `rss`

`states/` (24): `downloading`, `force-downloading`, `seeding`, `force-seeding`, `downloading-metadata`, `force-downloading-metadata`, `checking-files`, `checking-resume-data`, `queued-checking`, `queued-resume-checking`, `queued-download`, `queued-seed`, `paused-incomplete`, `paused-complete`, `stopped-incomplete`, `stopped-complete`, `moving`, `error`, `tracker-not-contacted`, `tracker-working`, `tracker-updating`, `tracker-error`, `network-ok`, `network-no-incoming`

`ui/` (70): `all-torrents`, `downloading`, `completed`, `active`, `inactive`, `suspicious`, `labels`, `rss`, `general`, `trackers`, `peers`, `pieces`, `files`, `speed`, `logger`, `appearance`, `directories`, `connection`, `bandwidth`, `bittorrent`, `queueing`, `scheduler`, `web-ui`, `advanced`, `disk`, `gaming`, `add-torrent`, `add-url`, `create-torrent`, `remote`, `preferences`, `about`, `power`, `open-folder`, `force-start`, `start`, `pause`, `stop`, `queue-up`, `queue-down`, `queue-top`, `queue-bottom`, `remove`, `delete-data`, `recheck`, `reannounce`, `set-location`, `download-limit`, `upload-limit`, `new-label`, `remove-label`, `properties`, `add-feed`, `refresh`, `download`, `priority-high`, `priority-normal`, `priority-low`, `skip`, `select-all`, `clear-selection`, `website`, `check-updates`, `notices`, `import`, `window`, `edit`, `feed-disabled`, `no-label`, `lock`

`states/` and `ui/` both have a `downloading`: the first is a torrent's state in the list, the second the **Downloading** category.

## µTorrent skins

µTorrent 2.2.1 skins (`toolbar.bmp`, `tstatus.bmp`) are not read. A converter that turns one into a pack is planned.

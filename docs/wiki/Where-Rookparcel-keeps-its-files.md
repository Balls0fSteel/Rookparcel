# Where Rookparcel keeps its files

This page says where Rookparcel keeps its settings and torrent list on each platform, how portable mode keeps them beside the program instead, and how to back them up, move them to another computer or start over. Your downloads are not part of this: they are wherever you saved them.

## Finding the folder

**Help > About Rookparcel** (on macOS **Rookparcel > About Rookparcel**) shows the path of the settings file at the bottom. **File > Profiles > Open Profile Folder** opens the folder (*new in 1.1.48*).

## Windows

The Windows window keeps everything in one folder: `%APPDATA%\Rookparcel`, which is usually `C:\Users\<you>\AppData\Roaming\Rookparcel`. Installed and zip copies use the same folder, unless the zip copy is portable.

If the Microsoft Store edition creates your profile first, it keeps its own settings and torrent list. If the installer edition ran first, the Store app can also see existing files. Back up before switching editions. Windows removes the Store’s private folder when you uninstall the app. Its location is `%LOCALAPPDATA%\Packages\...\LocalCache\Roaming\Rookparcel`. To move settings between the two versions, see [Backing up and moving Rookparcel](Backing-up-and-moving-Rookparcel#the-microsoft-store-version).

| File or folder | What it holds |
|---|---|
| `rookparcel.ini` | the settings |
| `state\` | the torrent list and each torrent's progress |
| `rss.dat` | RSS feeds and filters |
| `state\usage.dat` | the traffic of each of the last 400 days, for the [transfer cap](Transfer-cap) (*new in 1.3.47*) |
| `remote.ini`, `remote\` | remote connections, and the settings of each remote window |
| `ipfilter.dat` | the default IP filter file, if you use one |
| `ipfilter-url.dat`, `ipfilter-url.txt` | the IP filter's block list as last downloaded from its web address, and a note of where and when, if you use one (*new in 1.2.63*) |
| `nox\` | `rookparcel-nox`'s files when it ran from a console |
| `search-helper\` | the search helper, if you got it ([Searching for torrents on Windows](Searching-for-torrents-on-Windows)) |
| `profiles\` | the other [profiles](Profiles), each a folder laid out like this one |
| `rookparcel.lock` | marks the folder as in use while Rookparcel runs |

The Windows service of `rookparcel-nox` keeps its files in `%ProgramData%\Rookparcel\nox` instead. See [Running rookparcel-nox](Running-rookparcel-nox).

## Linux and the BSDs

The GTK version follows the XDG folders:

| What | Folder |
|---|---|
| settings: `rookparcel.ini`, `rss.dat`, `remote.ini`, `remote/`, `ipfilter.dat` and the IP filter's downloaded list (`ipfilter-url.dat`, `ipfilter-url.txt`) if you use them | `$XDG_CONFIG_HOME/rookparcel/gtk`, else `~/.config/rookparcel/gtk` |
| torrent list: `resume.db`, `resume.log`, `metadata.pack`, `dht_state.dat`, `stats.dat` (the all-time totals of Help > Statistics), `usage.dat` (the traffic of each of the last 400 days, for the [transfer cap](Transfer-cap); *new in 1.3.47*) | `$XDG_DATA_HOME/rookparcel/gtk`, else `~/.local/share/rookparcel/gtk` |

`rookparcel.lock` in the torrent list's folder marks it as in use. `rookparcel-nox` uses `nox` in place of `gtk` in both paths.

The Flatpak keeps its folders under `~/.var/app/io.github.balls0fsteel.Rookparcel/`. Under systemd its folders are the service's own; see [Running rookparcel-nox](Running-rookparcel-nox).

## macOS

Both the settings and the torrent list are in `~/Library/Application Support/Rookparcel/mac`, laid out like the Windows folder above; `rookparcel-nox` uses `~/Library/Application Support/Rookparcel/nox`. A [profile](Profiles) `work` is in `~/Library/Application Support/Rookparcel/profiles/work/mac`.

The GTK version of `Rookparcel.app` in earlier releases used a `gtk` folder in the same places. The first start of the native app renames each `gtk` folder to `mac` (the default profile's and every profile's) and corrects the paths into it in its settings, so everything carries over. It does this once: only where there is no `mac` folder yet, and not while the old app is using the folder. Portable folders are left as they are.

*The native macOS app and its `mac` folder are new in 1.2.19; releases before it use `gtk`.*

## Portable mode

In portable mode Rookparcel keeps its settings and torrent list in its own folder, as µTorrent did with `settings.dat` beside `uTorrent.exe`. The folder can be on a USB stick or a synced folder.

**To turn it on**, put a file named `rookparcel.ini` in the right place before the first start. It may be empty. It must be a file: a folder of that name does not count.

| Copy | Where `rookparcel.ini` goes |
|---|---|
| Windows zip | beside `rookparcel.exe` |
| Linux or BSD tar.gz | beside `rookparcel-gtk` (or `rookparcel-nox`) |
| Linux AppImage | beside the `.AppImage` file |
| macOS | beside `Rookparcel.app`, never inside it; beside `rookparcel-nox` for the daemon |
| Flatpak, Windows installer | no portable mode |

*Portable mode on Windows is in every release. On Linux and the BSDs it is new in 1.1.49, on macOS in 1.1.50.*

The layout inside a portable folder is the same as `%APPDATA%\Rookparcel` above: the settings and `state` beside the program, `nox` for `rookparcel-nox`, `profiles` for other profiles.

### What changes in portable mode

- **The first start downloads into the folder.** New downloads go to the `Downloads` folder inside it, and Rookparcel picks a random listen port, so it does not clash with another Rookparcel on 6881. *New in 1.1.45 and 1.1.49.*
- **Paths inside the folder are stored relative to it.** Save folders, the Preferences folders, the IP filter file and the RSS save folders that lie inside the portable folder are written as `./Downloads/...`. The folder can then move to another drive letter, or to another computer, and the torrents carry on without a recheck. Paths outside the folder stay as they are. *New in 1.1.49.* Paths written by an older version are converted the next time they are saved.
- **Nothing is written to the system unless you ask.** Associations, startup with the system and services are only set when you tick them in Preferences. They then name this copy's program, and break if the folder moves.
- **It does not update itself.** A portable copy's update notice opens the download page. See [Updating Rookparcel](Updating-Rookparcel).

A portable folder written by 1.1.49 or later needs 1.1.49 or later: an older version would read the relative paths wrongly.

If the folder cannot be written (a read-only stick, `C:\Program Files`), Rookparcel stops with "This portable Rookparcel cannot write to its folder" instead of putting your settings somewhere else. Move the folder, or remove `rookparcel.ini` to use the normal folders.

On macOS, a `Rookparcel.app` started straight from the Downloads folder after downloading runs from a temporary copy, where `rookparcel.ini` beside it is not seen. Rookparcel says so. Move `Rookparcel.app` with Finder to the folder you want and start it again.

## One folder, one Rookparcel

Two Rookparcels never use one folder at the same time. Starting Rookparcel a second time brings the running window to the front and hands it what you opened. A copy that finds the folder in use from another session, or from another computer over a network share, shows "Another Rookparcel is already using this folder" and closes. Close the other one first. (*The check across sessions and computers is new in 1.1.43.*)

To run two Rookparcels side by side on purpose, use [profiles](Profiles).

## Backing up

Choose **File > Export/Import > Export Backup...**. Rookparcel saves the settings, the torrent list with each torrent's state, the RSS feeds and the other options of the profile in one zip file, while it keeps running. **File > Export/Import > Import Backup...** brings it back. The steps, what is left out and the passwords option are in [Backing up and moving Rookparcel](Backing-up-and-moving-Rookparcel) (*new in 1.3.52; not in a published release yet*).

To copy the folder by hand instead (on the same system):

1. Exit Rookparcel (**File > Exit**; on macOS **Rookparcel > Quit Rookparcel**), so everything is saved.
2. Copy the whole folder: `%APPDATA%\Rookparcel` on Windows, both `~/.config/rookparcel` and `~/.local/share/rookparcel` on Linux, `~/Library/Application Support/Rookparcel` on macOS, or the portable folder.

The copy holds the settings, the torrent list with each torrent's progress, the RSS feeds and every profile. It does not hold the downloaded files. A backup zip holds one profile.

## Moving to another computer

Export a backup on the old computer, install Rookparcel on the new one, and choose **File > Export/Import > Import Backup...** there. If the new computer is another system (Windows, Linux or macOS) or its folders differ, the import lets you choose the new place of each save folder. See [Backing up and moving Rookparcel](Backing-up-and-moving-Rookparcel#moving-to-another-computer).

To move the folder by hand, on the same system:

1. Exit Rookparcel on the old computer and copy the folder, as above.
2. Install Rookparcel on the new computer, but do not start it yet.
3. Put the folder in the same place there.
4. Copy or move your downloads.
5. Start Rookparcel.

Outside portable mode the torrent list stores full paths. Put the downloads at the same paths on the new computer (the same drive letter and folders on Windows), or the torrents will not find their files.

A portable folder is easier: copy the whole folder, downloads included, and start the program inside it. Its paths are relative, so another drive letter or user name does not matter.

## Starting over

To reset Rookparcel completely:

1. Exit Rookparcel.
2. Rename the folder (for example to `Rookparcel.old`), so you can go back.
3. Start Rookparcel. It starts as a new installation, with the [Setup Guide](First-start-and-the-Setup-Guide) and an empty torrent list.

Your downloaded files stay where they are; add their torrents again to seed them. The Windows uninstaller can also delete the folder: its **Settings and torrent list** option ([Installing Rookparcel](Installing-Rookparcel#uninstalling)).

# Backing up and moving Rookparcel

This page explains how to save your Rookparcel settings and torrent list in one file, and how to bring them back: after a reinstall, on another computer, between Windows, Linux and macOS, or between the Microsoft Store version and the regular Windows version. It does not cover your downloaded files, which stay where you saved them.

*New in 1.3.54; not in a published release yet.*

## What a backup holds

A backup is one zip file. It holds, for the profile you export:

- the settings, including the [Preferences](Preferences-reference) and the window's own options;
- the torrent list: for each torrent its `.torrent` information, its state (progress, file priorities, stopped or running, limits, trackers, label and tags, queue position) and where its files are;
- the [RSS Downloader](RSS-Downloader) feeds and filters;
- the remote connections ([Remote control](Remote-control));
- your own Web UI themes, and your own IP filter file if it is the default one;
- the statistics (**Help > Statistics**) and the [transfer cap](Transfer-cap)'s daily history.

It leaves out:

- the downloaded files themselves;
- caches Rookparcel makes again (the DHT state, the GeoIP data, downloaded block lists and tracker lists);
- files that only belong to the running program (the lock file);
- your other [profiles](Profiles), and the files of `rookparcel-nox`. The export is of the profile you run it in.

## Exporting a backup

1. Choose **File > Export/Import > Export Backup...**.
2. Decide on **Include passwords and keys**. It is off by default. When it is ticked, passwords and keys (for example the Web UI password, remote connection passwords and the search helper's key) are written in the zip in plain text: anyone who has the file can read them, so keep it safe. When it is off, you type them again after the import.
3. Click **Save...**, choose a folder and a file name, and confirm. The file is named like `Rookparcel-backup-<profile>-<date>.zip`.
4. Rookparcel saves the torrents' state first ("Saving the torrents' state..."), then writes the zip. A message tells you how many torrents it saved and where.

Exporting does not stop or change anything: Rookparcel keeps running.

### The files in the zip are text

The zip is made of plain text files that you can open and edit with any text editor, so a backup is easy to inspect or repair. `README.txt` in the zip explains what each file is and how to edit it. The main parts:

| In the zip | What it is |
|---|---|
| `rookparcel-backup.ini` | what the backup is: its version, the system and Rookparcel version it came from, the torrent count |
| `README.txt` | a guide to the other files (in English) |
| `settings/` | the settings, RSS feeds, remote connections, themes |
| `library/` | the statistics and the transfer cap's history |
| `torrents/` | for each torrent a `.torrent` file and a short text file with its state |

When you edit a file, Rookparcel notices at import time and says so, but still imports it if the file is valid.

## Importing a backup

1. Choose **File > Export/Import > Import Backup...**.
2. On **Where is the backup?**, choose where it is:
   - **A backup file (.zip)**, made by Rookparcel on Windows, Linux or macOS;
   - **The Microsoft Store version of Rookparcel on this computer**, only in the regular Windows version, when the Store version's files are there (see [The Microsoft Store version](#the-microsoft-store-version) below);
   - in the Store version, **The regular Windows version (installed with setup, or from the zip)** or **Another computer or system**: these show instructions for exporting first.
3. Click **Choose the Backup...** and pick the zip.
4. Rookparcel checks every file in it. If the backup is fine, you see what it is ("Made by Rookparcel ... on ..., the settings and ... torrents") and any warnings, for example a file edited by hand, or passwords that were not saved and that you will type again. Read them, then continue.
5. If the backup comes from another system, or from a drive that is not plugged in now, a page about its folders follows. The backup's save folders are listed under **In the backup**; for each, choose a folder under **On this computer** with **Browse...**. The folders inside it follow. For a folder of the same system that is only missing now, Rookparcel keeps it unless you choose another.
6. On **How should it be imported?**, choose one of three ways and click **Import**:

| Choice | What it does |
|---|---|
| **Add its torrents to this list** | Adds the backup's torrents. This profile's settings stay as they are. Torrents already in the list are left out. |
| **Make a new profile from it** | Makes a new [profile](Profiles) with the backup's settings and torrents, and starts it in a window of its own. This profile stays as it is. You find the new one in **File > Profiles**. |
| **Replace this profile with it** | Replaces this profile's settings and torrent list with the backup's. Rookparcel restarts to do it. What this profile has now is kept in a folder named `before-restore-<date and time>` beside the new files (on Windows, the torrent list's old files are in `state\before-restore-<date and time>`). |

7. Rookparcel asks you to confirm and shows the folders where the torrents' files are expected. After the import, Rookparcel checks the torrents against their files before they resume, as after any import: large torrents show **Checking** for a while.

If replacing the profile cannot finish (for example a program holds a file), Rookparcel says so at the next start and changes nothing else until it does. Close what may hold the files (a file manager, a backup or antivirus scan), then start Rookparcel again. After a restore, Rookparcel tells you the folder that holds the files from before.

## When an import is refused

Rookparcel checks the whole backup before it changes anything. If a file is damaged or does not make sense, the import is refused and **nothing is changed**. A report lists every problem with the file, the line, the line itself and what was expected.

1. Click **Copy Report** to copy the report.
2. Open the zip's file named in the report and fix the line with any text editor. If you are unsure how, give the report and the file to someone, or to an AI assistant, and ask for the corrected lines. `README.txt` in the zip describes the format.
3. Put the fixed file back in the zip and run **Import Backup...** again.

Keep a copy of the original zip until the import works.

## Moving to another computer

1. On the old computer, choose **File > Export/Import > Export Backup...** and save the zip. Tick **Include passwords and keys** only if you want to avoid typing them again and will keep the file safe.
2. Install Rookparcel on the new computer ([Installing Rookparcel](Installing-Rookparcel)).
3. Copy the zip over (a USB stick, a shared folder, an email) and copy your downloaded files too.
4. On the new computer, choose **File > Export/Import > Import Backup...** and follow the steps above. Choose **Replace this profile with it** to make the new Rookparcel the same as the old one, or **Add its torrents to this list** to keep its settings.

Backups from Windows, Linux and macOS all work on each other. When the system differs, or the folders are not the same on the new computer, the folders page lets you point each save folder at its new place. Put the downloads there first, or the torrents will have nothing to check.

For a copy that never changes system, copying the whole settings folder also works ([Where Rookparcel keeps its files](Where-Rookparcel-keeps-its-files#backing-up)); a [portable](Where-Rookparcel-keeps-its-files#portable-mode) folder is moved by copying it.

## The Microsoft Store version

If the Microsoft Store edition creates your profile first, it keeps its own settings and torrent list. If the installer edition ran first, the Store app can also see existing files. Windows removes the Store’s private folder when you uninstall the app. Its location is `%LOCALAPPDATA%\Packages\...\LocalCache\Roaming\Rookparcel`. **Export a backup before you uninstall it**, or the settings and the torrent list are gone. Your downloaded files stay where they are.

To move between the two versions:

- **From the regular version to the Store version:** in the regular version, choose **File > Export/Import > Export Backup...**. In the Store version, choose **File > Export/Import > Import Backup...** and pick the zip. If you choose **The regular Windows version (installed with setup, or from the zip)**, the Store version explains these steps.
- **From the Store version to the regular version, on the same computer:** close the Store version first (also from the notification area), then in the regular version choose **File > Export/Import > Import Backup...** and **The Microsoft Store version of Rookparcel on this computer**. No zip is needed: Rookparcel reads the Store version's files directly, and does not change them. If the Store version has more than one profile, pick the **Profile**.
- **From the Store version to another computer:** export a zip as above.

Choose **Replace this profile with it** to make one version a copy of the other, or **Add its torrents to this list** to keep the version's own settings.

## What does not have a backup yet

The Web UI and `rookparcel-nox` have no export or import yet. For them, copy the settings folder ([Where Rookparcel keeps its files](Where-Rookparcel-keeps-its-files)).

## On other systems

The menu is the same in the GTK window (Linux and the BSDs) and in the macOS app: **File > Export/Import**. Wizards and dialogs follow each system's look.

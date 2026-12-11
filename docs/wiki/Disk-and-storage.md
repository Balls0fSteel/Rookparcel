# Disk and storage

This page covers where Rookparcel puts downloads and how it moves them, and how it treats your disks: smart disk I/O (gentle checks, tuning per drive type, slowing down while a disk is busy) and the disk read cache.

## Where downloads go

On **Options > Preferences > Directories**, under **Location of Downloaded Files**:

| Setting | Meaning |
|---|---|
| **Put new downloads in:** | The folder new torrents are saved in, unless you choose another one in the Add New Torrent window. |
| **Move completed downloads to:** | When a torrent finishes downloading, its files move to the folder below and it keeps seeding from there. |
| **Append the torrent's label** | Beside the box above: a finished torrent with a label moves into a folder named after the label, inside the folder for completed downloads. |
| **Only move from the default download directory** | Moves only torrents saved in the folder for new downloads; torrents you saved somewhere else stay where they are. On by default. |

The Setup Guide asks for the download folder at the first start: see [First start and the Setup Guide](First-start-and-the-Setup-Guide).

The same page also keeps copies of .torrent files and loads them from a watched folder (**Location of .torrents**): see [Adding torrents](Adding-torrents).

### Moving completed downloads

1. Tick **Move completed downloads to:** and choose the folder.
2. Tick **Append the torrent's label** if you sort by labels, for example `D:\Done\Movies` for torrents labelled "Movies". A torrent without a label goes straight into the folder.
3. Decide on **Only move from the default download directory** (above).
4. Click **OK**.

It applies to torrents that finish from now on; torrents finished before stay where they are. While a torrent's files move, its status shows **Moving** and the **Logger** says "moving the completed download to ...". The label a torrent has when it finishes counts, so set labels before the download completes.

### Moving a torrent yourself

Right-click torrents and choose **Advanced > Set Download Location...** to pick a folder and move their files there. Files of the same name already in that folder are replaced. The item is grey while the torrent is already moving. A single file of a torrent can be moved from the Files tab's **Relocate...**: see [Torrent details and files](Torrent-details-and-files).

### Closing while files move

If you quit while files are moving, the closing window waits for the moves, with their progress, since stopping in the middle could leave a torrent half in one folder and half in the other. **Quit Now** asks first and says what it would undo: the torrent's files stay in the old folder, what was copied to the new one is deleted, and you can move it again later.

### Incomplete files and .!ut

*New in 1.2.63.* With **Options > Preferences > General > Append .!ut to incomplete files** ticked (under **When Downloading**, off by default), a file that is still downloading is stored with `.!ut` after its name, for example `film.mkv.!ut`. As soon as all of the file has downloaded and passed its check, it gets its normal name, while the rest of the torrent carries on.

- **Why:** media players, file watchers and [Sonarr and Radarr](Sonarr-Radarr-and-Prowlarr) see a file under its real name only once it is complete, so nothing opens or imports half a file. This is how µTorrent names unfinished files.
- **Turning it on or off** renames the files of running torrents at once, and those of stopped torrents when they next start.
- **What never gets it:** empty files, the padding files some torrents carry, a file whose name would be too long with the suffix, and a file whose name with the suffix is another file or folder of the same torrent (a torrent with both `x` and `x.!ut` in it): it keeps its plain name. A file you renamed on the Files tab gets `.!ut` after its new name.
- **Files tab:** **Open** and **Open Containing Folder** find the file under its `.!ut` name. The Web UI and its API show the plain names.
- **A file another program has open** (on Windows, for example a player that does not share it) keeps its present name until it can be renamed. The Logger says so once, and Rookparcel tries again about every 30 seconds and at the next start. The torrent keeps working meanwhile.
- **An existing file is never overwritten.** If both `film.mkv` and `film.mkv.!ut` are in the folder, the finished file stays as `film.mkv.!ut`. The Logger says so once. Remove the other file, then pause and resume the torrent to have it renamed.
- **Relocate...** on the Files tab, for a file not downloaded yet, takes the file it is pointed at under the name it has there: `film.mkv`, `film.mkv.!ut` or `film.mkv.!qB`. Run **Force Re-Check** so its pieces are counted.
- **Set Download Location** replaces a file of the same name in the new folder, also a `film.mkv` there while the moving file is still `film.mkv.!ut`. A file that was not downloaded yet is taken from the new folder under whichever of those names it has there.

**Coming from µTorrent or qBittorrent.** Whether the box is ticked or not, a file missing under its expected name is looked for with `.!ut` (µTorrent's suffix) and with `.!qB` (qBittorrent's "Append .!qB extension to incomplete files"). A torrent [imported](Importing-from-uTorrent-and-qBittorrent) or added again with **Save In** set to its old folder therefore carries on from its partial files instead of starting over. They are then renamed to the name Rookparcel gives them: `.!ut` while unfinished with the box ticked, the plain name otherwise. qBittorrent's separate folder for incomplete files and its `.unwanted` folders are not looked in.

**Remove And > Delete Data** deletes a `.!ut` or `.!qB` file only when it holds data of this torrent: Rookparcel wrote to it, or pieces in it passed their check (or Rookparcel made it with [Pre-allocate all files](#pre-allocating-files)). A partial file of that name that the torrent never touched (another program's, or one picked up but not checked yet) is kept, and the Logger names it.

### Pre-allocating files

*New in 1.2.141.* With **Options > Preferences > General > Pre-allocate all files** ticked (under **When Downloading**, off by default), Rookparcel makes each file at its full size, with its disk space reserved, before any of it downloads: a torrent's wanted files when it starts, and a file you set from **Don't Download** to another priority at once.

- **What it gains:** a download that does not fit stops as it starts, with an error naming the file and "No space left on device", instead of near its end, and the file system can keep each file in few pieces. A hard disk reads such a file back faster; an SSD gains nothing from that. On a test disk a 4 GB file downloaded piece by piece in random order was in 56 to 123 pieces without it and in 3 with it. Read back from a USB hard disk, 2 GB files written that way took 26 s in about 2,000 pieces against 13 s with the box on XFS, and 14.7 s against 13.5 s on ext4, which keeps them in fewer pieces by itself.
- **What it costs:** nothing is written to reserve the space, so starting a torrent takes no longer. The free space shown by the system drops by the torrent's full size at once.
- **Left as they are:** files already on disk (partly downloaded, or brought from another program) and files set to **Don't Download**. Empty files and padding files take no space. A file you set to **Don't Download** after it was made keeps its full size.
- **With Append .!ut to incomplete files** ticked, files are made under their `.!ut` names. A file that was complete and is gone (moved away by Sonarr, say) is made as it downloads instead, so no full-size empty file appears under its real name.
- **A magnet link waiting for its Add Torrent dialog** (shown once its metadata arrives) reserves nothing until the dialog is answered, since the dialog may change the folder; its files are reserved as their first data arrives.
- **Linux and macOS:** the file system's own call reserves the space (`fallocate` on Linux, `F_PREALLOCATE` on macOS). Some file systems have no such call, and some take it but fill the files with zeros all the same: NTFS, FAT and exFAT drives (a USB stick, a disk shared with Windows) and SMB shares, and on macOS anything but APFS and Mac OS Extended (measured on Linux: a write near the end of a reserved 3 GB file on an NTFS drive took 8.6 s, while NTFS filled the part before it). Rookparcel reserves nothing there: the **Logger** says once per check that the file system of the save folder cannot reserve space without writing to the files, and files are made as they download, as with the box off. On copy-on-write file systems (Btrfs, ZFS, APFS) how much the reservation keeps a file in few pieces depends on the file system.
- **Windows: not available**, and the box is grey. Windows gives a normal program no call that reserves space without writing it: Rookparcel could only write every file full of zeros first, which writes everything twice and makes each torrent wait before it downloads (measured: about half a minute per 4 GB on a USB hard disk). Rookparcel instead marks its files sparse, so writing near a file's end never makes NTFS fill the part before it with zeros.
- **FreeBSD: not available** either, and the box is grey: its call fills the file with zeros on UFS disks, the same cost as on Windows, and ZFS has none.
- **A window onto Rookparcel on another computer** (see [Remote control](Remote-control)) shows the box ticked or not as set there, and on Windows it can turn it on for a Linux or macOS host.
- **Force Re-Check** of a torrent whose files are pre-allocated reads each file in full, since the files are all there at their full size, so it takes as long as checking a finished download. Moving such a torrent to another drive copies each file in full too.

## When a drive or share is missing

*New in 1.2.76.* If a torrent that had downloaded data finds none of its files when it starts, or its save folder is gone (a USB disk unplugged, a network share or mount not there, a drive letter not ready yet), Rookparcel does not download the data again. The torrent stops with an error that starts with the missing path and says **files missing (the drive, share or folder is not available)**, and it keeps the pieces it had. Every 30 seconds Rookparcel looks again, and once the folder is back the torrent starts by itself and carries on without checking the files again. The same happens when the drive disappears while a torrent is downloading. Closing Rookparcel meanwhile changes nothing: the next start finds the torrent missing again, or back. **Start** on a held torrent tries at once, and it is held again if the files are still missing. A held torrent has an error, so [Auto Shutdown](Auto-shutdown) does not wait for it.

If only some of a torrent's files are gone (deleted by hand or by a virus scanner), only their pieces are downloaded again. If you delete a torrent's whole folder by hand, the torrent is held as well. To give up on a held torrent's old data and download it anew, or to take what is on the disk now, use **Force Re-Check**: it checks the files that are there and downloads the rest.

## Files over 4 GB on FAT32 drives

*New in 1.3.14.* Memory cards and USB sticks often come formatted as FAT32, which cannot hold a file of 4 GB or more. Rookparcel now checks before it downloads: a torrent with such a file, saved to a FAT32 drive, stops with an error that names the file and says it is **too large for this drive**. Nothing is made on the drive. The same happens when you set such a file from **Don't Download** to download, and a move to a FAT32 drive (by hand or by **Move completed downloads to:**) moves nothing.

To download it, choose a folder on another drive, set the large file to **Don't Download**, or format the drive as exFAT (formatting erases it), then click **Start**. exFAT and the other usual file systems have no such limit.

## Smart disk I/O

Smart disk I/O keeps the computer responsive while Rookparcel reads and writes. Its settings are on **Options > Preferences > Gaming** (a page just above Advanced in the page list).

The Setup Guide's **Use smart disk I/O** box turns all four parts on or off together. Per-drive tuning and, since 1.3.15, downloads at the disk's pace are on from the start; the box adds gentle checks and the slow-down of uploads while a disk is busy. *The Setup Guide is new in 1.1.62. The settings are in 1.1.40; they moved from Advanced > Disk I/O to the Gaming page in 1.2.79, and gentle checks have been off at first since then.*

### Checking

A check (for example after **Force Re-Check**) reads every piece from disk and compares it with the torrent. Under **Checking**:

| Setting | Meaning | Default |
|---|---|---|
| **Check torrents gently (low priority, give way to other programs)** | Checks at the system's background disk priority, leaves other programs' cached files alone and pauses while reads are slower than usual, so the computer stays responsive. Checks take longer while the disk is busy. | Off |
| **Limit checking to (MB/s):** | Caps each check's reading speed, for a disk that still lags during gentle checks. Here 1 MB is 1,000,000 bytes. | Off, 100 |
| **Drives checked at once (one torrent per drive):** | How many drives are checked at the same time, one torrent per drive; torrents on the same drive wait their turn. From 1 to 8. | 4 |

Checks of torrents on different drives run side by side; two torrents on one drive are checked one after the other, so the drive does not seek between them. The status shows **Queued for checking** for a torrent waiting its turn, then **Checking** with the percentage. *The queued status is new in 1.2.76; before, a waiting check showed "Checking 0.0 %".* A check you ask for with **Force Re-Check** does not wait for a free slot in the torrent queue ([Queueing and seeding](Queueing-and-seeding)).

*New in 1.2.76.* A file that exists but cannot be read (another program holds it, or you have no permission) stops the check with a file error, instead of counting its pieces as missing and downloading them again. A file that is not there at all still only loses its own pieces.

### Drives

| Setting | Meaning | Default |
|---|---|---|
| **Tune for the drive type (SSD, hard disk, network)** | Detects whether each save folder is on an SSD, a hard disk, a removable drive or a network share. A hard disk or removable drive then gets at most two disk jobs at once, a network server four, so they do not thrash. | On |

The Logger lists the drives it found at start, as "Disk I/O: drive D: (HDD, SATA)". USB bridges, RAID controllers and virtual machines often report the wrong type.

**Correcting a wrong guess.** Use `drive_overrides` on **Options > Preferences > Advanced**: comma-separated `path=type` pairs, the type one of `ssd`, `hdd`, `network` or `removable`, for example `D:/=hdd, E:/=removable`. The longest matching path wins.

1. Open **Advanced** and type `drive_overrides` in **Filter:**.
2. Select the row, type the pairs in **Value:** and click **Set**.
3. Click **OK** or **Apply**.

![Preferences, Advanced page](images/prefs-advanced.png)

### When the disk is busy

Under **When the Disk Is Busy**:

| Setting | Meaning |
|---|---|
| **Slow downloads down (disk writes)** | *On by default since 1.3.15, and works differently.* Downloads follow what each drive really writes. Rookparcel hands the drive its data in batches of about a second's writing and waits for each, instead of letting gigabytes pile up in memory. While a drive falls behind (a memory card, a USB stick, a busy hard disk), the download is limited a little under the rate the drive takes. A drive that keeps up is never limited. Before 1.3.15 (off by default) it went by how long single writes took, which a memory card does not show until it stops for minutes. |
| **Download in order while the disk is too slow** | *New in 1.3.16*, off by default, under the box above. While a drive cannot keep up and downloads are slowed for it, the torrents saved there download their pieces mostly in order: the next 128 MB of each torrent first, the rarest of those first, then the rest in order. A memory card or USB stick then writes much faster (measured on an SD card: 1 GB in 52-59 s on a 40 MB/s line, against 70 s with the slow-down alone and 96 s before 1.3.15) and a hard disk seeks less. The swarm gets rare pieces from you a little later, only while the disk is the limit. A torrent set to **Download in Sequential Order** keeps that order. |
| **Slow uploads down (disk reads)** | Off by default. While a drive answers reads clearly slower than usual, halves the upload rate step by step, never below 50 kB/s, and lets it grow again once the disk is quiet. Seeding then uploads less, which matters on trackers that count your ratio. |

They never raise your own limits. The slow-down is one cap per direction, shared with [Keep ping low](Keep-ping-low): the lower cap wins. While it holds a direction back, the status bar shows it as "(auto ...)", and the Logger has a line for it.

## Disk cache and files

**Options > Preferences > Advanced > Disk Cache** has the read cache and the disk queue. Most people never need to change them.

Under **Disk Read Cache**:

| Setting | Meaning | Default |
|---|---|---|
| **Enable caching of disk reads** | Keeps recently read pieces in memory, reading a block peers ask for together with its neighbours, which saves disk seeks when seeding. | On |
| **Override the automatic cache size (MB):** | Uses the size beside instead of the automatic 32 MB. A bigger cache can help busy seeding, at the cost of memory. | Off |
| **Remove blocks unused for more than (seconds):** | Drops cached blocks no peer has asked for in that time. Off, they stay until newer blocks push them out. | On, 300 |

**Write cache** (1.2.131 and later). Downloads have a write cache of their own: a piece's blocks stay in memory until the piece is complete and are then written together. A slowly downloaded file is then not scattered over a hard disk and reads back faster later: on a USB hard disk at 5 MB/s, the file had about a third fewer fragments and read back about 10% faster. At full speed it makes no measurable difference, and on an SSD it gains nothing but costs only the memory. Rookparcel writes through the system's own cache either way.

From 1.2.137 the Disk Cache page has a box for it, **Enable caching of disk writes** (the same as `use_write_cache` below). Its size is set only in the **Advanced** table (type `write_cache` into **Filter:**):

| Setting | Meaning | Default |
|---|---|---|
| `use_write_cache` | Turns the write cache on or off. | true |
| `write_cache_size` | Its size in 16 KiB blocks, shared by all disk threads. -1 is automatic, 4096 blocks (64 MB); 0 turns it off; 16384 is 256 MB; at most 262144 (4 GB). | -1 |

- **When it is full**, the pieces holding the most are written first, even unfinished: those pieces are then written as without the cache, so a cache too small for a download costs nothing, it only helps less.
- **Raise it** if you download to a hard disk, often have torrents with big pieces (8 or 16 MB) and many peers, and have memory to spare: 30 peers each filling a different 16 MB piece need about 480 MB to keep every piece whole. Nobody has measured how much this gains yet.
- **Lower it or turn it off** on a computer short of memory, such as a small NAS or a 1 GB VM.
- Blocks of a piece that stops getting data are written after two minutes. Stopping, moving or renaming a torrent and closing Rookparcel write everything first.
- **If Rookparcel is killed or crashes**, what was in the cache is lost (at most the cache's size). Nothing is damaged: a piece counts as downloaded only once it is written, and the lost blocks fail their check at the next start and are downloaded again.

Under **Disk Queue and Files**:

| Setting | Meaning | Default |
|---|---|---|
| **Disk write queue (kB):** | How much downloaded data may wait to be written to disk; above it, Rookparcel stops reading from peers until the disk catches up. Values below 4 MB act as 4 MB. | 1024 |
| **Maximum number of open files:** | The most files kept open at once; others are closed and opened again when needed. Raise it when many torrents or files are busy at once. | 40 |
| **Disk I/O threads (used from the next start):** | The threads that read and write torrent data. | 10 |
| **Hashing threads (not used):** | Kept for compatibility; this version does not use it. Checks run one per drive, set on the Gaming page. | |

Unless **Pre-allocate all files** is ticked ([above](#pre-allocating-files)), a file is created when the first data for it arrives, and on Windows it is marked sparse, so writing near its end does not make NTFS fill the part before it with zeros.

## In the GTK window and the Web UI

- **GTK window** (Linux, BSD), **macOS** and the **Web UI**: **Append .!ut to incomplete files** and **Pre-allocate all files** are on the General page under **When Downloading** too. The box is grey on FreeBSD, and in the Web UI when Rookparcel runs on Windows or FreeBSD.
- **macOS app**: the same pages and settings; Preferences apply at once, with no **OK** ([Preferences reference](Preferences-reference#differences-on-macos)).
- **GTK window** (Linux, BSD): the same Directories, Disk Cache and Gaming pages. Drive types are detected on Linux, macOS and FreeBSD too, each with the system's own methods.
- **Web UI**: the same pages under **Preferences**, with **Disk Cache** under **Advanced** and the disk settings on **Gaming**. Folders there are folders on the computer running Rookparcel, not on the browser's.
- **rookparcel-nox**: `--save DIR` sets the download folder and `--move-on-complete DIR` moves finished torrents; the other settings are in the Web UI's Preferences.

## Related pages

- [Queueing and seeding](Queueing-and-seeding)
- [Where Rookparcel keeps its files](Where-Rookparcel-keeps-its-files) (settings and torrent state, not downloads)
- [Managing torrents](Managing-torrents)
- [Preferences reference](Preferences-reference)

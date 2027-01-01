# Smart disk I/O (proposed D48)

Since 1.2.79 (D80) these settings are on Preferences > Gaming (no longer Advanced > Disk I/O), and gentle checks are off by default.

Written 2026-11-02_110639_1793613999; the owner answered Q3 and Q8 on 2026-11-02_111330_1793614410. The owner answered the rest and approved it on 2026-11-03_084209_1793691729 (answers under the questions); built in 1.1.36-1.1.40, see "Implementation status" at the end. The owner's idea: "Smart recheck. Throttle write and/or read speeds upon high disk IO detection. Same for download speed/upload speed. We could also check if the storage is SSD, HDD or NAS." It goes beyond 2.2.1, so it gets its own Preferences page.

## What the engine does today

- **Checking** runs on one thread, `lt-hash` (`DiskIo::async_check`, `check_files` in `crates/core/src/disk/mod.rs`). Checks run one after another for every drive, whole pieces at a time, as fast as the disk allows, at normal I/O priority. `active_checking` exists in `Settings` but nothing reads it; the single thread behaves as `active_checking = 1`. A check on a slow NAS share holds up a check on a fast SSD queued behind it.
- **Reads and writes** go to `aio_threads` threads (default 10) by `piece % threads`, so every thread can touch every drive. Ten threads seeking on one HDD at once is the classic thrash.
- **Write back-pressure:** the engine stops reading from peers while the queued writes exceed max(`max_queued_disk_bytes`, 4 MiB) (`disk_backlogged`, `crates/core/src/engine/mod.rs`). So downloads already slow down to what the disk takes; there is no headroom left for other programs.
- **Reads for peers** go through the read cache (Disk Cache page); nothing slows uploads for the disk.
- Nothing detects the drive type, sets an I/O priority or measures disk latency.

## Proposal

Four parts, each usable alone and approvable separately, cheapest and most useful first. All of it lives in `core` with settings in `Settings`, so nox, the Web UI and both GUIs get it, and the page is declared once in `frontend::pref_pages`. Nothing changes on the wire: `PEER_ID_PREFIX` stays; the remote protocol moves to 12 for the new settings. No new dependencies: Windows calls through the `windows-sys` features core already has (`Win32_System_Ioctl`, `Win32_Storage_FileSystem`, `Win32_System_Threading`), Unix calls through `extern "C"` blocks as `net/sys.rs` does.

### 1. Gentle rechecks

The owner's meaning of "smart recheck" (2026-11-02_111330_1793614410): not checking less, but checking gently, with whatever each platform offers. So a check uses every tool below that its platform has; each is a no-op where it does not exist.

- **Low I/O priority** for the checking thread:
  - **Windows:** `SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN)` on `lt-hash`. Its I/O priority and its memory priority drop to very low; another program's disk use wins at once.
  - **Linux:** `ioprio_set(IOPRIO_WHO_PROCESS, tid, IOPRIO_CLASS_IDLE)`, the call `ionice -c 3` makes, for the one thread instead of the whole process. BFQ honours it, `mq-deadline` only partly (priority classes since Linux 5.14), and `none` (the usual NVMe default) not at all. A cgroup's `io.weight` (systemd `IOWeight=`) has the same scheduler limits and covers the whole daemon, so it is not used.
  - **macOS:** `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_THREAD, IOPOL_THROTTLE)`.
  - **FreeBSD:** no per-thread I/O priority.
  - A NAS never sees any of these: the server schedules its own disks.
- **Leave other programs' file cache alone.** A check of a 500 GB library otherwise pushes everything else out of the OS cache, and the whole machine feels slow afterwards.
  - **Windows:** the background mode above already puts the pages the check reads on the low-priority standby list, which is emptied first.
  - **Linux and FreeBSD:** `posix_fadvise(POSIX_FADV_SEQUENTIAL)` on the check's files (more read-ahead, fewer seeks), then `POSIX_FADV_DONTNEED` on each piece's range once it is hashed, unless the torrent is seeding from those pages.
  - **macOS:** `fcntl(F_NOCACHE)` and `F_RDAHEAD` on the check's file handles.
  - The check opens its own handles for this instead of the shared file pool's, so peers' reads keep the normal cache behaviour.
- **Yield on delay (every platform, including NVMe on Linux and a NAS):** the check times its own reads (the same measurement as part 4). When a piece takes clearly longer than the drive's recent baseline, someone else is using the disk: the check sleeps for as long as that read took before the next piece, so it uses at most about half of a busy disk, and runs at full speed on an idle one. This is the one tool that works where the OS priorities do nothing.
- **Cap:** "Limit checking to N MB/s" (off by default), a token bucket in the `check_files` loop. Someone asked qBittorrent for exactly this (issue 17632: a recheck made a SATA SSD lag; they wanted about 100 MB/s).
- **Cost:** a gentle check takes much longer while something else uses the disk; that is the point. A check with resume data (`CheckMode::Resume`) reads no data and is unaffected. CPU use is not limited (owner: CPU load is fine).

### 2. One check per drive, drives in parallel

- The check queue is keyed by drive: the physical disk where known, else the volume, else the server of a share (part 3 finds them). One check runs per drive; checks on different drives run at once, up to `active_checking` (finally read; proposed default 4, since different drives no longer compete).
- `lt-hash` becomes a small pool of `active_checking` checking threads; fences and barriers (stop, remove, move, file priority) go to each of them, as they go to `lt-hash` today.
- Partitions of one disk are one drive: Windows `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS`; Linux the partition's parent in `/sys/dev/block/<major>:<minor>`. Where it cannot be told (ZFS, `mergerfs`, Storage Spaces), the volume is the key.
- The drive is looked up when a torrent's storage is created and kept in a small map by save path; nothing is added to the compact stopped torrent (the D21 size test stays at 24 bytes).

### 3. Drive type detection

Each save path's drive is classed **SSD, HDD, Network, Removable or Unknown**:

| Platform | Network | Removable | SSD / HDD |
|---|---|---|---|
| Windows | UNC path, or `GetDriveTypeW` = `DRIVE_REMOTE` (mapped drive) | `DRIVE_REMOVABLE`, or bus type USB | `IOCTL_STORAGE_QUERY_PROPERTY`: `StorageDeviceSeekPenaltyProperty` (`IncursSeekPenalty`) and `StorageDeviceProperty` (bus type: NVMe, SATA, USB, iSCSI, Spaces, Virtual) on `\\.\PhysicalDriveN`, opened with no access rights (to verify: works without elevation) |
| Linux | `statfs` `f_type`: NFS, CIFS / SMB2, FUSE (`sshfs`, `rclone`) | `/sys/block/<disk>/removable` | `/sys/block/<disk>/queue/rotational`, through `dm-*` / `md*` `slaves/` to the real disks |
| macOS | `statfs` `f_fstypename`: `smbfs`, `nfs`, `afpfs`, `webdav` | IOKit `Removable` / `Ejectable` | IOKit `Device Characteristics` > `Medium Type` (Solid State / Rotational) |
| FreeBSD | `statfs` `f_fstypename`: `nfs`, `smbfs`, `fusefs` | `da*` on `umass` | GEOM attribute `GEOM::rotation_rate` (`DIOCGATTR`; 1 = non-rotating) |

- **Wrong answers are normal:** USB bridges, RAID controllers and VMs often report the wrong type (the Xubuntu VM's virtio disk says rotational), a NAS share says nothing about its disks, ZFS pools and `mergerfs` have no single answer. So the type only chooses *defaults*; it is never trusted for anything that could lose data, and the Logger names it so a wrong guess is visible ("Downloads on D: (HDD, SATA)").
- **What the type changes** (only when "Tune for the drive type" is on):
  - **HDD and Removable:** at most 2 disk jobs in flight on that drive (a per-drive semaphore in front of the `aio_threads`; reads and writes keep their threads), whole-piece read cache lines (they won on the Windows test disk, BACKLOG "Disk and storage"), one check at a time (part 2).
  - **SSD:** as today; two checks may share an NVMe drive.
  - **Network:** at most 4 jobs in flight per server and one check per server; the busy-disk throttle (part 4) uses a larger delay allowance.
  - **Unknown:** as today.

### 4. Slowing down when the disk is busy

The existing back-pressure lets Rookparcel use all of a disk. This part leaves room for other programs: it lowers Rookparcel's own effective limits when the disk is slow to answer, the way uTP (LEDBAT) treats network delay.

- **Signal:** the disk threads time every write job and every file read, per drive. A low percentile over the last minutes is the drive's baseline; the last two seconds' 90th percentile is the current delay. Our own timings work on every platform and include a NAS; they cannot tell another program's load from our own, but both mean the disk is busy.
- **Control:** per drive, when the current delay exceeds the baseline by more than the allowance (proposed: SSD 10 ms, HDD 50 ms, Network 100 ms, Unknown 50 ms), the drive's factor halves; while it is under, the factor grows by 5% a second. The engine applies the lowest factor among the drives a direction uses to the measured throughput: downloads stop being read from peers above it (the same place as `disk_backlogged`), uploads are deferred above it. It never raises a limit the user set.
- **Optional, Windows and Linux:** the OS's own busy counters (Windows `IOCTL_DISK_PERFORMANCE` per physical disk; Linux `/proc/diskstats` `io_ticks` and sectors), compared with our own bytes, to slow down only when *another* program keeps the disk busy (question Q4).
- **Visibility:** when the throttle is active, the status bar's speed tooltip and the Web UI say "Slowed for the disk (D:)", and the Logger records each start and end (at most one line a minute per drive), so nobody thinks the client is broken.
- **Risks:** oscillation (tested with a simulated disk delay in `MockConfig`, and on the VM with the throttled loop mount `tools/closing-test` already uses); a seed on a busy disk uploads less, which matters on ratio trackers (question Q5).

### Preferences: Advanced > Disk I/O

A new page beside Disk Cache, in all three GUIs and the Web UI (proposed texts):

```
Checking
  [x] Check torrents gently (low priority, give way to other programs)
  [ ] Limit checking to [ 100 ] MB/s
  Check up to [ 4 ] drives at once (one torrent per drive)
Drives
  [x] Tune for the drive type (SSD, hard disk, network)
When the disk is busy
  [ ] Slow downloads down (disk writes)
  [ ] Slow uploads down (disk reads)
```

Proposed defaults: gentle checks and drive tuning on, the busy-disk throttle off until it has been measured. The detected drives are listed in the Logger at start; per-drive overrides ("treat E: as a hard disk") stay out of the lean UI unless the owner wants them (Q6), and would go in the Advanced table first.

## Not in this proposal

- The write cache D3 describes (since 1.2.131 the write hold, below) and 2.2.1's "Disable Windows caching of disk writes/reads" boxes (unbuffered I/O); they are Disk Cache questions.
- Changing what a check reads: it already reads each piece once.
- CPU load and full-screen detection (owner, Q3: disk I/O only).
- Keeping game ping low by limiting the upload: a network question, not a disk one; proposed separately as [LOWPING.md](LOWPING.md) (D49).

## Order and size

1. Part 1: small to medium, one or two patch versions; the priorities help at once on Windows and macOS, the delay-based yielding everywhere.
2. Part 2: medium (the check queue and its threads, drive keys).
3. Part 3: medium, mostly per-platform detection code and tests on the real machines (this PC, the test lab's Samba share, the Xubuntu VM, a USB disk).
4. Part 4: the largest; needs measurements before choosing its numbers.

Each part bumps the patch version (D37) when it lands. None touches the peer wire, so no interop rerun; parts 2-4 need checks on real disks, which go to BACKLOG "Disk and storage".

## Questions for the owner

- **Q1.** Approve the four parts, and the order 1, 2, 3, 4?
- **Q2.** Defaults: gentle checks and drive tuning on, the busy-disk throttle off?
- **Q3.** Answered: disk I/O only; CPU load is fine.
- **Q4.** Busy signal: our own timings only (every platform, includes NAS), or also the OS counters on Windows and Linux to react only to other programs?
- **Q5.** May the busy-disk throttle slow uploads (it would defer the *disk reads* for seeding while the disk is busy, which lowers the ratio on private trackers), or only downloads? This is about the disk, not about ping; ping is [LOWPING.md](LOWPING.md).
- **Q6.** Per-drive overrides in the UI, in the Advanced table only, or not at all?
- **Q7.** The page: a new "Disk I/O" under Advanced (proposed), or the checking options on Disk Cache?
- **Q8.** Answered: "smart recheck" means gentle checks (lower I/O priority, slower, every tool a platform has), not fewer; part 1 is written that way.

Answers of 2026-11-03_084209_1793691729: Q1 all four parts, in that order, before the next release; Q2 as proposed (gentle checks and drive tuning on, the throttle off); Q4 our own timings only; Q5 both, as two separate boxes; Q6 the Advanced table only (`drive_overrides`); Q7 a new Advanced > Disk I/O page.

## Implementation status

Settings in 1.1.36 (remote protocol 13): `check_gently`, `check_rate_limit` / `check_rate_mb`, `tune_for_drive`, `drive_overrides`, `disk_slow_downloads`, `disk_slow_uploads`; `active_checking` now defaults to 4. The engine in 1.1.37 (`disk/smart.rs`, `engine/disk_limit.rs`):

- **Checks:** the `lt-hash` thread is now a router that finds each check's drive and hands it to one of eight `lt-check-N` threads, the same thread for the same drive, new drives taking the first `active_checking` threads in turn; fences and barriers go to every checking thread in order. One check per drive, also on an NVMe drive (the proposal allowed two there).
- **Gentle checks:** background I/O priority for the check, the check's own file handles with read-ahead and forget hints, and a wait as long as the read after a piece read more than twice the check's usual time per byte (reads faster than 4 GB/s count as the system's cache and are left out). The MB/s cap paces the check from its start. Waits stop at once when the torrent is stopped.
- **Drive tuning:** a hard disk or removable drive takes two disk jobs at once, a share's server four; the jobs wait on the I/O threads. The detected drives go to the Logger ("Disk I/O: drive D: (HDD, SATA)"). Not built: whole-piece read cache lines for hard disks (the read cache's line size stays one setting).
- **Page and detection:** the Disk I/O page in all three GUIs and the Web UI in 1.1.38; drive detection and the platforms' priority calls in 1.1.39 (Windows: volume disk extents and seek penalty, without elevation; UNC and mapped drives are Network without asking the server. Linux: `statfs`, sysfs `rotational`, partitions to their disk, `dm`/`md` slaves, USB as removable. macOS: IOKit's medium type. FreeBSD: `kern.geom.confxml`'s rotation rate, read from the disk's provider since 1.1.40; umass disks are not seen as removable).
- **Busy disk:** while either throttle box is on (nothing is timed otherwise), writes (whole write jobs) and file reads for peers are timed per drive; a drive is busy while the 90th percentile of its last two seconds is more than its allowance above the lowest per-second 10th percentile of three minutes. The engine then halves the download (writes) or upload (reads) rate, holds three seconds, halves again while busy, grows 5% a second when quiet and drops the cap after 30 quiet seconds, never below 50 kB/s. It is one global cap per direction, merged with keep ping low's (the lower wins), shown as the status bar's "(auto ...)" and in the Logger, not a per-drive factor or a "slowed for the disk" tooltip.
- **Open:** measured numbers for the allowances and the throttle on real disks (a hard disk, the Samba share, a USB disk), and drive detection on macOS and FreeBSD hardware (BACKLOG "Disk and storage").

## The write hold

Issue #12 asked for a write cache. Until 1.2.131 every 16 KiB block was written as it came, through the system's cache. Since 1.2.131 (D3's write-back cache, `disk/write_hold.rs`) a piece's blocks wait in memory, hashed as they come in order, and the complete piece is written before its verdict, one call per run of adjacent blocks, still through the system's cache. `use_write_cache` (on) and `write_cache_size` (-1: 4096 blocks, 64 MiB, for all disk threads; 0 off) are in the Advanced table. Over the budget, the thread that took a block writes its pieces holding the most until it is under 7/8; blocks of a piece nothing has joined for two minutes are written; reads, checks, moves, renames, priority changes, stops and shutdown write a storage's held blocks first, and a delete drops them. A write error frees the whole piece in the picker (1.2.132). A killed or crashed process loses what was held (up to 64 MiB; before 1.2.131 the system's cache kept such writes): resume data counts held blocks as finished, so after a crash those pieces fail their hash and are downloaded again, and since 1.2.133 a failed piece with blocks from the resume data blames none of its peers (smart ban still compares their blocks once it passes).

### Measurements, 2026-12-04

The test PC, Windows 11, `E:` a Storage Spaces two-way mirror of two USB hard disks (NTFS, sparse files), the PC in use meanwhile: CPU seconds and finish times are not reliable, file layout and read-back are. "Fragments" are the file's extents (`FSCTL_GET_RETRIEVAL_POINTERS`); "read back" reads the whole file cold after the write. `lt-swarm write-disk` writes one file as a download would (blocks of `--inflight` pieces in parallel, shuffled), in a mode per run; `lt-swarm download-disk` runs the engine (four local seeds, one downloader into `--dir`).

Writing patterns, `write-disk`, 4 GiB, 1 MiB pieces, 32 in flight, full speed (two rounds each):

| Mode | To disk | Fragments | Read back |
|---|---|---|---|
| Blocks through the cache (before 1.2.131) | 35-40 s | 1,422-2,562 | 107-125 MB/s |
| Whole pieces through the cache (the hold) | 35-37 s | 2,265-2,286 | 113-117 MB/s |
| Write-through (`FILE_FLAG_WRITE_THROUGH`) | 34-37 s | 4,086-4,094 | 62-63 MB/s |
| Write-through plus a flush per piece (libtorrent 2.1's Windows default) | 50 s | 4,094-4,096 | 62-63 MB/s |
| Unbuffered (`FILE_FLAG_NO_BUFFERING`) | 53-55 s | 4,070-4,093 | 62 MB/s |
| Blocks into a file allocated in full first (`set_len`, not sparse) | 75 s | 1 | 149 MB/s |

The allocated file's time includes NTFS filling the file with zeros up to each write's offset (its valid data length), so it is not the cost of writing alone; Rookparcel does not allocate on Windows (sparse files; "Pre-allocation" below).

A slow line, `write-disk --rate 5`, 1 GiB at 5 MB/s, 4 MiB pieces, 8 in flight (three rounds each): blocks made 1,474-1,506 fragments and read back at 62-63 MB/s; whole pieces 384-410 fragments and 117-120 MB/s. With another program reading the same disk (`--load 1`), blocks and whole pieces were within each other's range (1,004-2,587 fragments, 112-138 MB/s).

The engine, `download-disk`, hold off and on in turns:

| Run | Hold | Fragments | Read back |
|---|---|---|---|
| 1 GiB at 5 MB/s, 4 MiB pieces, 1.2.130 | (none) | 614 | 97 MB/s |
| the same, 1.2.131, two rounds | off | 594-635 | 105-106 MB/s |
| the same, 1.2.131, two rounds | on | 390-392 | 114-116 MB/s |
| 4 GiB at full speed, 1.2.130, two rounds | (none) | 1,771-2,080 | 133-135 MB/s |
| the same, 1.2.131, one round | off | 2,286 | 112 MB/s |
| the same, 1.2.131, one round | on | 2,258 | 136 MB/s |

At full speed the time to disk stayed the same (36.1 s off, 37.4 s on, 37.5-37.6 s for 1.2.130); a piece now counts as had only once written, so the finish moves towards that time (24.1 s off, 28.8 s on). Not measured: a Linux or macOS hard disk, an SSD (no seek to save), a machine with little memory, CPU on an idle PC. To repeat (a few minutes per run; `--dir` on the disk to test):

```text
lt-swarm write-disk --dir E:\bench --mb 1024 --piece-kib 4096 --rate 5 --inflight 8 --modes block,piece --rounds 3
lt-swarm download-disk --dir E:\bench --mb 1024 --piece-kib 4096 --seeds 4 --rate 5 --write-cache both --rounds 2
lt-swarm download-disk --dir E:\bench --mb 4096 --seeds 4 --write-cache both --rounds 2
```

## Pre-allocation (D92)

Issue #13 asked for a pre-allocate option. Since 1.2.138 **Pre-allocate all files** (`preallocate_files`, General > When Downloading, off) reserves each wanted file at its full length before it downloads, through `disk/allocate.rs`: Linux `fallocate(fd, 0, 0, len)` on x86_64 and aarch64 (never glibc's `posix_fallocate`, which writes a byte per block where the file system has no call), macOS `F_PREALLOCATE` (contiguous first, then any) and `ftruncate`. The storage check makes the files it did not find (wanted, not priority 0, not pad files) once it has passed; a file set from priority 0 is made at once, after every priority is stored; a file first opened by a write or an export is made at its full length (`create_new`, so a file another torrent made meanwhile is opened as found). A file already on disk is never touched. With `.!ut` names on (D77), a file still under its plain name (complete once, then moved away) is left to its first write, so no full-size file of zeros appears under a real name. Where the file system has no call (`EOPNOTSUPP` and its kin) the file is deleted again, the Logger says so once per check, and files are made as they download; any other error (`ENOSPC`, a quota) fails the check or the priority change and deletes every file that call made, so the torrent stops with the error at its start. The torrent keeps `rp-allocated` for compatibility. Since 1.3.70 [Delete Data](work/done/delete-changed-files.md) checks each pre-allocated file against its saved file ID, size and modification time, even before the first block arrives.

Windows has no such call for a normal program: a non-sparse file's valid data length makes NTFS write zeros up to each write's offset, and `SetFileValidData` (needs `SeManageVolumePrivilege`, and shows the disk's old data) is ruled out. One write at the end of a new non-sparse 4 GiB file took 28 s on the USB hard-disk mirror and 0.6 s on the NVMe SSD; zero-filling up front would write every download twice and make each start wait. So the box is grey there (enabled in a window onto a remote host), and the Web UI shows it fixed on a Windows host. FreeBSD is greyed too: its `posix_fallocate` falls back to `vop_stdallocate`, which writes the range (UFS has no allocate of its own), and ZFS refuses it.

Measurements, 2026-12-05, the Xubuntu VM (ext4 on a VMware virtual disk on the host SSD; read-back figures in a VM say nothing and are left out), `lt-swarm write-disk` with `piece-alloc` reserving the file through `preallocate` first:

| Run | Blocks | Whole pieces | Whole pieces, pre-allocated |
|---|---|---|---|
| 4 GiB, 1 MiB pieces, 32 in flight, full speed, two rounds: extents | 57-123 | 56-64 | 3 |
| 1 GiB at 5 MB/s, 4 MiB pieces, 8 in flight, one round: extents | 108 | 123 | 2 |

Reserving 4 GiB took 0.001-0.002 s. Read-back on a hard disk (2026-12-05, the USB hard-disk mirror; a fully allocated 20 GiB virtual disk on it attached to the Xubuntu VM): two 2 GiB files written together in random 1 MiB pieces, flushed every 64 MiB, then each file's extents read in file order straight from the disk image on the host with `FILE_FLAG_NO_BUFFERING` (VMware's host cache otherwise answered the guest's reads at 2-3 GB/s; the image's own 186 pieces cost both cases alike). ext4: 238-244 extents read at 145-148 MB/s, reserved (2 extents) at 157-162, written in order 165. XFS: 2,015-2,024 extents at 81-85 MB/s, reserved (1 extent) at 157-163, in order 161. Btrfs (loop image) made 2,015-2,025 extents against 1 reserved: a first write into reserved space lands in place. Writing the 4 GiB took 38.5 s reserved against 55.5 s on ext4, and 41 s against 25 s on XFS (its unwritten extents split under random writes). Not measured: ZFS, APFS on a spinning disk.

Some file systems take the call and write zeros all the same, so they are treated as having none (`allocate.rs`; Linux by `fstatfs` `f_type`, macOS by `f_fstypename`). Measured 2026-12-05 with 3 GiB, one call then a 1 MiB write and `fsync` near the end, against a file grown with `truncate`: Xubuntu VM (kernel 7.0, loop images) ext4 0.009 s and 0.006 s; `ntfs3` took the call in 0.03 s and then 8.6 s for the write (2.1 s grown; with its `sparse` mount option 2.0 s against 0.005 s), so NTFS keeps a valid data length as on Windows; FAT32 wrote the whole length in the call (2.3 s); exFAT and `ntfs-3g` refused. Real Mac (disk images): APFS 0.004 s and 0.48 s, HFS+ 0 s; FAT32's `ftruncate` wrote 1.1 s; exFAT's write near the end took 0.85 s. So Linux refuses NTFS (both magics), FAT, exFAT and SMB (`cifs`, `smb2`: the server decides, and a Windows server is NTFS); macOS reserves only on `apfs` and `hfs`. Not refused: FUSE (`mergerfs` passes the call through; `ntfs-3g` refuses it itself), NFS, ZFS on Linux (which may take the call without reserving). XFS and Btrfs take the call (0.13 s and 0.007 s for 3 GiB) and write nothing (a write near the end 0.007 s and 0.014 s); the allocate and prealloc tests pass on both.

Known costs, as in libtorrent's allocate mode: a recheck, or a full check after a lost record, hashes every pre-allocated file in full (zeros included) where a sparse download had little to read; moving a torrent to another drive copies its files in full; a file set to priority 0 after it was made keeps its space and takes its edge pieces' blocks (not the part file); and the resume check's length test no longer catches data lost in a power cut after the record was saved, since the files have their full length from the start. SMB measured with a share of the Windows VM mounted on Linux (`smb2`, a temporary user and share, removed after): `fallocate` returned at once and the server's file was full size, not sparse, with a valid data length of 0; one 1 MiB write at the end raised it to the full 3 GiB, so the server wrote the zeros (0.26 s on that VM's SSD-backed disk; a hard disk takes the Windows time). So SMB is refused like NTFS.

## An unmounted save path

A Linux mount unmounted under a running torrent leaves its mount point as an empty folder of the file system above, so the files the torrent makes next would go there. `disk/save_device.rs` notes the device of the save path (or of its nearest folder that exists) and the other devices of the folders above it when the storage's check starts and after every move. Before a file is made (a block for a file not on disk, an empty file of the check, the part file, an export from it) the save path is looked at again: on one of the file systems above, the file is not made and the write fails with a plain error, so the torrent stops (not D79's hold, whose probe would find the empty folder and start it again). Existing files open without the look, so only creates pay a few `stat`s. Another device is followed, not refused: a network or FUSE file system mounted again gets a new id, and an automount point shows the automounter's until it is used. Left open: a torrent started while the mount is already gone (it notes the root), and a Start after the error before the mount is back, which D79's resume check holds only when the torrent has pieces. Windows has no stable volume id in `std` and is not checked; a pulled drive's path fails there by itself.

## Writing at the disk's pace (proposed D103)

Written 2026-12-11_133330_1796992410; approved 2026-12-11_142312_1796995392 (D103, answers under the questions). Part A built in 1.3.15, part B in 1.3.16 ("Part A as built" and "Part B as built" below; [work file](work/done/disk-pace.md)). The owner: "if I download to an SD card, it chokes up as soon as it starts to download faster. Maybe some smart throttle?" They also asked that it be storage agnostic: no guessing what kind of drive it is, and no tuning for each kind.

### What happens on a memory card (measured 2026-12-11)

A Mac Studio (macOS 26), a 512 GB SD card in a USB reader ("Generic MassStorageClass"), FAT32 with 32 KiB clusters, through macOS 26's FSKit `msdos`. Rookparcel detects it as "removable, USB". `dd` writes 30 MB/s in order. `lt-swarm download-disk --trace` (four local seeds, 1 MiB pieces, the write hold on):

| Run | Download | On the card | Stalls |
|---|---|---|---|
| 2 GiB, random order, no limit | bursts up to 170 MB/s | 291 s (7.4 MB/s) | 0 MB/s from 56 s to 233 s; all four peers timed out at 173 s |
| 1 GiB, random order, busy-disk throttle on | | 85 s (12.6 MB/s) | 25 s at the start; no cap was set before the stall |
| 1 GiB, random order, 20 MB/s cap | 9.8 MB/s on average | 132 s | about 25 s at the start, at 331 MB and at 591 MB |
| 1 GiB, random order, 10 MB/s cap | 5.6 MB/s on average | 192 s | about 25 s at the start, at 311 MB and at 661 MB |
| 1 GiB, **in order** (sequential), no limit | 109 MB/s (into memory) | **55 s (19.5 MB/s)** | none |

The engine stayed responsive throughout: a status request was answered in at most 30 ms. The stalls are in the disk threads. A sample showed one thread blocked in `pwrite` and another in `open` on the same file for the full three seconds sampled.

The same thing happens without Rookparcel. A Python script writing 1 MiB chunks of a new 1 GiB file in random order, paced at about 100 MB/s, had one `pwrite` blocked for 14 s, and its `fsync` took 357 s. Written as fast as possible (all into the cache first), 512 MiB in random order took 13-20 s to reach the card, because the system then writes it out sorted. So the cost is the system writing pieces back in the order they arrive, while the download keeps running. On a memory card that order is random, and FAT also fills each new gap in a file with zeros.

The busy-disk throttle (part 4) cannot see this. A write returns from the system's cache in microseconds until the cache is full. Then one write blocks for 14-25 s, before the throttle has its 8 timings and its baseline. A fixed cap does not help either: at 10 MB/s, a third of the card's speed, it still stalls every 300 MB.

### Can the system tell us it is a memory card?

Partly, and never in a way to rely on:

| Platform | What it says |
|---|---|
| macOS | A built-in reader: `Physical Interconnect` "Secure Digital" (the Studio's "Built In SDXC Reader"). A USB reader or stick: only "USB", `Removable`/`Ejectable`, and "Generic MassStorageClass"; `Medium Type` (Solid State or Rotational) is missing, as for this card. |
| Windows | `BusTypeSd` / `BusTypeMmc` for a built-in reader; a USB reader or stick says `BusTypeUsb` and its removable-media bit; the seek-penalty query often fails over USB. |
| Linux | `mmcblk*` for a built-in reader; a USB reader or stick is an `sdX` with `removable` 1 and often `rotational` 1, which is wrong. |
| Every platform | FAT32 or exFAT (how cards and sticks come) is a hint, not proof. |

Even a correct answer says little about speed. Cards differ more than tenfold (A1/A2, V30, cheap ones), a fast USB SSD needs none of this, and our detection already calls every USB drive "removable" (`disk/drive.rs`). So the drive type stays a hint for where to start. Each part below works from measurements.

### A. Downloads follow what reaches the disk

- **Measure what reaches the disk, not what the system's cache accepts.** On each drive, after every few MB written (to start, 4 MiB or one second's worth), the disk thread asks the system to write that file's data to the disk and waits: `fdatasync` on Linux, `fsync` on macOS (not `F_FULLFSYNC`; the drive's own cache does not matter here), `FlushFileBuffers` on Windows. Bytes written divided by the time that took is the drive's real rate. Linux could instead use `sync_file_range` to start the writeback early and in file order.
- **Control:** the download is capped at the measured rate plus a margin, and the cap grows about 5% a second while syncs stay short. When a sync takes longer than about a second the cap is halved, as in uTP. This keeps a few seconds of unwritten data in memory instead of gigabytes, so a write never blocks for minutes and peers never time out. The cap goes away when the drive is clearly faster than the download. It shares the global class with keep ping low and the busy-disk throttle (the lowest cap wins) and never changes a limit the user set.
- **Fast drives pay nothing:** once a drive has been measured at several times the download rate for a minute, syncs become rare (every 256 MiB or so). On an SSD the throttle never sets a cap, so no detection is needed.
- **Also:** less is lost when a card or stick is pulled out, and "Completed" means the data is on the drive.
- **Risks to measure:** a sync on a busy hard disk or a network share is slower, so it must not block peers' reads. Syncs would run on their own thread per drive, not in the two job slots a removable drive has. On Windows, `FlushFileBuffers` also empties the drive's own cache, which costs more than on Unix.

### B. In order when the disk is too slow

- **Trigger:** part A's cap is in force on the drive, so the disk is what limits the download. The drive type plays no part. An SSD almost never triggers it, while a hard disk, a card, a stick or a slow share does when it falls behind.
- **Picking:** while it holds, each torrent on that drive picks pieces from a window just ahead of the first missing piece of each file (for example 128 MiB), rarest first inside the window. It takes pieces outside the window only when no peer has any inside it. Writes then mostly extend the file in order: no zero-filled gaps on FAT and exFAT, and no seeks on a hard disk. For 1 GiB on the card: 55 s to disk, against 85-192 s in random order.
- **Swarm cost:** the torrent shares rare pieces a little later, but only while the disk limits it anyway. libtorrent has no such mode; this is ours.

### Detection's remaining job

Removable, SD, MMC, USB and FAT/exFAT drives start part A with a sync from the first byte and a modest starting cap, instead of finding out with a stall. The Logger names the drive and when its cap changes ("Disk I/O: /dev/disk8 takes 18 MB/s; downloads follow it"). `drive_overrides` still applies.

### Questions for the owner

- **Q1.** Build A first, then B?
- **Q2.** On by default? A only caps a drive that cannot keep up, so it could be on, as drive tuning is. B changes the piece order and could be its own box on the Gaming page ("Download in order when the disk is too slow").
- **Q3.** A replaces "Slow downloads down (disk writes)" (same aim, a signal that works), or sits beside it?
Answers of 2026-12-11_142312_1796995392: Q1 A first, then B; Q2 A on by default, B an opt-in box on the Gaming page and offered in the Setup Guide; Q3 A takes over "Slow downloads down (disk writes)".

- **Q4.** Answered 2026-12-11_141836_1796995116: a file FAT cannot hold is refused before it downloads (D104, 1.3.14).

### Part A as built (1.3.15)

- **`disk/pace.rs`**, one `Pace` per drive (`smart::Drive::pace`). `write_run` reports each write to a file (not the part file) with its offset; a thread of the drive's own (`lt-sync`, made at the first write, gone after 30 s without one) syncs the batch's files when a batch is full or a second old: `fdatasync` on Linux, `fsync` on macOS and FreeBSD (`std`'s `sync_data` is `F_FULLFSYNC` on Apple), `FlushFileBuffers` on Windows. A writer waits while two batches are unsynced.
- **Counting:** a write past a file's known end counts the gap too (FAT, exFAT and NTFS without sparse files write zeros there first; a new handle's length is read once). Without that, the card's first syncs looked like 50 kB/s and the cap stayed there.
- **Rate:** when a batch was waiting as the sync before it ended, the drive was behind and wrote the batch in the time between the two ends (a moving average); otherwise only a higher rate is taken from the sync's own time. Batches are a second of that rate, 8-256 MiB (16 MiB at first).
- **Engine (`engine/disk_limit.rs`):** each second, the slowest drive that fell behind (a writer waited, a batch was waiting when a sync ended, or more than a batch is unsynced) caps the download at nine tenths of its rate (half the download's rate until measured), again after three seconds while it stays behind; once it keeps up the cap rises 5% a second or straight to nine tenths of its rate, and goes after 30 quiet seconds. Logger: "/dev/disk8 (removable, USB) cannot keep up: downloads limited to ... kB/s". Uploads keep part 4's read timing.
- **Measured 2026-12-11, the test card, `lt-swarm download-disk --trace`, 1 GiB, 1 MiB pieces, four local seeds:**

| Line | Paced | Unpaced |
|---|---|---|
| 20 MB/s | 113 s, steady after a 25 s start | 131 s, with about 60 s at 0 MB/s |
| 40 MB/s | 70 s | 96 s, with about 40 s at 0 MB/s |
| No limit (local seeds at 160 MB/s) | 2 GiB: 189 s and 244 s (before the gap counting) | 2 GiB: 291 s (all four peers timed out) and 145 s |

  Without a limit the local seeds deliver gigabytes before the system writes any, so it can sort them all: that case varies most and favours no pacing; a real line delivers far slower. Peers never timed out with pacing. Status answers stayed under 50 ms in every run.
- **Left for part B:** the start's 20-70 s at about 0 MB/s on FAT, while the card fills the new file with zeros up to the first far pieces.

### Part B as built (1.3.16)

- **Picker (`engine/picker.rs`, `set_disk_order`):** within each priority, the pieces in a window after the first one still wanted come first, rarest first among them (random among equals), then the rest in piece order. The window is 128 MiB of pieces (at least 4). The user's Download in Sequential Order wins. The window moves with the lazy rebuild (at most every 500 ms).
- **Engine (`engine/disk_limit.rs`, `apply_disk_order`):** with `disk_in_order` (off by default), the running torrents on the drive the download is capped for (by drive key, as the disk threads found it) get the window; all go back to rarest first once the cap goes. Not used while no cap holds, so the first second of a download is still in random order (the 10 s left at the start on the card).
- **Settings and UI:** `disk_in_order` (remote protocol 27), "Download in order while the disk is too slow", indented under the download box and greyed without it on every GUI and the Web UI, and on the Setup Guide's disks page as a box of its own (the owner's choice). 34 translations (Gemini reviewed them: seven changed).
- **Fixed in part A on the way (1.3.16):** a batch smaller than the batch size waited for the syncing thread's idle time (30 s) when the sync before had been fast: only a full batch woke the thread (seen on Linux, where tmpfs syncs at once). Batches no longer hold the files open (`Weak`: a file the pool closes is skipped; while a file's own sync runs it is held open, which a rename survives but a removal of its folder may not until it ends), files with under 256 KiB in a batch are not synced, and Linux syncs with `sync_file_range` instead of `fdatasync` (no journal commit per file): 3,000 tiny files took over 120 s on Linux before, 0.7 s after.
- **Measured 2026-12-11, the test card, 1 GiB:** 93 s at 20 MB/s (A alone 113 s, unpaced 131 s) and 52-59 s at 40 MB/s (A alone 70 s, unpaced 96 s). The internal SSD, 2 GiB without a limit: 11.9-14.6 s paced against 12.7 s unpaced (noise). Linux and Windows: all core tests pass (Ubuntu VM, Windows ARM64 VM). Not measured: a hard disk, a share, a real swarm.

## Sources

- [SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN](https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-setthreadpriority)
- [DEVICE_SEEK_PENALTY_DESCRIPTOR](https://learn.microsoft.com/windows/win32/api/winioctl/ns-winioctl-device_seek_penalty_descriptor)
- [ioprio_set(2)](https://man7.org/linux/man-pages/man2/ioprio_set.2.html)
- [qBittorrent issue 17632: limit disk I/O while rechecking](https://github.com/qbittorrent/qBittorrent/issues/17632)
- [qBittorrent issue 11541: I/O errors on slow hard disks](https://github.com/qbittorrent/qBittorrent/issues/11541)

- **Release review (1.3.17, 2026-12-11):** a handle the pool opened again was counted from byte 0 at its first write (the batch filled with bytes never written, the rate rose and the cap stopped limiting): its length is now read before the write, and ends are kept for every open handle. Writers wait after leaving the drive's job slot (`pace::settle`, so peers' reads do not queue behind them) and give up after 30 s without a finished sync (a hung share or reader); a syncing thread that panics lets them go. A cap that caught up now grows straight to nine tenths of the rate last measured (the drive is reported only while behind, so this never happened before), and a cap near 4 GB/s no longer overflows. Batches of mostly small, unsynced files give no rate sample.
- **Settled (1.3.19):** a write job waits only for its own drive's pace; held pieces it writes out to other drives on the way (`relieve`) no longer hold its disk thread. Known limit, kept: a file renamed to an absolute path on another drive is paced (and measured) as the save path's drive; looking its drive up at every write would be disk work on the write path for a rare case.
- **Measured again on the test card (2026-12-11_212635_1797020795, 1.3.20), 1 GiB, 1 MiB pieces, four local seeds:** in order at 20 MB/s 82-86 s (93 s before), at 40 MB/s 57 s, and with no limit 53 s; part A alone at 40 MB/s 58-96 s over six runs against 57-92 s for 1.3.17 on the same card, run in turns (after the start the same 20 MB/s on average: the totals differ by the start's zero-filling, 14-56 s, which follows where the first pieces land); unpaced at 40 MB/s one run sat 46 s at 0 MB/s, paced runs at most 12 s. Peers never dropped; status answers at most 50 ms. The internal SSD, 2 GiB without a limit: 9.9-10.5 s paced, 9.6-10.7 s unpaced. One change of 1.3.18 was taken back on the way: counting a drive as behind only with two batches unsynced let the cap go while a sync ran, and the card stalled again (128 s at 20 MB/s against 104 s with the old test).


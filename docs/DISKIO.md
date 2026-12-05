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

The owner's PC, Windows 11, `E:` a Storage Spaces two-way mirror of two USB hard disks (NTFS, sparse files), the PC in use meanwhile: CPU seconds and finish times are not reliable, file layout and read-back are. "Fragments" are the file's extents (`FSCTL_GET_RETRIEVAL_POINTERS`); "read back" reads the whole file cold after the write. `lt-swarm write-disk` writes one file as a download would (blocks of `--inflight` pieces in parallel, shuffled), in a mode per run; `lt-swarm download-disk` runs the engine (four local seeds, one downloader into `--dir`).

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

Issue #13 asked for a pre-allocate option. Since 1.2.138 **Pre-allocate all files** (`preallocate_files`, General > When Downloading, off) reserves each wanted file at its full length before it downloads, through `disk/allocate.rs`: Linux `fallocate(fd, 0, 0, len)` on x86_64 and aarch64 (never glibc's `posix_fallocate`, which writes a byte per block where the file system has no call), macOS `F_PREALLOCATE` (contiguous first, then any) and `ftruncate`. The storage check makes the files it did not find (wanted, not priority 0, not pad files) once it has passed; a file set from priority 0 is made at once, after every priority is stored; a file first opened by a write or an export is made at its full length (`create_new`, so a file another torrent made meanwhile is opened as found). A file already on disk is never touched. With `.!ut` names on (D77), a file still under its plain name (complete once, then moved away) is left to its first write, so no full-size file of zeros appears under a real name. Where the file system has no call (`EOPNOTSUPP` and its kin) the file is deleted again, the Logger says so once per check, and files are made as they download; any other error (`ENOSPC`, a quota) fails the check or the priority change and deletes every file that call made, so the torrent stops with the error at its start. The files made are the torrent's (`rp-allocated` in its record, `Torrent::allocated`, boxed): Delete Data takes their `.!ut` names after a restart though no data is in them yet.

Windows has no such call for a normal program: a non-sparse file's valid data length makes NTFS write zeros up to each write's offset, and `SetFileValidData` (needs `SeManageVolumePrivilege`, and shows the disk's old data) is ruled out. One write at the end of a new non-sparse 4 GiB file took 28 s on the owner's USB hard-disk mirror and 0.6 s on the NVMe SSD; zero-filling up front would write every download twice and make each start wait. So the box is grey there (enabled in a window onto a remote host), and the Web UI shows it fixed on a Windows host. FreeBSD is greyed too: its `posix_fallocate` falls back to `vop_stdallocate`, which writes the range (UFS has no allocate of its own), and ZFS refuses it.

Measurements, 2026-12-05, the Xubuntu VM (ext4 on a VMware virtual disk on the owner's SSD; read-back figures in a VM say nothing and are left out), `lt-swarm write-disk` with `piece-alloc` reserving the file through `preallocate` first:

| Run | Blocks | Whole pieces | Whole pieces, pre-allocated |
|---|---|---|---|
| 4 GiB, 1 MiB pieces, 32 in flight, full speed, two rounds: extents | 57-123 | 56-64 | 3 |
| 1 GiB at 5 MB/s, 4 MiB pieces, 8 in flight, one round: extents | 108 | 123 | 2 |

Reserving 4 GiB took 0.001-0.002 s. Read-back on a hard disk (2026-12-05, the owner's USB hard-disk mirror; a fully allocated 20 GiB virtual disk on it attached to the Xubuntu VM): two 2 GiB files written together in random 1 MiB pieces, flushed every 64 MiB, then each file's extents read in file order straight from the disk image on the host with `FILE_FLAG_NO_BUFFERING` (VMware's host cache otherwise answered the guest's reads at 2-3 GB/s; the image's own 186 pieces cost both cases alike). ext4: 238-244 extents read at 145-148 MB/s, reserved (2 extents) at 157-162, written in order 165. XFS: 2,015-2,024 extents at 81-85 MB/s, reserved (1 extent) at 157-163, in order 161. Btrfs (loop image) made 2,015-2,025 extents against 1 reserved: a first write into reserved space lands in place. Writing the 4 GiB took 38.5 s reserved against 55.5 s on ext4, and 41 s against 25 s on XFS (its unwritten extents split under random writes). Not measured: ZFS, APFS on a spinning disk.

Some file systems take the call and write zeros all the same, so they are treated as having none (`allocate.rs`; Linux by `fstatfs` `f_type`, macOS by `f_fstypename`). Measured 2026-12-05 with 3 GiB, one call then a 1 MiB write and `fsync` near the end, against a file grown with `truncate`: Xubuntu VM (kernel 7.0, loop images) ext4 0.009 s and 0.006 s; `ntfs3` took the call in 0.03 s and then 8.6 s for the write (2.1 s grown; with its `sparse` mount option 2.0 s against 0.005 s), so NTFS keeps a valid data length as on Windows; FAT32 wrote the whole length in the call (2.3 s); exFAT and `ntfs-3g` refused. Real Mac (disk images): APFS 0.004 s and 0.48 s, HFS+ 0 s; FAT32's `ftruncate` wrote 1.1 s; exFAT's write near the end took 0.85 s. So Linux refuses NTFS (both magics), FAT, exFAT and SMB (`cifs`, `smb2`: the server decides, and a Windows server is NTFS); macOS reserves only on `apfs` and `hfs`. Not refused: FUSE (`mergerfs` passes the call through; `ntfs-3g` refuses it itself), NFS, ZFS on Linux (which may take the call without reserving). XFS and Btrfs take the call (0.13 s and 0.007 s for 3 GiB) and write nothing (a write near the end 0.007 s and 0.014 s); the allocate and prealloc tests pass on both.

Known costs, as in libtorrent's allocate mode: a recheck, or a full check after a lost record, hashes every pre-allocated file in full (zeros included) where a sparse download had little to read; moving a torrent to another drive copies its files in full; a file set to priority 0 after it was made keeps its space and takes its edge pieces' blocks (not the part file); and the resume check's length test no longer catches data lost in a power cut after the record was saved, since the files have their full length from the start. SMB measured with a share of the Windows VM mounted on Linux (`smb2`, a temporary user and share, removed after): `fallocate` returned at once and the server's file was full size, not sparse, with a valid data length of 0; one 1 MiB write at the end raised it to the full 3 GiB, so the server wrote the zeros (0.26 s on that VM's SSD-backed disk; a hard disk takes the Windows time). So SMB is refused like NTFS.

## An unmounted save path

A Linux mount unmounted under a running torrent leaves its mount point as an empty folder of the file system above, so the files the torrent makes next would go there. `disk/save_device.rs` notes the device of the save path (or of its nearest folder that exists) and the other devices of the folders above it when the storage's check starts and after every move. Before a file is made (a block for a file not on disk, an empty file of the check, the part file, an export from it) the save path is looked at again: on one of the file systems above, the file is not made and the write fails with a plain error, so the torrent stops (not D79's hold, whose probe would find the empty folder and start it again). Existing files open without the look, so only creates pay a few `stat`s. Another device is followed, not refused: a network or FUSE file system mounted again gets a new id, and an automount point shows the automounter's until it is used. Left open: a torrent started while the mount is already gone (it notes the root), and a Start after the error before the mount is back, which D79's resume check holds only when the torrent has pieces. Windows has no stable volume id in `std` and is not checked; a pulled drive's path fails there by itself.

## Sources

- [SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN](https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-setthreadpriority)
- [DEVICE_SEEK_PENALTY_DESCRIPTOR](https://learn.microsoft.com/windows/win32/api/winioctl/ns-winioctl-device_seek_penalty_descriptor)
- [ioprio_set(2)](https://man7.org/linux/man-pages/man2/ioprio_set.2.html)
- [qBittorrent issue 17632: limit disk I/O while rechecking](https://github.com/qbittorrent/qBittorrent/issues/17632)
- [qBittorrent issue 11541: I/O errors on slow hard disks](https://github.com/qbittorrent/qBittorrent/issues/11541)

# Fresh Windows on Hetzner Cloud

`new-windows-vm.ps1` makes a new Hetzner Cloud server and installs Windows Server 2025 on it from scratch, with no clicks in the console. When it returns, the server answers on SSH (key login as Administrator, PowerShell shell) and RDP (Administrator with a random password), and it deletes itself after `-DeadlineHours` (default 4). A fresh install works in any location and is never older than the ISO; a snapshot of one (below) is ready in minutes.

```powershell
.\tools\hetzner-windows\new-windows-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md
.\tools\hetzner-windows\remove-windows-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -Id <server id>
```

The SSH key, the known_hosts file, the Administrator password and console screenshots of the install go to `-WorkDir` (default `%TEMP%\hetzner-windows-<name>`). Neither API token is printed.

## The snapshot: a ready server in minutes

A fresh install takes 20-30 minutes and the build tools another 10. `make-windows-image.ps1` turns
one install into a snapshot with Visual Studio 2022 Build Tools (C++), Rust stable (minimal,
clippy, rustfmt) and Git; `new-from-snapshot.ps1` starts a server of any type from it. Its default
types are the 16- and 8-core shared ones: builds and tests spread over the cores, and a run that
ends sooner costs about the same.

```powershell
# once (or to refresh the tools): build on cx23, the smallest disk, so any type can start it
.\tools\hetzner-windows\new-windows-vm.ps1 -TokenFile ~/dev/Hetzner_API_Key.md -Type cx23 -WorkDir <dir>
.\tools\hetzner-windows\make-windows-image.ps1 -TokenFile ~/dev/Hetzner_API_Key.md -Id <server id> -WorkDir <dir> -ReplaceOld
# each time
.\tools\hetzner-windows\new-from-snapshot.ps1 -TokenFile ~/dev/Hetzner_API_Key.md   # cx53, else cx43, cpx51, cpx41
```

- A snapshot starts only on a type whose disk is at least the snapshot's, so it is built on
  `cx23` (40 GB); `new-from-snapshot.ps1` grows C: to the bigger disk.
- The snapshot starts in every location (built in nbg1, tried in hel1: SSH in 1 minute, ready
  in 2). `-Type` and `-Locations` take lists (`-Type cx43,cx53`); a type with no capacity
  answers "error during placement" and the next is tried.
- Not on the newer `cpx*2` types: a `cpx62` in nbg1 never answered SSH in 10 minutes
  (2026-12-09; the script deletes it). When no `cx` type has room, `cx23` always started.
- Before the snapshot, `make-windows-image.ps1` removes the self-delete task and its token
  (`C:\winlab`), the installers and the temp folders: the snapshot holds no API token. Each
  server made from it gets its own deadline (`-DeadlineHours`, default 4).
- Every server from the snapshot has the same SSH key and Administrator password, kept in
  `~/.ssh/winlab-image` (`.pub`, `.password`). Auto-logon is kept, so GUI tests have a desktop
  session.
- Storage costs about EUR 0.011 per GB and month (the snapshot's size is printed when it is made): the first one, 2026-12-09, stored 14.3 GB, about EUR 0.16 a month. Building it took 12 minutes on a fresh install and about EUR 0.01.
- Rust in the snapshot ages: `-Update` runs `rustup update stable`; rebuild the snapshot now and
  then with `-ReplaceOld`.

## How it works

Hetzner Cloud servers boot with BIOS. The disk sits on virtio-SCSI, and the attached ISO is an AHCI CD drive. The Windows installer can read the CD but cannot see the disk, and the API cannot attach a second ISO or upload one. So the disk becomes its own installer:

1. The server starts in the rescue system (Debian) with Hetzner's Windows Server ISO attached. `rescue-prepare.sh` partitions the disk with MBR: partition 1 is the future C:, and partition 2 (7 GiB, at the end) gets the ISO's files. The script checks `install.wim` and `boot.wim` with `wimlib-imagex verify`. If `install.wim` has unreadable sectors, the launcher attaches the German ISO of the same build, and `wimfix.py` copies the damaged blobs from it, matched by SHA-1 (see the pitfalls below).
2. The script attaches the newest `virtio-win` ISO in place of the Windows one and copies its drivers for `-DriverDir` (`2k25`) to partition 2.
3. It adds vioscsi, viostor and NetKVM to `boot.wim` index 2 (Setup), together with `payload\pe.cmd`. It also adds a `winpeshl.ini` that runs that script in place of the Setup GUI. Then it installs GRUB to the MBR, which chainloads the bootmgr on partition 2.
4. After the ISO is detached and the server reset, the setup runs inside WinPE:
   - `pe.cmd` loads the drivers with `drvload` and gives partition 2 the letter Z:.
   - It runs `setup.exe /unattend:Z:\winlab\autounattend.xml /noreboot`. The answer file formats partition 1, installs the chosen edition there, and takes the virtio drivers into the new system through `PnpCustomizationsWinPE`.
   - It stages `SetupComplete.cmd` and `post.ps1`, writes the Windows boot code to the MBR with `bootsect`, and reboots.
5. `post.ps1` runs as SYSTEM before the first logon:
   - It turns on sshd with the key and makes PowerShell the shell.
   - It enables RDP and ping, and installs the virtio guest tools.
   - It deletes partition 2 and extends C: over it.

   Administrator then logs on automatically, so GUI tests have a desktop session.

If something stalls, `vncshot.py <server id> <png>` takes a screenshot of the console through `request_console`. The launcher does this every 30 s while it waits. Setup logs go to `Z:\winlab\logs` on partition 2, and the rescue system can read them as long as `post.ps1` has not removed it.

## Pitfalls found on 2026-12-01

- **Stale CD size.** After `attach_iso` swaps the medium, the rescue kernel keeps the old CD's size. Reads past it fail with "LBA out of range" until `echo 1 > /sys/block/sr0/device/rescan` runs.
- **Mount as UDF.** `install.wim` is over 4 GiB, so the Windows ISO must be mounted with `-t udf`, not as ISO 9660. The virtio-win ISO has only ISO 9660.
- **Wait for each action.**
  - `enable_rescue` straight after the create fails with `private_net_only_server`, because the create action is still attaching the public IP.
  - A `reset` sent before `enable_rescue` has finished boots the disk, not rescue.
- **sshd firewall rule.** Server 2025 already has an `OpenSSH-Server-In-TCP` rule, but only for the Private profile, and Hetzner's network is Public. `post.ps1` sets the rule to any profile. It also turns off the Shutdown Event Tracker dialog, which appears after every API reset.
- **Unreadable MiB in the English ISO.** Hetzner's storage often cannot read one MiB of the Server 2025 English ISO (ID 115603, 2048-byte LBAs 417280–417791). Once it fails on a server, it fails on every retry and after a detach and reattach. It failed in fsn1 and in nbg1, and read cleanly in nbg1 at other times. The block lies inside `MpAsBase.vdm` (Defender's base signatures). Both ISOs store that file uncompressed with the same SHA-1, so `wimfix.py` takes it from the German ISO (ID 118669). Worth reporting to Hetzner support.
  - The tolerant copy, `wimfix.py copy`, zero-fills only the unreadable 2 KiB sectors. It took about 10 minutes, against about 1 for a clean `cp`.
- **No capacity.** Creating a CX33 can fail later in its create action with "resource is currently unavailable". The launcher then tries the next location; the default order is nbg1, fsn1, hel1.
- **Timing.** On 2026-12-01 a CX33 (€0.017/h) took 23 minutes from the start to a desktop answering on SSH. That covered one capacity retry, the repair, and 8 minutes from the reset to sshd. A deploy costs about one cent.
- **Licensing.** The ISOs are Microsoft's volume-licence (MLF) media. Setup needs no product key, and the system runs unactivated. A fresh install per run never leaves the grace period.
- **No nested KVM** in the rescue system, so running Setup inside QEMU there is not an option.

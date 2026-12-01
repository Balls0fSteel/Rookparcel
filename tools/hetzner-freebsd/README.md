# Fresh FreeBSD on Hetzner Cloud

`new-freebsd-vm.ps1` makes a new Hetzner Cloud server and puts the official FreeBSD VM image on it, with no clicks in the console. When it returns, root logs in over SSH with the run's key (key only, no passwords), the packages in `-Packages` (default `rust python3 curl git bash`) are installed, and the server deletes itself after `-DeadlineHours` (default 4).

```powershell
.\tools\hetzner-freebsd\new-freebsd-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -WorkDir C:\temp\fbsd
ssh -i C:\temp\fbsd\id_freebsd -o UserKnownHostsFile=C:\temp\fbsd\known_hosts root@<ip>
.\tools\hetzner-freebsd\remove-freebsd-vm.ps1 -TokenFile C:\dev\Hetzner_API_Key.md -Id <server id>
```

The run takes about 10 minutes, so an agent should start it in the background with its output going to a log (`pwsh -NoProfile -File ... *> launch.log`). A launcher killed mid-run skips its cleanup: then list the servers labelled `purpose=rookparcel-freebsd` and remove them.

`-WorkDir` (default `%TEMP%\hetzner-freebsd-<name>`) holds the SSH key, `known_hosts` (FreeBSD's host key only; the rescue system's key goes to `known_hosts_rescue`), the NoCloud seed, `state.json` (server id, IP, type, location, deadline) and `info.txt` (versions and sysctls). Neither API token is printed. The other options are `-Types` (default `cx33`, `cpx31`, `ccx13`), `-Locations` (default `fsn1`, `nbg1`), `-Release` (default `15.1-RELEASE`), `-ImageFile`, `-DeadlineHours 0` (no deadline) and `-Keep` (keep a failed server for a look).

## How it works

Hetzner Cloud has no FreeBSD image; FreeBSD 14.3 and 15.1 exist only as installer ISOs. The official VM images include a cloud-init variant instead:

1. The server is created stopped (from `ubuntu-24.04`, which is overwritten), and the launcher waits for the create action. Then it runs `enable_rescue` and `poweron`.
2. In the Linux rescue system, `rescue-write.sh` works on the disk:
   - It downloads `FreeBSD-<release>-amd64-BASIC-CLOUDINIT-ufs.raw.xz` from `download.freebsd.org/releases/VM-IMAGES/<release>/amd64/Latest/` (666 MB, 82 s) and checks it against that folder's `CHECKSUM.SHA256`.
   - It writes the image to `/dev/sda` and runs `sgdisk -e` to move the backup GPT to the end of the 76 GiB disk.
3. The image has partitions bootfs, efiboot0, swapfs (1 GiB), an empty 1 MiB `config-drive`, and rootfs (5 GiB, last). The script formats `config-drive` as FAT labelled `CIDATA`, the NoCloud seed, and copies `meta-data` and `user-data` onto it. Because rootfs stays last, `growfs` grows it to the whole disk on the first boot.
4. The account SSH key is deleted; it served the rescue system only. A `reset` then boots FreeBSD. On the first boot:
   - `rc.d/nuageinit` finds `/dev/msdosfs/CIDATA` and runs the seed.
   - `growfs` grows rootfs.
   - `firstboot_pkg_upgrade` upgrades the pkgbase system (150 packages, 15.1 to 15.1pN) and reboots once.
   - The user-data script runs at rc.local time: it adds the key to `/root/.ssh/authorized_keys`, sets `PermitRootLogin prohibit-password` and `PasswordAuthentication no`, and restarts sshd.
5. The launcher waits until root logs in, `/firstboot` is gone and `kern.boottime` is the same 15 s later (so the upgrade reboot is over). Then it arms the deadline:
   - The BENCH token, the server id and the deadline epoch go into `/root/.hcloud-deadline`, mode 600. They are sent over SSH stdin, never on a command line.
   - `deadline.sh` becomes `/usr/local/sbin/hcloud-deadline`, and an `/etc/crontab` line runs it every 5 minutes.
   - The script uses only the base system: `openssl s_client` with certificate checks, since `fetch` cannot send DELETE. Past the epoch, it sends `DELETE /v1/servers/<id>`.
   - Before going on, the launcher runs `hcloud-deadline check`, a GET of the server with the BENCH token, and requires `HTTP/1.1 200`.
6. `pkg install` (pkg bootstraps itself under `ASSUME_ALWAYS_YES`), then the report: `uname`, `freebsd-version`, `rustc`, `python3`, the socket-buffer sysctls, and the effective `sshd -T` settings. It also checks that no `freebsd` user exists.

## Pitfalls

- **User-data must start with `#!`.** nuageinit creates user `freebsd` with password `freebsd` in wheel when user-data is missing, empty or a `#cloud-config` without `users:`. The BASIC-CLOUDINIT image also appends `PasswordAuthentication yes` and `UsePAM no` to `sshd_config`. On a public IP that is an open door, so the seed is always a shell script, and the script removes the password line.
- **`meta-data` must parse.** nuageinit stops if the NoCloud `meta-data` is missing or not a YAML map. The seed writes `instance-id` and `local-hostname`.
- **nuageinit runs only on the first boot** (`KEYWORD: firstboot`). If a boot goes wrong, rewriting the seed alone does nothing. Write the image again from rescue (`enable_rescue`, then `reset` on the same server).
- **Harmless message:** the user-data log (`/var/log/nuageinit.log`) shows "No host key files found" from the sshd restart's sanity check. sshd still restarts with the new settings: `sshd -T` shows `permitrootlogin without-password`, `passwordauthentication no`.
- **Wait for each action**, as with Windows: `enable_rescue` straight after the create fails while the public IP is being attached.
- **No capacity:** a CX33 create can fail in its action. The launcher then tries the next type, then the next location.
- **DHCP:** the image sets `ifconfig_DEFAULT="SYNCDHCP accept_rtadv"`, and Hetzner's DHCP gives vtnet0 its IPv4 as a /32 (netmask 0xffffffff). No network-config is needed.

## Timing and cost (2026-12-01, cx33 in fsn1)

| Step | Time |
|---|---|
| Create to rescue SSH | 0.7 min |
| Download, write image, seed | 1.7 min (82 s download) |
| Reset to root login | 3.2 min (includes the base upgrade and reboot) |
| `pkg install rust python3 curl git bash` | about 4 min |

The whole run took about 10 minutes. A CX33 costs about €0.017/h, so a deploy costs well under one cent, and a forgotten server costs at most `-DeadlineHours` × €0.017.

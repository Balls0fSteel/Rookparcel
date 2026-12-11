# rookery.sh

A menu and a set of commands for running `rookparcel-nox` as a systemd service on a Linux server
you reach over SSH. It writes the unit, starts and stops it, sets the Web UI login, shows the
logs and the ports to open. It can tie the service to a mounted disk, such as an encrypted RAID,
so nox runs only while that disk is unlocked and mounted.

For a plain service with no menu, the units in [`contrib/systemd`](../systemd) are enough.

## Setup

1. Put `rookery.sh` in the home folder of the account that should run nox (not root). The
   script runs nox as **the owner of the file**.
2. Put the nox AppImage (`rookparcel-nox-<version>-<arch>.AppImage`) in
   `~/Documents/Rookparcel/`, or set `APP` to another folder or to the nox binary. With a
   folder, the newest AppImage in it is used, so updating means dropping in the new one and
   restarting.
3. Run `./rookery.sh install`, or `./rookery.sh` for the menu, which offers to install.
4. Set the Web UI login: `./rookery.sh password`.

It needs bash, systemd, sudo for that account, and `whiptail` for the menu
(`apt install whiptail`).

## Settings

`~/.config/rookery/rookery.conf`, written by the menu and readable by hand. The file is parsed,
never run as a script, because root reads it too.

| Key | Default | Meaning |
|---|---|---|
| `APP` | `~/Documents/Rookparcel` | A folder of `*.AppImage` files, or the nox binary |
| `WEBUI_ADDR` | `127.0.0.1` | `127.0.0.1`: this computer only, reached through `ssh -L`; `0.0.0.0`: every interface |
| `WEBUI_PORT` | `8080` | |
| `WEBUI_HTTPS` | `yes` | A self-signed certificate; its fingerprint is in the logs |
| `TORRENT_PORT` | `6881` | TCP and UDP |
| `DATA_MOUNT` | empty | A mount point: the service runs only while it is mounted, and stops when it is unmounted |
| `DATA_DEVICE` | empty | With `DATA_MOUNT`: and only when it is mounted from this device, such as `/dev/mapper/cryptdata` |
| `SAVE_DIR` | `~/Downloads/Rookparcel` | The default download folder; inside `DATA_MOUNT` when that is set |
| `SAVE_ROOT` | `SAVE_DIR` | The Web UI may save, move and read only in this folder and below (`--webui-save-root`) |

Restart the service after a change, and run `install` again after changing `DATA_MOUNT` or
`DATA_DEVICE`, which are written into the unit.

A `rookery.conf` with no `DATA_MOUNT` line is refused: it comes from an older rookery.sh that
always required a RAID mount. Add `DATA_MOUNT="/mnt/raid"` (and `DATA_DEVICE=...`), or
`DATA_MOUNT=""` for no mount.

## A script that mounts the disk

With `DATA_MOUNT`, the unit is `WantedBy=` the mount, so mounting the disk starts nox when
autostart is on. A script that unlocks and mounts the disk can also call the hook, as root, after
mounting. The hook starts the service, prints a notice that a torrent client is now running, and
tells everyone logged in:

```bash
/home/USER/rookery.sh mount-hook
```

`raid-hook` is the older name of the same command.

## The Web UI login

nox keeps the login in `~/.config/rookparcel/nox/webui.json`, with the password as a salted
PBKDF2 hash. `rookery.sh password` stops the service and runs nox for two seconds on an empty
scratch state (no torrent is loaded), which stores the new hash. Then it starts the service
again. nox 1.3.9 and later get the password in a file only your account can read
(`--webui-pass-file`), deleted afterwards. Older ones get `--webui-pass`, where other accounts on
the computer could see it in the process list for those two seconds.

Without the script: stop the service, type the new password between the quotes of `"password"`
in `webui.json`, and start it. nox 1.3.9 and later store it as its hash at that start. Delete
any backup copy your editor left beside the file.

The service itself never gets `--webui-pass`, so a password changed in the Web UI
(**Preferences > Web UI**) stays the one in force. A password given on nox's command line would
replace it at every start.

## AppImages and systemd

An AppImage started as it is runs nox from a FUSE mount served by a second process. When systemd
stops the service it sends SIGTERM to both at once. The mount can then disappear while nox is
still saving its state, and nox dies of SIGBUS. `KillMode=mixed` avoids that but leaves a dead
mount behind at every stop. So rookery.sh unpacks the AppImage once into
`~/.cache/rookery/<name>/` (about 11 MB; the folders of older versions are removed) and runs nox
from there as the service's only process. `rookery.sh reload` (SIGHUP) then reaches nox: it
rereads the IP filter and reopens its log.

## Commands

```
rookery.sh                   the menu
rookery.sh start|stop|restart|reload|status|logs [N]|ports
rookery.sh install|uninstall
rookery.sh password
rookery.sh mount-hook
```

`uninstall` removes only the unit: downloads, settings and torrent state stay.

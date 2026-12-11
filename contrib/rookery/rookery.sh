#!/usr/bin/env bash
# rookery.sh: a menu and commands for running rookparcel-nox as a systemd service on a
# Linux server (contrib/rookery/README.md).
#
# It runs nox as the account that owns this script, from an AppImage folder (the newest
# *.AppImage there wins, so updating is dropping a new one in) or one binary. It can tie
# the service to a mount, such as an encrypted data disk: the service then runs only while
# that disk is mounted, and a script that mounts it can start nox with `mount-hook`.
#
# Needs bash 4+, systemd, sudo for the account (or run as root), and whiptail for the menu.
set -euo pipefail

usage() {
  cat <<'EOF'
rookery.sh: run rookparcel-nox as a systemd service

  rookery.sh                   the menu (whiptail)
  rookery.sh start|stop|restart|status|logs [N]|ports
  rookery.sh reload            reread the IP filter and reopen nox's log (SIGHUP)
  rookery.sh install           write the systemd unit and turn autostart on
  rookery.sh uninstall         remove the unit (downloads, settings and torrents stay)
  rookery.sh password          set the Web UI login
  rookery.sh mount-hook        for a mount script (as root): start nox if autostart is on
  rookery.sh _exec             what the systemd unit runs (not for humans)

Settings: ~/.config/rookery/rookery.conf of the account that owns this script.
EOF
}

# ---------- where things are ----------
SELF="$(readlink -f -- "${BASH_SOURCE[0]}")"
# The account nox runs as is the owner of this script, so `sudo rookery.sh` and the unit's
# `rookery.sh _exec` agree on it. Root is refused in cmd_install: a torrent client that
# takes paths from a Web UI should not run as root.
RUN_USER="$(stat -c %U -- "$SELF")"
RUN_HOME="$(getent passwd "$RUN_USER" | cut -d: -f6)"
CONF_DIR="$RUN_HOME/.config/rookery"
CONF="$CONF_DIR/rookery.conf"
# nox's config directory (webui.json: the login and the Web UI's preferences). Given to
# nox explicitly, so the service and `password` use the same one whatever the environment.
RP_CONFIG_DIR="$RUN_HOME/.config/rookparcel/nox"
UNIT="rookparcel.service"
UNIT_FILE="/etc/systemd/system/$UNIT"
TITLE="Rookery - Rookparcel controller"

# ---------- settings (rookery.conf, parsed, never sourced: root reads it too) ----------
APP="$RUN_HOME/Documents/Rookparcel"   # a folder of *.AppImage files, or the nox binary
WEBUI_ADDR="127.0.0.1"   # 127.0.0.1 = this computer only (use an SSH tunnel); 0.0.0.0 = all
WEBUI_PORT="8080"
WEBUI_HTTPS="yes"
TORRENT_PORT="6881"
DATA_MOUNT=""            # e.g. /mnt/raid: run only while this is mounted (empty: no mount)
DATA_DEVICE=""           # e.g. /dev/mapper/cryptdata: and only when mounted from this device
SAVE_DIR="$RUN_HOME/Downloads/Rookparcel"   # the default download folder
SAVE_ROOT="$SAVE_DIR"    # the Web UI may save, move and read only in here (and below)

load_conf() {
  [[ -r "$CONF" ]] || return 0
  local key val has_mount=0
  while IFS='=' read -r key val; do
    val="${val%$'\r'}"; val="${val%\"}"; val="${val#\"}"
    case "$key" in
      APP)          [[ "$val" == /* ]] && APP="${val%/}" ;;
      WEBUI_ADDR)   [[ "$val" =~ ^[0-9a-fA-F.:]+$ ]] && WEBUI_ADDR="$val" ;;
      WEBUI_PORT)   valid_port "$val" && WEBUI_PORT="$val" ;;
      TORRENT_PORT) valid_port "$val" && TORRENT_PORT="$val" ;;
      WEBUI_HTTPS)  [[ "$val" == yes || "$val" == no ]] && WEBUI_HTTPS="$val" ;;
      # a bad mount or device line stops everything: ignoring it would drop the protection
      DATA_MOUNT)   has_mount=1
                    [[ -z "$val" ]] || safe_abs "$val" || { echo "$CONF: DATA_MOUNT=$val is not an absolute path." >&2; exit 1; }
                    DATA_MOUNT="${val%/}" ;;
      DATA_DEVICE)  [[ -z "$val" ]] || safe_abs "$val" || { echo "$CONF: DATA_DEVICE=$val is not an absolute path." >&2; exit 1; }
                    DATA_DEVICE="$val" ;;
      SAVE_DIR)     SAVE_DIR="${val%/}" ;;    # checked below, once DATA_MOUNT is known
      SAVE_ROOT)    SAVE_ROOT="${val%/}" ;;
    esac
  done < <(grep -E '^[A-Z_]+=' "$CONF" || true)
  # A rookery.conf from before DATA_MOUNT existed belonged to a setup with a fixed RAID
  # mount. Guessing "no mount" would let the service start, and write, while the disk is
  # locked, so refuse until the file says which.
  if (( ! has_mount )); then
    echo "$CONF has no DATA_MOUNT line: add DATA_MOUNT=\"/your/mount\" (or DATA_MOUNT=\"\" for none)." >&2
    exit 1
  fi
  inside_data "$SAVE_DIR" || { echo "SAVE_DIR=$SAVE_DIR: must be inside DATA_MOUNT ($DATA_MOUNT), absolute, without '..'." >&2; exit 1; }
  { [[ -n "$DATA_MOUNT" && "$SAVE_ROOT" == "$DATA_MOUNT" ]] || inside_data "$SAVE_ROOT"; } \
    || { echo "SAVE_ROOT=$SAVE_ROOT: must be DATA_MOUNT or inside it, absolute, without '..'." >&2; exit 1; }
  return 0
}

save_conf() {
  as_user mkdir -p "$CONF_DIR"
  as_user tee "$CONF" >/dev/null <<EOF
# rookery.sh settings: change them in the menu or here, then restart the service
# (after DATA_MOUNT or DATA_DEVICE, run "rookery.sh install" again).
APP="$APP"
WEBUI_ADDR="$WEBUI_ADDR"
WEBUI_PORT="$WEBUI_PORT"
WEBUI_HTTPS="$WEBUI_HTTPS"
TORRENT_PORT="$TORRENT_PORT"
DATA_MOUNT="$DATA_MOUNT"
DATA_DEVICE="$DATA_DEVICE"
SAVE_DIR="$SAVE_DIR"
SAVE_ROOT="$SAVE_ROOT"
EOF
}

# an absolute path, not /, with no ".." part
safe_abs() { [[ "$1" == /?* && "/$1/" != */../* ]]; }
# a folder for downloads: strictly below DATA_MOUNT when there is one
inside_data() {
  safe_abs "$1" || return 1
  [[ -z "$DATA_MOUNT" || "$1" == "$DATA_MOUNT"/?* ]]
}
valid_port() { [[ "$1" =~ ^[0-9]+$ ]] && (( $1 >= 1024 && $1 <= 65535 )); }

# ---------- helpers ----------
as_user() {
  if [[ "$(id -un)" == "$RUN_USER" ]]; then "$@"; else sudo -u "$RUN_USER" -- "$@"; fi
}
as_root() {
  if [[ "$EUID" -eq 0 ]]; then "$@"; else sudo -- "$@"; fi
}
# The program to run: APP itself, or the newest *.AppImage in the folder APP.
app_path() {
  if [[ -f "$APP" ]]; then
    [[ -x "$APP" ]] && printf '%s\n' "$APP"
    return 0
  fi
  local f
  f="$(find "$APP" -maxdepth 1 -type f -name '*.AppImage' -printf '%f\n' 2>/dev/null | sort -V | tail -n1)"
  [[ -n "$f" ]] && printf '%s/%s\n' "$APP" "$f"
  return 0
}
# The program to start for APP: an AppImage unpacked into ~/.cache/rookery/<its name>/ (once
# per AppImage; older ones' folders are removed), anything else as it is.
#
# An AppImage started directly runs nox from a FUSE mount served by a second process.
# systemd stops a service by sending SIGTERM to all its processes at once, so the mount could
# go away while nox was still saving its state: nox then died of SIGBUS (seen on a server).
# KillMode=mixed avoids that but leaves a dead FUSE mount behind at every stop. Unpacked, nox
# runs from ordinary files as the only process (AppRun is the nox binary; its libraries are
# in usr/lib beside it).
unpacked() {
  local app="$1"
  [[ "$app" == *.AppImage ]] || { printf '%s\n' "$app"; return 0; }
  local cache="$RUN_HOME/.cache/rookery" name dir
  name="$(basename -- "$app" .AppImage)"; dir="$cache/$name"
  if [[ ! -x "$dir/squashfs-root/AppRun" || "$app" -nt "$dir/.unpacked" ]]; then
    rm -rf -- "$dir"; mkdir -p -- "$dir"
    (cd "$dir" && "$app" --appimage-extract >/dev/null) || return 1
    touch -- "$dir/.unpacked"
  fi
  find "$cache" -mindepth 1 -maxdepth 1 -type d ! -name "$name" -exec rm -rf -- {} + 2>/dev/null || true
  printf '%s\n' "$dir/squashfs-root/AppRun"
}
# The data disk is mounted (from DATA_DEVICE, when given); always true without DATA_MOUNT.
data_ok() {
  [[ -z "$DATA_MOUNT" ]] && return 0
  mountpoint -q "$DATA_MOUNT" || return 1
  [[ -z "$DATA_DEVICE" ]] && return 0
  # findmnt names a btrfs subvolume as DEVICE[/subvol]; keep the device
  local src; src="$(findmnt -rn -M "$DATA_MOUNT" -o SOURCE)"; src="${src%%\[*}"
  [[ "$(readlink -f -- "$src")" == "$(readlink -f -- "$DATA_DEVICE")" ]]
}
mount_unit() { systemd-escape --path --suffix=mount "$DATA_MOUNT"; }
installed()  { [[ -f "$UNIT_FILE" ]]; }
is_active()  { systemctl is-active --quiet "$UNIT"; }
is_enabled() { systemctl is-enabled --quiet "$UNIT" 2>/dev/null; }
scheme()     { [[ "$WEBUI_HTTPS" == yes ]] && echo https || echo http; }
webui_local() { [[ "$WEBUI_ADDR" == 127.* || "$WEBUI_ADDR" == ::1 ]]; }
# ADDR:PORT as nox's --webui takes it (an IPv6 address in brackets)
webui_hostport() {
  if [[ "$WEBUI_ADDR" == *:* ]]; then echo "[$WEBUI_ADDR]:$WEBUI_PORT"; else echo "$WEBUI_ADDR:$WEBUI_PORT"; fi
}
# The stored password hash's line, empty when none is stored (webui.json is one line of
# JSON written by nox; the hash looks like pbkdf2-sha256:ITERATIONS:SALT:HASH).
# (read as the service's account: the file is its own, mode 0600)
password_field() { as_user grep -o '"password":"pbkdf2-sha256:[^"]*"' "$RP_CONFIG_DIR/webui.json" 2>/dev/null || true; }
has_password() { [[ -n "$(password_field)" ]]; }
outbound_ip() { ip -4 route get 1.1.1.1 2>/dev/null | awk '{for(i=1;i<NF;i++) if($i=="src"){print $(i+1); exit}}'; }
is_private_ip() { [[ "$1" =~ ^(10\.|192\.168\.|172\.(1[6-9]|2[0-9]|3[01])\.|100\.(6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7])\.) ]]; }

# ---------- what systemd runs ----------
cmd_exec() {
  load_conf
  data_ok || { echo "Refusing to start: $DATA_MOUNT is not mounted${DATA_DEVICE:+ from $DATA_DEVICE}." >&2; exit 1; }
  local app; app="$(app_path)"
  [[ -n "$app" ]] || { echo "No nox found: APP=$APP is neither a program nor a folder with an *.AppImage" >&2; exit 1; }
  mkdir -p -- "$SAVE_DIR" "$SAVE_ROOT"
  # Not passed on purpose: --webui-pass. nox keeps the login in webui.json, and a password
  # on this command line would replace one changed in the Web UI at every start.
  local args=(run --save "$SAVE_DIR" --config-dir "$RP_CONFIG_DIR" --webui "$(webui_hostport)"
              --webui-save-root "$SAVE_ROOT" --port "$TORRENT_PORT")
  [[ "$SAVE_DIR" != "$SAVE_ROOT"/* ]] && args+=(--webui-save-root "$SAVE_DIR")
  [[ "$WEBUI_HTTPS" == yes ]] && args+=(--webui-https)
  echo "Starting $(basename -- "$app") ${args[*]}"
  app="$(unpacked "$app")" || { echo "Could not unpack $app" >&2; exit 1; }
  # exec: nox becomes the unit's main process, so systemd's SIGTERM and the readiness
  # notification (Type=notify) are its own
  exec "$app" "${args[@]}"
}

# ---------- service management ----------
write_unit() {
  local bind="" wanted="multi-user.target"
  if [[ -n "$DATA_MOUNT" ]]; then
    local mu; mu="$(mount_unit)"
    bind="After=$mu
# Runs only while $DATA_MOUNT is mounted, and stops before it is unmounted.
BindsTo=$mu
ConditionPathIsMountPoint=$DATA_MOUNT"
    wanted="$mu"
  fi
  as_root tee "$UNIT_FILE" >/dev/null <<EOF
# Written by $SELF: run "rookery.sh install" again instead of editing this.
[Unit]
Description=Rookparcel headless torrent client (Web UI)
Wants=network-online.target
After=network-online.target
$bind

[Service]
Type=notify
# nox itself (_exec execs it, an AppImage unpacked first)
NotifyAccess=main
ExecReload=/bin/kill -HUP \$MAINPID
User=$RUN_USER
ExecStart="$SELF" _exec
Restart=on-failure
RestartSec=10
# saving resume data and removing the router's port mappings takes a moment
TimeoutStopSec=60
StandardInput=null

[Install]
WantedBy=$wanted
EOF
  as_root systemctl daemon-reload
}

cmd_install() {
  [[ "$RUN_USER" != root ]] || { echo "$SELF is owned by root, so nox would run as root. chown it to the account that should run nox." >&2; return 1; }
  load_conf; [[ -f "$CONF" ]] || save_conf
  write_unit
  as_root systemctl enable "$UNIT" >/dev/null 2>&1
  echo "Installed $UNIT_FILE; autostart is ON${DATA_MOUNT:+ (when $DATA_MOUNT is mounted)}."
}
cmd_uninstall() {
  as_root systemctl disable --now "$UNIT" 2>/dev/null || true
  as_root rm -f -- "$UNIT_FILE"
  as_root systemctl daemon-reload
  echo "Removed $UNIT (downloads, settings and torrent state were kept)."
}
need_installed() { installed || { echo "Service not installed yet; run: $SELF install" >&2; return 1; }; }
cmd_start() {
  need_installed
  data_ok || { echo "$DATA_MOUNT is not mounted${DATA_DEVICE:+ from $DATA_DEVICE}: mount it first." >&2; return 1; }
  ports_busy && return 1
  as_root systemctl start "$UNIT" && echo "Started." && warn_running
}
cmd_stop()    { need_installed; as_root systemctl stop "$UNIT"; echo "Stopped."; }
cmd_restart() { need_installed; as_root systemctl restart "$UNIT"; echo "Restarted."; }
cmd_reload()  { need_installed; as_root systemctl reload "$UNIT"; echo "Reloaded."; }
# The journal of a system unit needs the adm or systemd-journal group, or root; without
# them journalctl prints no lines and still succeeds, so check the groups first.
cmd_logs() {
  local n="${1:-200}"
  [[ "$n" =~ ^[0-9]+$ ]] || n=200
  if [[ "$EUID" -eq 0 ]] || id -nG | grep -qwE 'adm|systemd-journal'; then
    journalctl -u "$UNIT" -n "$n" --no-pager -o short-iso
  else
    as_root journalctl -u "$UNIT" -n "$n" --no-pager -o short-iso
  fi
}

# Something other than our service already listens on one of the ports.
ports_busy() {
  is_active && return 1
  local p busy=0
  for p in "$WEBUI_PORT" "$TORRENT_PORT"; do
    if ss -Htuln "sport = :$p" | grep -q .; then echo "Port $p is already in use by something else." >&2; busy=1; fi
  done
  (( busy ))
}

cmd_status() {
  load_conf
  local app; app="$(app_path)"
  echo "Program      : ${app:-NOT FOUND (APP=$APP)}"
  if [[ -n "$DATA_MOUNT" ]]; then
    echo "Data mount   : $(data_ok && echo "mounted at $DATA_MOUNT" || echo "NOT mounted at $DATA_MOUNT${DATA_DEVICE:+ from $DATA_DEVICE}")"
  fi
  echo "Service      : $(if installed; then systemctl is-active "$UNIT" 2>/dev/null || true; else echo 'not installed'; fi)"
  echo "Autostart    : $(is_enabled && echo "ON${DATA_MOUNT:+ (starts when $DATA_MOUNT is mounted)}" || echo OFF)"
  echo "Downloads    : $SAVE_DIR"
  echo "Web UI paths : anywhere under $SAVE_ROOT"
  echo "Web UI       : $(scheme)://$(webui_hostport)/  ($(webui_local && echo 'this computer only' || echo 'remote access'))"
  echo "Web UI login : $(has_password && echo 'password set' || echo 'NOT SET - a temporary password is printed in the logs at each start')"
  echo "Torrent port : $TORRENT_PORT (TCP+UDP)"
}

cmd_ports() {
  load_conf
  local ip; ip="$(outbound_ip)"
  cat <<EOF
Ports to forward / open to this machine${ip:+ ($ip)}:

  $TORRENT_PORT/TCP   BitTorrent peer connections (incoming)
  $TORRENT_PORT/UDP   BitTorrent uTP + DHT
EOF
  if webui_local; then
    cat <<EOF

  The Web UI is for this computer only ($(webui_hostport)): don't forward $WEBUI_PORT.
  Reach it from elsewhere with an SSH tunnel:
      ssh -L $WEBUI_PORT:127.0.0.1:$WEBUI_PORT $RUN_USER@${ip:-<this-host>}
  then open $(scheme)://localhost:$WEBUI_PORT/
EOF
  else
    cat <<EOF
  $WEBUI_PORT/TCP   Web UI + qBittorrent-compatible WebAPI (remote control)

  Open:  $(scheme)://${ip:-<this-host>}:$WEBUI_PORT/   (or your public IP / DNS name)
EOF
    if [[ "$WEBUI_HTTPS" == yes ]]; then
      echo "  HTTPS uses a self-signed certificate; check its SHA-256 fingerprint in the logs."
    else
      echo "  WARNING: HTTP only - your login crosses the internet unencrypted. Turn HTTPS on."
    fi
    has_password || echo "  WARNING: no Web UI password set yet - set one before exposing the port."
  fi
  echo
  if [[ -n "$ip" ]] && is_private_ip "$ip"; then
    echo "  This host is behind NAT: forward these on the router to $ip."
  elif [[ -n "$ip" ]]; then
    echo "  $ip is a public address: no router forwarding needed, just allow these"
    echo "  ports in the provider's firewall / any host firewall."
  fi
}

# Loud notice that the client is now running (after start and from mount-hook).
warn_running() {
  load_conf
  local ip; ip="$(outbound_ip)"
  cat <<EOF

  ############################################################
  #  WARNING: Rookparcel torrent client is now RUNNING        #
  ############################################################
     It is downloading/seeding into: $SAVE_DIR
     Web UI : $(scheme)://$(webui_local && webui_hostport || echo "${ip:-$WEBUI_ADDR}:$WEBUI_PORT")/
     Ports  : $TORRENT_PORT TCP+UDP (torrents)$(webui_local || echo ", $WEBUI_PORT TCP (Web UI)")
     Stop   : $SELF stop   (or the menu: $SELF)
EOF
  has_password || echo "     NOTE: no Web UI password set; the temporary one is in: $SELF logs"
  echo
}

# For a script that unlocks and mounts DATA_MOUNT (run as root): start nox if autostart is
# on, print the notice and tell everyone logged in. Exits 1 when it should run but does not.
cmd_mount_hook() {
  load_conf
  if ! installed; then echo "Rookparcel: service not installed ($SELF install); not started."; return 0; fi
  if ! is_enabled; then echo "Rookparcel: autostart is OFF; not started."; return 0; fi
  as_root systemctl start "$UNIT" || { echo "Rookparcel: failed to start; see: $SELF logs" >&2; return 1; }
  is_active || { echo "Rookparcel: service did not stay up; see: $SELF logs" >&2; return 1; }
  warn_running
  if command -v wall >/dev/null; then
    echo "Rookparcel torrent client started. Web UI port $WEBUI_PORT, torrent port $TORRENT_PORT." | wall 2>/dev/null || true
  fi
}

# Sets the Web UI login. nox has no command that only stores a login, so this runs it for two
# seconds with the password, which it stores as a salted PBKDF2 hash in webui.json:
#  - the service is stopped first (it rewrites webui.json while it runs) and started again;
#  - the run gets an empty scratch state directory, so no torrent is loaded or touched, and
#    the real config directory, whose labels and preferences are kept;
#  - its Web UI listens on 127.0.0.1 only;
#  - nox 1.3.9 and later get the password through --webui-pass-file, a file only this account
#    can read, deleted afterwards. Older ones get --webui-pass, where other accounts on this
#    computer could see it in the process list for those two seconds.
# Later starts run without a password option, so a password changed in the Web UI stays.
# (Another way, with nox stopped: type the password as "password" into webui.json; nox 1.3.9
# and later store it as its hash at the next start.)
cmd_password() {
  local user="${1:-}" pass="${2:-}"
  load_conf
  local app; app="$(app_path)"
  [[ -n "$app" ]] || { echo "No nox found (APP=$APP)" >&2; return 1; }
  if [[ -z "$user" ]]; then read -r -p 'Web UI user [admin]: ' user; user="${user:-admin}"; fi
  if [[ -z "$pass" ]]; then
    local p2
    read -r -s -p 'New password: ' pass; echo
    read -r -s -p 'Repeat: ' p2; echo
    [[ "$pass" == "$p2" ]] || { echo "Passwords differ." >&2; return 1; }
  fi
  (( ${#pass} >= 10 )) || { echo "Use at least 10 characters." >&2; return 1; }
  local was_active=0 ok=0
  if installed && is_active; then was_active=1; echo "Stopping the service to change the login..."; as_root systemctl stop "$UNIT"; fi
  # (in a function called with ||, so a failure on the way still starts the service again;
  # unpacked only now: a newer AppImage replaces the folder the running service used)
  _password_run "$app" "$user" "$pass" && ok=1 || ok=0
  unset pass
  if (( ok )); then echo "Web UI login saved (user: $user)."; else echo "Failed to save the login." >&2; fi
  if (( was_active )); then as_root systemctl start "$UNIT"; echo "Service started again."; fi
  (( ok ))
}

# cmd_password's run of nox with the new login, the service stopped; succeeds when a new hash
# was stored. The scratch folder goes whatever happens.
_password_run() {
  local app="$1" user="$2" pass="$3" before scratch rc=1
  app="$(as_user "$SELF" _unpacked "$app")" || { echo "Could not unpack $app" >&2; return 1; }
  before="$(password_field)"
  scratch="$(as_user mktemp -d)" || return 1
  local pass_opt=(--webui-pass "$pass")
  if as_user "$app" --help 2>/dev/null | grep -q -- '--webui-pass-file'; then
    # printf is bash's own, so the password is in no process's arguments
    printf '%s' "$pass" | as_user sh -c 'umask 077 && cat > "$1"' sh "$scratch/pass"
    pass_opt=(--webui-pass-file "$scratch/pass")
  fi
  # in the scratch folder as the service's account (it may be closed to the caller)
  if as_user sh -c 'cd "$1" && shift && exec "$@"' sh "$scratch" "$app" run --webui-user "$user" "${pass_opt[@]}" \
        --state-dir "$scratch/state" --config-dir "$RP_CONFIG_DIR" \
        --webui "127.0.0.1:$WEBUI_PORT" --port "$TORRENT_PORT" --save "$scratch" \
        --seconds 2 --no-update-check </dev/null >/dev/null 2>&1; then
    # a new hash (a new salt every time, even for the same password) means it was stored
    local after; after="$(password_field)"
    [[ -n "$after" && "$after" != "$before" ]] && rc=0
  fi
  as_user rm -rf -- "$scratch"
  return "$rc"
}

# ---------- menu ----------
wt() { whiptail --title "$TITLE" "$@" 3>&1 1>&2 2>&3; }
msg() { whiptail --title "$TITLE" --scrolltext --msgbox "$1" "${2:-22}" 78; }
run_show() { local out; out="$("$@" 2>&1)" || true; msg "$out"; }

tui_settings() {
  while true; do
    load_conf
    local c where="${DATA_MOUNT:-/}"
    c="$(wt --menu "Settings (restart the service to apply)" 19 76 7 \
      1 "Web UI access   : $(webui_local && echo 'this computer only (SSH tunnel)' || echo 'remote (all interfaces)')" \
      2 "Web UI port     : $WEBUI_PORT" \
      3 "Web UI HTTPS    : $WEBUI_HTTPS" \
      4 "Torrent port    : $TORRENT_PORT" \
      5 "Download folder : $SAVE_DIR" \
      6 "Web UI may use  : $SAVE_ROOT (and below)" \
      7 "Back")" || return 0
    local v
    case "$c" in
      1) if wt --yesno "Allow remote access to the Web UI (listen on all interfaces)?\n\nNo = this computer only; use an SSH tunnel to reach it." 11 70; then WEBUI_ADDR=0.0.0.0; else WEBUI_ADDR=127.0.0.1; fi ;;
      2) v="$(wt --inputbox "Web UI port (1024-65535)" 9 50 "$WEBUI_PORT")" && { valid_port "$v" && WEBUI_PORT="$v" || msg "Invalid port." 8; } ;;
      3) if wt --yesno "Serve the Web UI over HTTPS (self-signed certificate)?\n\nStrongly recommended for remote access." 10 64; then WEBUI_HTTPS=yes; else WEBUI_HTTPS=no; fi ;;
      4) v="$(wt --inputbox "Torrent listen port, TCP+UDP (1024-65535)" 9 50 "$TORRENT_PORT")" && { valid_port "$v" && TORRENT_PORT="$v" || msg "Invalid port." 8; } ;;
      5) v="$(wt --inputbox "Default download folder (under $where)\nOther folders can be picked per torrent in the Web UI." 10 70 "$SAVE_DIR")" && { inside_data "${v%/}" && SAVE_DIR="${v%/}" || msg "Must be an absolute folder under $where." 8; } ;;
      6) v="$(wt --inputbox "Folder the Web UI may save, move and read in (and below).${DATA_MOUNT:+\n$DATA_MOUNT = the whole disk.}" 10 70 "$SAVE_ROOT")" && { { [[ -n "$DATA_MOUNT" && "${v%/}" == "$DATA_MOUNT" ]] || inside_data "${v%/}"; } && SAVE_ROOT="${v%/}" || msg "Must be an absolute folder under $where." 8; } ;;
      *) return 0 ;;
    esac
    save_conf
  done
}

tui_password() {
  local user pass p2
  user="$(wt --inputbox "Web UI user name" 9 50 admin)" || return 0
  pass="$(wt --passwordbox "New Web UI password (at least 10 characters)" 9 50)" || return 0
  p2="$(wt --passwordbox "Repeat password" 9 50)" || return 0
  [[ "$pass" == "$p2" ]] || { msg "Passwords differ." 8; return 0; }
  run_show cmd_password "$user" "$pass"
}

tui() {
  command -v whiptail >/dev/null || { echo "whiptail is missing (apt install whiptail); use the commands instead: $SELF help" >&2; exit 1; }
  [[ "$EUID" -eq 0 ]] || sudo -v || true   # cache sudo so menu actions don't prompt inside dialogs
  installed || { wt --yesno "The systemd service is not installed yet.\n\nInstall it now and turn autostart on (sudo)?" 11 70 && run_show cmd_install; }
  while true; do
    load_conf
    local state c disk=""
    state="$(if installed; then systemctl is-active "$UNIT" 2>/dev/null || true; else echo 'not installed'; fi)"
    [[ -n "$DATA_MOUNT" ]] && disk=" | disk: $(data_ok && echo mounted || echo 'NOT mounted')"
    c="$(wt --menu "Rookparcel: $state$disk | autostart: $(is_enabled && echo on || echo off)" 20 76 11 \
      1 "Status" \
      2 "Start" \
      3 "Stop" \
      4 "Restart" \
      5 "Logs" \
      6 "Ports to forward" \
      7 "Settings (ports, remote access, HTTPS, folders)" \
      8 "Set Web UI password" \
      9 "Autostart: $(is_enabled && echo 'ON -> turn off' || echo 'OFF -> turn on')" \
      I "Install / update the systemd service" \
      Q "Quit")" || break
    case "$c" in
      1) run_show cmd_status ;;
      2) run_show cmd_start ;;
      3) run_show cmd_stop ;;
      4) run_show cmd_restart ;;
      5) run_show cmd_logs 300 ;;
      6) run_show cmd_ports ;;
      7) tui_settings ;;
      8) tui_password ;;
      9) if is_enabled; then run_show as_root systemctl disable "$UNIT"
         elif installed; then run_show as_root systemctl enable "$UNIT"
         else msg "The service is not installed yet: choose Install first." 8; fi ;;
      I) run_show cmd_install ;;
      *) break ;;
    esac
  done
  clear
}

case "${1:-}" in
  "")        tui ;;
  _exec)     cmd_exec ;;
  _unpacked) unpacked "$2" ;;   # for cmd_password, as the service's account
  install)   cmd_install ;;
  uninstall) cmd_uninstall ;;
  start)     load_conf; cmd_start ;;
  stop)      cmd_stop ;;
  restart)   cmd_restart ;;
  reload)    cmd_reload ;;
  status)    cmd_status ;;
  logs)      cmd_logs "${2:-200}" ;;
  ports)     cmd_ports ;;
  password)  cmd_password ;;
  mount-hook|raid-hook) cmd_mount_hook ;;   # raid-hook: the older name
  -h|--help|help) usage ;;
  *) echo "Unknown command: $1 (try: $SELF help)" >&2; exit 2 ;;
esac

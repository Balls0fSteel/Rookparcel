#!/usr/bin/env bash
# Run in a disposable Ubuntu desktop VM after sideloading our snap.
set -euo pipefail
export GTK_A11Y=none GSK_RENDERER=cairo GDK_BACKEND=x11 PULSE_SERVER=unix:/nonexistent
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export DBUS_SESSION_BUS_ADDRESS="${DBUS_SESSION_BUS_ADDRESS:-unix:path=$XDG_RUNTIME_DIR/bus}"
snap run rookparcel --version
desktop=/var/lib/snapd/desktop/applications/rookparcel_rookparcel.desktop
desktop-file-validate "$desktop"
grep -q '^Exec=/snap/bin/rookparcel %U$' "$desktop"
grep -q 'application/x-bittorrent;x-scheme-handler/magnet;' "$desktop"

# A unique synthetic profile. Let snapd remove it when the test snap is purged.
export profile="snapcheck$$"
cfg="$HOME/snap/rookparcel/current/.config/rookparcel/profiles/$profile/gtk"
mkdir -p "$(dirname "$(dirname "$cfg")")"
mkdir "$(dirname "$cfg")" "$cfg"
cat >"$cfg/rookparcel.ini" <<'EOF'
ui.setup_guide_seen=true
ui.whats_new_seen=99.0.0
lt.enable_dht=false
lt.enable_lsd=false
lt.enable_natpmp=false
lt.enable_upnp=false
lt.listen_interfaces=127.0.0.1:53651
update.check=false
EOF
shots=$(mktemp -d "$HOME/rookparcel-snap-test.XXXXXXXX")
trap 'rm -rf -- "$shots"' EXIT
export ROOKPARCEL_SNAPSHOTS="$shots"
# Use the existing session bus. snapd needs it to create the process scope.
timeout -k 5s 60s xvfb-run -a bash -eu <<'EOF'
cd "$ROOKPARCEL_SNAPSHOTS"
wait_for() {
    for _ in {1..30}; do
        kill -0 "$pid"
        if grep -Fq "$1" windows.txt 2>/dev/null; then return; fi
        sleep .5
    done
    echo "Missing from the GTK window: $1" >&2
    exit 1
}
for pass in first restart; do
    rm -f windows.txt
    snap run rookparcel --profile "$profile" &
    pid=$!
    trap 'kill -TERM "$pid" 2>/dev/null || true' EXIT
    wait_for "[$profile]"
    if [ "$pass" = first ]; then
        timeout 10s snap run rookparcel --profile "$profile" \
            'magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=SnapTest'
    fi
    wait_for SnapTest
    kill -TERM "$pid"
    wait "$pid"
    trap - EXIT
    echo "$pass: named profile contains SnapTest"
done
EOF

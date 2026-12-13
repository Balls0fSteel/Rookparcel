#!/usr/bin/env bash
# Run as an ordinary user in a disposable Ubuntu VM just after sideloading nox.
# Exercises crash recovery by killing only this fresh test service.
# Leaves the test library in the snap so a refresh or revert can be checked.
set -euo pipefail
export LC_ALL=C
umask 077
service=rookparcel-nox.daemon
unit=snap.$service.service
common=/var/snap/rookparcel-nox/common
base=http://127.0.0.1:8080
trap 'echo "nox smoke test failed at line $LINENO" >&2' ERR

# Never change a configured service, existing library or occupied listener.
[[ $EUID != 0 ]]
snap services "$service" | grep -Eq '^rookparcel-nox\.daemon +disabled +inactive '
for dir in "$common/state" "$common/downloads"; do
    [[ $(stat -c '%U:%a' "$dir") == _daemon_:700 ]]
    entry=$(sudo find "$dir" -mindepth 1 -print -quit)
    [[ -z $entry ]]
done
listeners=$(ss -H -ltnu 'sport = :8080 or sport = :53658 or sport = :53659 or sport = :53660')
[[ -z $listeners ]]
snap run rookparcel-nox --version
work=$(mktemp -d "$HOME/snap/rookparcel-nox/common/check.XXXXXXXX")
seed=
cleanup() {
    if [[ -n $seed ]]; then
        kill -TERM "$seed" 2>/dev/null || true
        wait "$seed" || true
    fi
    rm -rf -- "$work"
    sudo snap stop --disable "$service"
}
trap cleanup EXIT

# Disable discovery and port mapping before either engine starts.
fixture() {
    jq -nc --arg addr "127.0.0.1:$1" '{options:{
        "lt.enable_upnp":"false","lt.enable_natpmp":"false","lt.enable_dht":"false",
        "lt.enable_lsd":"false","lt.listen_interfaces":$addr
    }}'
}
fixture 53659 | sudo -u _daemon_ sh -C -c 'umask 077; cat >"$1/webui.json"' sh "$common/state"
sudo snap start --enable "$service"
wait_for() {
    for _ in {1..100}; do
        if "$@"; then return 0; fi
        sleep .2
    done
    echo "Timed out waiting for $1" >&2
    return 1
}
ready() {
    curl -q --noproxy '*' -fs --max-time 1 -o /dev/null "$base/" &&
        [[ $(ss -H -ltn 'sport = :8080' | awk '{print $4}') == 127.0.0.1:8080 ]]
}
api() {
    local path=$1
    shift
    curl -q --noproxy '*' -sS --max-time 10 -b "$work/cookies" "$@" "$base/api/v2/$path"
}
login() {
    local reply
    reply=$(printf '%s' "$1" | api auth/login -f -c "$work/cookies" -d username=admin --data-urlencode password@-)
    [[ $reply == Ok. ]]
}
wait_for ready
pid=$(systemctl show "$unit" -p MainPID --value)
[[ $(stat -c %U "/proc/$pid") == _daemon_ ]]
grep -q '^NoNewPrivs:[[:space:]]*1$' "/proc/$pid/status"
sudo grep -q '^snap\.rookparcel-nox\.daemon (enforce)' "/proc/$pid/attr/current"
[[ $(api torrents/info -o /dev/null -w '%{http_code}') == 403 ]]
# Keep the temporary login, new random password and session out of argv and output.
initial=$(sudo snap logs -n=100 "$service" | sed -n 's/.*temporary password for this run: \([^ ]*\).*/\1/p' | tail -1)
[[ -n $initial ]]
login "$initial"
password=$(openssl rand -hex 24)
printf '%s\n' "$initial" "$password" | jq -Rsc 'split("\n") | {web_ui_current_password:.[0],web_ui_password:.[1]}' |
    api app/setPreferences -f --data-urlencode json@- -o /dev/null
login "$password"
[[ $(api app/defaultSavePath -f) == "$common/downloads" ]]
echo "Strict confinement, unprivileged daemon, loopback Web UI and password change passed"

# The same snap's CLI creates a private torrent and seeds it over loopback.
fixture 53658 >"$work/webui.json"
head -c 262144 /dev/urandom >"$work/sample.bin"
snap run rookparcel-nox create "$work/sample.bin" --private --v1 -o "$work/sample.torrent"
snap run rookparcel-nox run --webui 127.0.0.1:53660 --state-dir "$work" --save "$work" \
    "$work/sample.torrent" >"$work/seed.log" 2>&1 &
seed=$!
seed_ready() {
    kill -0 "$seed" && grep -q 'listening on 127.0.0.1:53658 (Tcp)' "$work/seed.log"
}
wait_for seed_ready
[[ $(api torrents/add -F "torrents=@$work/sample.torrent" -F "savepath=$common/state" \
    -o /dev/null -w '%{http_code}') == 400 ]]
[[ $(api torrents/add -f -F "torrents=@$work/sample.torrent" -F paused=false) == Ok. ]]
listed() {
    api torrents/info -f | jq -e 'length == 1 and .[0].name == "sample.bin"' >/dev/null
}
wait_for listed
hash=$(api torrents/info -f | jq -er '.[0].hash')
api torrents/addPeers -f -d "hashes=$hash&peers=127.0.0.1:53658" -o /dev/null
complete() {
    api torrents/info -f | jq -e --arg hash "$hash" 'length == 1 and .[0].hash == $hash and .[0].progress == 1' >/dev/null
}
wait_for complete
sudo cmp "$work/sample.bin" "$common/downloads/sample.bin"
echo "Save root and 256 KiB local transfer passed"

kill -TERM "$seed"
wait "$seed"
seed=
check_resume() {
    wait_for ready
    login "$password"
    wait_for complete
    sudo cmp "$work/sample.bin" "$common/downloads/sample.bin"
}
sudo snap restart "$service"
check_resume
echo "Login, torrent and contents survived restart"

before=$(systemctl show "$unit" -p MainPID --value)
restarted() {
    local current
    current=$(systemctl show "$unit" -p MainPID --value)
    [[ $current -gt 0 && $current != "$before" ]]
}
sudo systemctl kill --signal=KILL --kill-whom=main "$unit"
wait_for restarted
check_resume
echo "Automatic recovery passed"

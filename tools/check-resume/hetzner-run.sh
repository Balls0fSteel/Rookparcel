#!/bin/bash
# D83 on a rented Linux server (tools/check-resume/launch-hetzner.ps1 copies it there): builds
# rookparcel-nox from /root/src.tar, runs check_resume.py's cases, reboots in the middle of a
# check, and after the boot finishes that case and calls bench-finish (upload, self-delete).
#
#     hetzner-run.sh            # build, prepare, stop, quit, kill, tamper, then the reboot
#     hetzner-run.sh after      # run by check-resume-after.service once the system is back
set -u
W=/root/cr
T=/root/check-resume
OUT=/home/bench/bench
NOX=/root/src/target/release/rookparcel-nox
GB=${CR_GB:-24}
RATE=${CR_RATE:-100}
AFTER=${CR_AFTER:-80}
mkdir -p "$OUT"
exec >>"$OUT/run.log" 2>&1
collect() {
    cat "$W"/result-*.json > "$OUT/results.jsonl" 2>/dev/null
    tail -n 200 "$W"/nox-*.log > "$OUT/machine.txt" 2>/dev/null
}

if [ "${1:-all}" = all ]; then
    echo "== $(date -Is) build"
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -q && apt-get install -y -q build-essential pkg-config libssl-dev python3 curl
    [ -x ~/.cargo/bin/cargo ] || curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    . ~/.cargo/env
    mkdir -p /root/src && tar -xf /root/src.tar -C /root/src
    (cd /root/src && nice -n 19 cargo build -q --release --locked -p rookparcel-nox) || { echo BUILD FAILED; collect; /usr/local/sbin/bench-finish build-failed; exit 1; }
    "$NOX" --version
    nproc; free -m; df -h /
    echo "== $(date -Is) prepare ${GB} GB"
    python3 "$T/check_resume.py" prepare "$W" --gb "$GB" --files 7 --nox "$NOX" || { collect; /usr/local/sbin/bench-finish prepare-failed; exit 1; }
    for c in stop quit kill tamper; do
        echo "== $(date -Is) case $c"
        sync; echo 3 > /proc/sys/vm/drop_caches
        python3 "$T/check_resume.py" case "$W" "$c" --nox "$NOX" --rate "$RATE" --after "$AFTER"
        echo "case $c exit $?"
    done
    collect
    echo "== $(date -Is) reboot"
    cat > /etc/systemd/system/check-resume-after.service <<EOF
[Unit]
Description=D83 reboot test, after the boot
After=network-online.target rookparcel-check-test.service
[Service]
Type=oneshot
ExecStart=/bin/bash $T/hetzner-run.sh after
[Install]
WantedBy=multi-user.target
EOF
    systemctl daemon-reload
    systemctl enable check-resume-after.service
    python3 "$T/check_resume.py" reboot-before "$W" --nox "$NOX" --rate "$RATE" --after "$AFTER"
    echo "reboot-before exit $? (no reboot happened if this is the last line)"
    collect
    /usr/local/sbin/bench-finish done
else
    echo "== $(date -Is) after the reboot"
    systemctl disable check-resume-after.service
    python3 "$T/check_resume.py" reboot-after "$W" --nox "$NOX"
    echo "reboot-after exit $?"
    collect
    /usr/local/sbin/bench-finish done
fi

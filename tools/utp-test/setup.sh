#!/bin/bash
# Prepares a rented Ubuntu server for utp_test.py (run as root by launch-hetzner.ps1):
# qBittorrent (libtorrent) and Transmission (libutp) as references, tmpfs folders for the payload
# and the download, and on the seeder (`setup.sh build`) Rust and rookparcel-nox from
# /root/src.tar.
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -y -q python3 qbittorrent-nox transmission-daemon iproute2 curl build-essential pkg-config \
    libssl-dev >/root/apt.log 2>&1
systemctl disable --now transmission-daemon || true
# Ubuntu's AppArmor profile keeps transmission-daemon inside its service user's folders
mkdir -p /etc/apparmor.d/disable
for f in /etc/apparmor.d/*transmission*; do
    [ -f "$f" ] || continue
    ln -sf "$f" /etc/apparmor.d/disable/
    apparmor_parser -R "$f" 2>/dev/null || true
done
mkdir -p /srv/pay /srv/leech /root/ut
mountpoint -q /srv/pay || mount -t tmpfs -o size=5G tmpfs /srv/pay
mountpoint -q /srv/leech || mount -t tmpfs -o size=5G tmpfs /srv/leech
qbittorrent-nox --version || true
transmission-daemon --version 2>&1 | head -1 || true
dpkg -l | awk '/libtorrent-rasterbar|libutp|transmission-daemon|qbittorrent-nox/ {print $2, $3}'
if [ "${1:-}" = build ]; then
    [ -x ~/.cargo/bin/cargo ] || curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/root/rustup.log 2>&1
    . ~/.cargo/env
    rm -rf /root/src && mkdir -p /root/src && tar -xf /root/src.tar -C /root/src
    cd /root/src && nice -n 19 cargo build -q --release --locked -p rookparcel-nox
    /root/src/target/release/rookparcel-nox --version
fi
echo SETUP DONE

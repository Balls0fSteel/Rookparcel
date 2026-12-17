#!/bin/sh
# Starts a built rookparcel-nox-static in other Linux distributions' containers (README.md here):
#   packaging/nox-static/test.sh rookparcel-nox-static-VERSION-linux-ARCH.tar.gz
# In busybox (no C library at all) it must print its version. In Alpine, Debian, Fedora,
# openSUSE and (on x86_64) Arch it must also reach the website over HTTPS: `run` asks for
# update.txt about ten seconds after the start and prints "! Update check failed: ..." only
# when that fails (other "!" lines, such as LSD's in a container without multicast, do not count). With an empty trust store (SSL_CERT_FILE=/dev/null) the same check must fail, which
# shows that the check ran and that verification uses the system's certificates.
# CONTAINER=podman to use Podman instead of Docker; PLATFORM=linux/amd64 (say) runs another
# architecture's archive under emulation. Needs the network.
set -eu
tarball=${1:?usage: test.sh rookparcel-nox-static-VERSION-linux-ARCH.tar.gz}
engine=${CONTAINER:-docker}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -xzf "$tarball" -C "$work"
dir=$(find "$work" -mindepth 1 -maxdepth 1 -type d | head -n 1)
[ -x "$dir/rookparcel-nox" ] || { echo "test.sh: no rookparcel-nox in $tarball" >&2; exit 1; }

run() { # IMAGE SETUP SCRIPT
  # shellcheck disable=SC2086 # no platform option, or the option and its value
  "$engine" run --rm ${PLATFORM:+--platform "$PLATFORM"} -v "$dir:/rp:ro" "$1" sh -c "$2 $3"
}

echo "== busybox"
run busybox:stable "" "/rp/rookparcel-nox --version"

# the update check: 25 s of `run` without state
check='cd /tmp && /rp/rookparcel-nox run --no-state --seconds 25 >out.txt 2>err.txt; cat err.txt;
  if grep -q "^! Update check failed" err.txt; then echo "HTTPS FAILED"; exit 1; fi; echo "HTTPS ok"'
fail='cd /tmp && SSL_CERT_FILE=/dev/null SSL_CERT_DIR=/nonexistent /rp/rookparcel-nox run --no-state --seconds 25 >out.txt 2>err.txt;
  if grep -q "^! Update check failed" err.txt; then echo "empty trust store refused, as it should"; else echo "EMPTY TRUST STORE ACCEPTED"; exit 1; fi'

images="alpine:latest debian:stable-slim fedora:latest opensuse/tumbleweed:latest"
# Arch publishes x86_64 images only
case "$tarball" in *-x86_64.tar.gz) images="$images archlinux:latest" ;; esac
for image in $images; do
  case "$image" in
    debian*) setup="export DEBIAN_FRONTEND=noninteractive; apt-get update -qq >/dev/null && apt-get install -y -qq ca-certificates >/dev/null &&" ;;
    *) setup="" ;;
  esac
  echo "== $image"
  run "$image" "$setup" "/rp/rookparcel-nox --version && $check"
done
echo "== alpine, empty trust store"
run alpine:latest "" "$fail"
echo "all passed"

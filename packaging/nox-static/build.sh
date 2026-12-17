#!/bin/sh
# Builds rookparcel-nox-static: rookparcel-nox as one static executable for this machine's Linux
# architecture (x86_64 or aarch64), with musl and OpenSSL 3 linked in, so it needs no shared
# library and runs on any Linux of that architecture (README.md here). Run from the repository
# root, on Linux with Docker or Podman:
#   VERSION=1.3.43 packaging/nox-static/build.sh
# It builds in an Alpine container (rust:1-alpine; IMAGE= picks another, CONTAINER=podman the
# engine) into target/nox-static and leaves rookparcel-nox-static-VERSION-linux-ARCH.tar.gz in
# the current folder. Inside Alpine itself (/etc/alpine-release) it builds directly.
set -eu
: "${VERSION:?}"
arch=$(uname -m)
case "$arch" in
  x86_64|aarch64) ;;
  arm64) arch=aarch64 ;;
  *) echo "build.sh: $arch is not built (x86_64 and aarch64 only)" >&2; exit 1 ;;
esac
target=target/nox-static

if [ -f /etc/alpine-release ]; then
  apk add --no-cache musl-dev openssl-dev openssl-libs-static binutils >/dev/null
  echo "Alpine $(cat /etc/alpine-release), $(rustc --version), $(apk list -I musl openssl-libs-static 2>/dev/null | cut -d ' ' -f 1 | tr '\n' ' ')"
  # musl targets link statically by default (crt-static); with only libssl.a and libcrypto.a
  # in reach the linker takes those
  CARGO_TARGET_DIR=$target cargo build --release --locked -p rookparcel-nox
  bin=$target/release/rookparcel-nox
  # the point of this build: no interpreter and no shared library
  if readelf -l "$bin" | grep -q INTERP || readelf -d "$bin" | grep -q NEEDED; then
    readelf -l -d "$bin" >&2
    echo "build.sh: $bin is not static" >&2
    exit 1
  fi
  "$bin" --version
  exit 0
fi

engine=${CONTAINER:-docker}
image=${IMAGE:-rust:1-alpine}
# the container runs as root (apk); its files are handed back to the caller afterwards. Under
# rootless Podman the container's root already is the caller
owner="$(id -u):$(id -g)"
[ "$engine" = podman ] && [ "$(id -u)" != 0 ] && owner=0:0
"$engine" run --rm -v "$PWD:/src" -w /src -e VERSION="$VERSION" "$image" \
  sh -c "sh packaging/nox-static/build.sh; s=\$?; chown -R $owner $target; exit \$s"

name="rookparcel-nox-static-$VERSION-linux-$arch"
rm -rf "$name"
mkdir -p "$name/licenses" "$name/systemd"
install -m 755 "$target/release/rookparcel-nox" "$name/"
install -m 644 LICENSE.md THIRD-PARTY-NOTICES.md packaging/nox-static/README.md "$name/"
install -m 644 packaging/nox-static/licenses/* "$name/licenses/"
cp -r contrib/systemd/system contrib/systemd/user "$name/systemd/"
tar -czf "$name.tar.gz" --owner=0 --group=0 "$name"
rm -rf "$name"
echo "built $name.tar.gz"

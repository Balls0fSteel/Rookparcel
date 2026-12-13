#!/usr/bin/env bash
# Native Linux build. Default to the desktop client, or pass nox for the daemon.
set -euo pipefail
cd "$(dirname "$0")/../.."
case "${1-gtk}" in
    gtk) package=rookparcel-gtk; template=snap.yaml.in ;;
    nox) package=rookparcel-nox; template=nox/snap.yaml.in ;;
    *) echo "Usage: $0 [gtk|nox]" >&2; exit 2 ;;
esac
if (( $# > 1 )); then echo "Usage: $0 [gtk|nox]" >&2; exit 2; fi
case "$(uname -m)" in
    x86_64) arch=amd64 ;;
    aarch64) arch=arm64 ;;
    *) echo "Unsupported snap architecture" >&2; exit 1 ;;
esac
export CARGO_INCREMENTAL=0 ROOKPARCEL_SNAP=1 ROOKPARCEL_NO_UPDATE_CHECK=1
# Rust embeds source paths in panic locations even in a stripped executable.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/build/rookparcel"
cargo build --locked --release -p "$package"
binary="${CARGO_TARGET_DIR:-target}/release/$package"
if LC_ALL=C grep -aFq -e "$HOME/" -e "$PWD/" "$binary"; then
    echo "The binary contains a local build path" >&2
    exit 1
fi
version=$("$binary" --version)
version=${version#"$package "}
[[ $version =~ ^[0-9][0-9A-Za-z.+~-]*$ ]] || { echo "Invalid snap version: $version" >&2; exit 1; }
# core24 provides glibc 2.39. Reject incompatible native builds before upload.
symbols=$(readelf --version-info "$binary")
if grep -oE 'GLIBC_[0-9.]+' <<<"$symbols" | awk -F '[_.]' '$2 > 2 || ($2 == 2 && $3 > 39) { bad=1 } END { exit !bad }'; then
    echo "Build on Ubuntu 24.04 for core24 compatibility" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
stage="$work/snap"
umask 022
mkdir -p "$stage"/{bin,meta/gui} dist
install -m755 "$binary" "$stage/bin/"
install -Dm644 -t "$stage/usr/share/licenses/rookparcel" LICENSE.md THIRD-PARTY-NOTICES.md
sed -e "s/@ARCH@/$arch/g" -e "s/@VERSION@/$version/g" -e "s/@TRIPLET@/$(uname -m)-linux-gnu/g" \
    "packaging/snap/$template" > "$stage/meta/snap.yaml"
icons="assets/patina-icons/exports/app/$(cat assets/patina-icons/app-icon.txt)"
install -m644 "$icons/512.png" "$stage/meta/gui/icon.png"
if [[ $package == rookparcel-nox ]]; then
    install -Dm755 packaging/snap/nox/install "$stage/meta/hooks/install"
    install -m755 packaging/snap/nox/daemon "$stage/bin/"
else
    mkdir -p "$stage"/{gnome-platform,gpu-2404,data-dir/{icons,themes}}
    install -m755 packaging/snap/launch "$stage/bin/"
    id=io.github.balls0fsteel.Rookparcel
    for size in 16 32 48 64 128 256 512; do
        install -Dm644 "$icons/$size.png" "$stage/usr/share/icons/hicolor/${size}x$size/apps/$id.png"
    done
    sed -e 's/^Exec=.*/Exec=rookparcel %U/' -e "s|^Icon=.*|Icon=\${SNAP}/meta/gui/icon.png|" \
        -e 's/^Comment=.*/Comment=Download and share files over BitTorrent/' \
        "contrib/linux/$id.desktop" > "$stage/meta/gui/rookparcel.desktop"
    # snapd expands the icon path when exporting the installed desktop entry.
    sed "s|\${SNAP}|/snap/rookparcel/current|g" "$stage/meta/gui/rookparcel.desktop" > "$work/rookparcel.desktop"
    desktop-file-validate "$work/rookparcel.desktop"
fi
snap pack --check-skeleton "$stage"
snap pack --compression=xz "$stage" dist

#!/bin/sh
# The GTK GUI's cut-off text audit (README.md here) in a Linux VM: copies the
# repository's tracked files and this folder into the VM's ~/rp/rp-src (tar over SSH), builds
# rookparcel-gtk there, runs tools/gui-audit/gtk-vm-run.sh once per language and copies each
# language's cut.txt, windows.txt and app.log into OUT/<lang>/. Then
# tools/gui-audit/merge.py OUT gtk groups the findings.
#
#   tools/gui-audit/gtk.sh OUT [LANG...]     (default: every crates/frontend/lang/*.lng)
#
# Runs in the VM `debian` through the helper vm.sh (on PATH, or its path in VM_SH). Set
# LINUX_HOST to an SSH target to use another machine.
set -eu
OUT=${1:?usage: gtk.sh OUT [LANG...]}
shift
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LANGS=${*:-$(cd "$ROOT/crates/frontend/lang" && ls *.lng | sed 's/\.lng$//')}
vm() {
    if [ -n "${LINUX_HOST:-}" ]; then
        ssh -o ConnectTimeout=15 -o BatchMode=yes -o LogLevel=ERROR "$LINUX_HOST" "$@"
    else
        "${VM_SH:-vm.sh}" debian ssh "$@"
    fi
}
vm true || { echo "no Linux VM: start it (vm.sh debian up) or set LINUX_HOST" >&2; exit 1; }
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
cd "$ROOT"
{ git ls-files | grep -v '^third_party/'; ls tools/gui-audit/*; } | sort -u \
    | COPYFILE_DISABLE=1 tar -cf - --no-mac-metadata -T - 2>/dev/null \
    | vm 'mkdir -p ~/rp/rp-src && tar -xf - -C ~/rp/rp-src 2>&1 | grep -v "Ignoring unknown" || true'
vm '. ~/.cargo/env; cd ~/rp/rp-src && CARGO_INCREMENTAL=0 nice -n 19 cargo build -p rookparcel-gtk 2>&1 | tail -3'
for l in $LANGS; do
    echo "== $l"
    vm "bash ~/rp/rp-src/tools/gui-audit/gtk-vm-run.sh ~/rp/rp-src/target/debug/rookparcel-gtk $l /tmp/gui-audit/$l 300" || true
    mkdir -p "$OUT/$l"
    vm "cd /tmp/gui-audit/$l && tar cf - cut.txt windows.txt app.log 2>/dev/null" | tar xf - -C "$OUT/$l" || true
    grep -q 'audit: done' "$OUT/$l/app.log" 2>/dev/null || echo "$l: the tour did not finish"
done

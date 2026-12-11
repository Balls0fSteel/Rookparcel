#!/bin/sh
# The GTK GUI's cut-off text audit (README.md here) in the UbuntuARM UTM VM: copies the
# repository's tracked files and this folder into the VM's ~/rp/rp-src (tar over SSH), builds
# rookparcel-gtk there, runs tools/gui-audit/gtk-vm-run.sh once per language and copies each
# language's cut.txt, windows.txt and app.log into OUT/<lang>/. Then
# tools/gui-audit/merge.py OUT gtk groups the findings.
#
#   tools/gui-audit/gtk.sh OUT [LANG...]     (default: every crates/frontend/lang/*.lng)
#
# The VM must be up (~/dev/apple/tools/mac/utm_vm.sh ubuntu up). UBUNTU_IP skips asking UTM
# for its address (utmctl can hang while the Mac is very busy).
set -eu
OUT=${1:?usage: gtk.sh OUT [LANG...]}
shift
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
LANGS=${*:-$(cd "$ROOT/crates/frontend/lang" && ls *.lng | sed 's/\.lng$//')}
IP=${UBUNTU_IP:-$("$HOME/dev/apple/tools/mac/utm_vm.sh" ubuntu ip)}
vm() {
    ssh -o IdentitiesOnly=yes -o UserKnownHostsFile="$HOME/.ssh/utm_known_hosts" -o ConnectTimeout=15 \
        -o BatchMode=yes -o LogLevel=ERROR -i "$HOME/.ssh/utm_vm" "x@$IP" "$@"
}
mkdir -p "$OUT"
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

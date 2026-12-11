#!/bin/sh
# The Mac GUI's cut-off text audit (README.md here) in the macOS tart VM: builds rookparcel-mac
# here, pushes it with tools/gui-audit/mac-vm-run.sh and the sample torrent into the VM's
# ~/audit, runs the audit once per language and pulls each language's cut.txt, windows.txt and
# app.log into OUT/<lang>/. Then tools/gui-audit/merge.py OUT groups the findings.
#
#   tools/gui-audit/mac.sh OUT [LANG...]     (default: every crates/frontend/lang/*.lng)
#
# The VM must be up (~/dev/apple/tools/mac/mac_vm.sh up); MAC_VM_SH names another script.
set -eu
OUT=${1:?usage: mac.sh OUT [LANG...]}
shift
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
M=${MAC_VM_SH:-$HOME/dev/apple/tools/mac/mac_vm.sh}
LANGS=${*:-$(cd "$ROOT/crates/frontend/lang" && ls *.lng | sed 's/\.lng$//')}
mkdir -p "$OUT"
(cd "$ROOT" && CARGO_INCREMENTAL=0 nice -n 19 cargo build -p rookparcel-mac)
python3 "$ROOT/tools/gui-audit/sample_torrent.py" "$OUT/audit-sample.torrent"
"$M" ssh 'mkdir -p ~/audit'
"$M" push "$ROOT/target/debug/rookparcel-mac" audit
"$M" push "$ROOT/tools/gui-audit/mac-vm-run.sh" audit
"$M" push "$OUT/audit-sample.torrent" audit
for l in $LANGS; do
    echo "== $l"
    "$M" ssh "sh ~/audit/mac-vm-run.sh ~/audit/rookparcel-mac $l ~/audit/out/$l 180 2>&1 | grep -v Terminated" || true
    mkdir -p "$OUT/$l"
    for f in cut.txt windows.txt app.log; do
        "$M" pull "audit/out/$l/$f" "$OUT/$l/" >/dev/null 2>&1 || echo "$l: no $f"
    done
    [ -f "$OUT/$l/app.log" ] && grep -q 'audit: done' "$OUT/$l/app.log" || echo "$l: the tour did not finish"
done

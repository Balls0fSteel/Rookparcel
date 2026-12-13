#!/bin/bash
# In a logged-in Mac VM, run with the path to the Mac executable. Each demo gets
# its own home, no real transfers and no input events. The Add script runs on the
# main thread, so a stall during layout or delayed row removal stops it too.
set -eu
exe=${1:?usage: add-tree.sh PATH-TO-ROOKPARCEL-MAC}
root=$(mktemp -d /tmp/rp-add-tree.XXXXXX)
pid=
cleanup() {
    if [ -n "$pid" ]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$root"
}
trap cleanup EXIT
cp "$exe" "$root/rookparcel-mac"
cd "$root"

# One folder, 5,000 one-byte files, one dummy piece and no tracker.
awk 'BEGIN {
    printf "d4:infod5:filesl"
    for (i = 0; i < 5000; i++) printf "d6:lengthi1e4:pathl6:folder6:%06dee", i
    printf "e4:name4:test12:piece lengthi262144e6:pieces20:00000000000000000000ee"
}' > sample.torrent
cat > addscript <<'SCRIPT'
add sample.torrent
op rows > initial
op filter:004999 > match
op filter: > restored
op collapse > closed
op expand > opened
quit
SCRIPT

for collapsed in false true; do
    home="$root/$collapsed"
    cfg="$home/Library/Application Support/Rookparcel/mac"
    mkdir -p "$cfg" "$home/Downloads"
    save="$home/Downloads"
    if [ "$collapsed" = true ]; then save="/Volumes/${root##*/}/Downloads"; fi
    printf 'ui.language=en\ndir.download=%s\nfiles.add_collapsed=%s\n' "$save" "$collapsed" > "$cfg/rookparcel.ini"
    cp sample.torrent addscript "$home/"
    HOME="$home" ROOKPARCEL_SNAPSHOTS="$home" nice -n 19 ./rookparcel-mac --demo 0 > "$home/log" 2>&1 &
    pid=$!
    # The six-second startup delay and six three-second steps take at least 24 s.
    for ((i = 0; i < 45; i++)); do
        if [ -f "$home/script-done" ]; then break; fi
        kill -0 "$pid" 2>/dev/null || break
        sleep 1
    done
    if [ ! -f "$home/script-done" ]; then
        cat "$home/log" >&2
        echo "Add script stalled or exited (collapsed=$collapsed)" >&2
        exit 1
    fi
    kill "$pid"
    wait "$pid" 2>/dev/null || true
    pid=
    grep -Fq "$save" "$home/windows.txt"
    printf '+ folder\n    004999\n' | cmp - "$home/match.txt"
    printf '%s\n' '- folder' | cmp - "$home/closed.txt"
    test "$(wc -l < "$home/opened.txt")" -eq 5001
    cmp "$home/initial.txt" "$home/restored.txt"
    if [ "$collapsed" = true ]; then
        cmp "$home/initial.txt" "$home/closed.txt"
        if grep -Fq '(disk space:' "$home/windows.txt"; then
            echo "Reported free space for a missing volume" >&2
            exit 1
        fi
    else
        cmp "$home/initial.txt" "$home/opened.txt"
        grep -Fq '(disk space:' "$home/windows.txt"
    fi
    echo "Add tree passed (collapsed=$collapsed)"
done

#!/bin/bash
# watch-procs.sh INST SECONDS OUT: every 0.1 s, the processes running INST's executable (pid,
# parent pid, arguments) when that list changes, with the time; for the restart after Replace
# (a new pid whose parent is the old copy or launchd, never two copies at the end).
inst=${1:?INST}; secs=${2:-60}; out=${3:?OUT}
exe="$inst/Rookparcel.app/Contents/MacOS/Rookparcel"
last=""; end=$(( $(date +%s) + secs )); : > "$out"
while [ "$(date +%s)" -lt "$end" ]; do
    now=$(ps -axo pid=,ppid=,args= | grep -F "$exe" | grep -v grep | sed 's/  */ /g' || true)
    if [ "$now" != "$last" ]; then { date +%H:%M:%S.%N 2>/dev/null || date +%H:%M:%S; echo "${now:-<none>}"; } >> "$out"; last=$now; fi
    sleep 0.1
done

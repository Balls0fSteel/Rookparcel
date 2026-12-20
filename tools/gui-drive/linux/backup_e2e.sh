#!/bin/bash
# File > Export/Import's backups (D109) by hand, scripted: drives rookparcel-gtk's real windows
# through rpdrive.py in session.sh's headless desktop. See README.md.
#
#   backup_e2e.sh BIN TORRENTS DATA [ZIPS]
#
# BIN: the rookparcel-gtk to test. TORRENTS: a folder with single.torrent, folder.torrent and
# small.torrent; DATA: their complete data (the save folder's contents). ZIPS (optional): other
# systems' backups (*.zip) to import into new profiles, each with its save folder mapped to a
# copy of DATA. Every step prints PASS or FAIL; the exit code is the number of failures.
#
# Runs in a fresh session of its own (GUI_DRIVE_DIR, default ~/gui-drive-e2e), which it stops at
# the end; the program's HOME is a folder in it, so nothing of the user's is read or changed.
set -u
BIN=$(realpath "$1"); TORRENTS=$(realpath "$2"); DATA=$(realpath "$3"); ZIPS=${4:+$(realpath "$4")}
HERE=$(cd "$(dirname "$0")" && pwd)
RUN=${GUI_DRIVE_DIR:-$HOME/gui-drive-e2e}
"$HERE/session.sh" down "$RUN" >/dev/null 2>&1
rm -rf "$RUN"
"$HERE/session.sh" up "$RUN" >/dev/null || exit 99
# shellcheck disable=SC1091
. "$RUN/env.sh"
D() { python3 -W ignore "$HERE/rpdrive.py" "$@"; }
CFG=$HOME/.config/rookparcel/gtk
LIB=$HOME/.local/share/rookparcel/gtk
OUT=$HOME/out
mkdir -p "$OUT" "$HOME/dl"
cp -r "$DATA/." "$HOME/dl/"
fails=0
pass() { echo "PASS $*"; }
fail() { echo "FAIL $*"; fails=$((fails + 1)); }
# this session's rookparcel-gtk processes (another session may run beside it)
mine() { for p in $(pgrep -x rookparcel-gtk); do
  tr '\0' '\n' </proc/"$p"/environ 2>/dev/null | grep -qx "GUI_DRIVE_DIR=$RUN" && echo "$p"; done; }
# the default profile's
main_pid() { for p in $(mine); do tr '\0' ' ' </proc/"$p"/cmdline | grep -q -- '--profile' || echo "$p"; done | head -1; }
profile_pid() { for p in $(mine); do tr '\0' ' ' </proc/"$p"/cmdline | grep -q -- "--profile $1 *\$" && echo "$p"; done | head -1; }
start() { (setsid nohup "$BIN" >>"$RUN/app.log" 2>&1 &); }
rows() { D --pid "${1:-$(main_pid)}" tree | grep -o "table row: 'xos-[^']*'" | sort; }
# frontend::status_text calls a manually stopped torrent Finished once its data has
# been verified. A restored profile can already have that progress when we read it.
stopped_rows() { grep -E " % (Stopped|Finished)( |')"; }
row_of() { rows "${2:-}" | grep "'$1 "; }
wait_rows() { # until N torrents show and none is checking
  for _ in $(seq 1 60); do
    r=$(rows "${2:-}"); [ "$(echo "$r" | grep -c xos-)" = "$1" ] && ! echo "$r" | grep -q Checking && return 0
    sleep 1
  done; return 1; }
logger() { # every line of the Logger tab: it shows only the rows in view, so page through it
  local p all="" before=""
  p=$(main_pid)
  D --pid "$p" press "page tab:Logger"
  D --pid "$p" press "table cell:~]" && xdotool key ctrl+Home && sleep 0.4
  for _ in $(seq 1 40); do
    all=$(printf '%s\n%s' "$all" "$(D --pid "$p" tree | grep -o "table row: '\[[^']*'")" | sort -u)
    [ "$all" = "$before" ] && break
    before=$all; xdotool key Page_Down; sleep 0.4
  done
  xdotool key ctrl+End; sleep 0.4
  printf '%s\n%s\n' "$all" "$(D --pid "$p" tree | grep -o "table row: '\[[^']*'")" | sort -u; }
add_torrent() { # $1: name, $2: label (may be empty)
  "$BIN" "$TORRENTS/$1.torrent"
  D wait "frame:Add New Torrent"
  [ -n "${2:-}" ] && D settext "text:Label:" "$2"
  D click "button:OK"; D gone "frame:Add New Torrent"; }
select_row() { D ${2:+--pid $2} press "table cell:$1"; }
remove_row() { select_row "$1"; D click "button:~Removes the selected"; D click "button:Remove"; sleep 1; }
export_zip() { # $1: file, $2: on|off (passwords and keys)
  D menu File Export/Import "Export Backup..."
  D check "check box:Include passwords and keys" "$2"
  D click "button:Save..."; D wait "dialog:Save Backup As"
  D savefile "$1"
  D wait "label:~Saved the settings" && D click "button:Close"; }
open_import() { # the wizard up to the page after the zip
  D menu File Export/Import "Import Backup..."
  D click "button:Next >"; D wait "dialog:Open Backup"
  D openfile "$1"; sleep 1.5; }
how() { # past the backup's page (and the folders page if $2 is set) to "How", then the choice
  D wait "label:~Made by Rookparcel" && D click "button:Next >"
  if [ -n "${2:-}" ]; then
    D wait "button:Browse..."
    D click "button:Browse..."; D wait "dialog:On this computer"; D openfile "$2" Select; sleep 0.5
    D click "button:Next >"
  fi
  D wait "label:How should it be imported?"
  D click "radio button:$1"; }

# ---- a profile with three torrents (one labelled, one stopped) and a proxy password ----------
start; D --timeout 40 wait "frame:Setup Guide"
D settext "text:Put new downloads in:" "$HOME/dl"; D click "button:Finish"
D wait "frame:~Rookparcel 1"
add_torrent single xoslabel; add_torrent folder; add_torrent small
wait_rows 3 || fail "setup: three torrents at 100 %"
select_row xos-small.txt; D click "button:~Stops the selected"; sleep 1
D menu Options; D click "menu item:Preferences"; D wait "frame:Preferences"
D press "label:Connection"; D check "check box:Authentication" on
D settext "text:Username:" xosuser; D settext "text:Password:" XosSecret123; D click "button:OK"; sleep 1
grep -q "^lt.proxy_password=XosSecret123" "$CFG/rookparcel.ini" && pass "setup" || fail "setup: proxy password saved"

# ---- 1. the menu ----------------------------------------------------------------------------
D menu File Export/Import
items=$(D tree | grep -o "menu item: '[^']*'" | sed -n "/Export Backup/,/µTorrent/p" | tr '\n' '|')
xdotool key Escape Escape
[ "$items" = "menu item: 'Export Backup...'|menu item: 'Import Backup...'|menu item: 'Import from qBittorrent...'|menu item: 'Import from µTorrent...'|" ] \
  && pass "1 menu order" || fail "1 menu order: $items"

# ---- 2. export, without and with passwords --------------------------------------------------
export_zip "$OUT/plain.zip" off; export_zip "$OUT/secrets.zip" on
n=$(unzip -Z1 "$OUT/plain.zip" | grep -c '^torrents/.*\.\(torrent\|ini\)$')
if [ "$n" = 6 ] && unzip -Z1 "$OUT/plain.zip" | grep -qx README.txt && unzip -Z1 "$OUT/plain.zip" | grep -qx settings/rookparcel.ini \
   && unzip -p "$OUT/plain.zip" rookparcel-backup.ini | grep -qx secrets=0 \
   && ! unzip -p "$OUT/plain.zip" settings/rookparcel.ini | grep -q proxy_password \
   && unzip -p "$OUT/secrets.zip" settings/rookparcel.ini | grep -qx lt.proxy_password=XosSecret123 \
   && unzip -p "$OUT/plain.zip" 'torrents/*.ini' | grep -qx pref.label=xoslabel; then
  pass "2 export"
else fail "2 export"; fi

# ---- 3. refusals ----------------------------------------------------------------------------
rm -rf "$RUN/broken"; mkdir "$RUN/broken"; (cd "$RUN/broken" && unzip -q "$OUT/plain.zip" \
  && f=$(ls torrents/*.ini | head -1) && sed -i 's/^num_pieces=.*/num_pieces=ten/' "$f" && zip -qr "$OUT/broken.zip" .)
head -c 5000 /dev/urandom >"$OUT/notazip.zip"
# the library's files but usage.dat, which the running program rewrites by itself
library() { find "$LIB" -maxdepth 1 -type f ! -name usage.dat -printf '%f %s %T@\n' | sort; }
before=$(cat "$CFG/rookparcel.ini"; library)
for z in broken notazip; do
  open_import "$OUT/$z.zip"
  D wait "label:~cannot be imported" >/dev/null 2>&1 || D wait "text:"
  clip=
  for _ in 1 2 3 4 5; do
    D click "button:Copy Report"; sleep 0.5
    clip=$(xclip -o -selection clipboard 2>/dev/null); [ -n "$clip" ] && break
  done
  case $z in
    broken) want='\.ini, line [0-9]*: expected a whole number' ;;
    notazip) want='not a zip file' ;;
  esac
  echo "$clip" | grep -q "nothing was changed" && echo "$clip" | grep -q "$want" \
    && pass "3 refusal ($z)" || fail "3 refusal ($z): $clip"
  D click "button:Cancel"; sleep 0.5
done
[ "$before" = "$(cat "$CFG/rookparcel.ini"; library)" ] && pass "3 profile unchanged" || fail "3 profile changed"

# ---- 4. Add its torrents --------------------------------------------------------------------
remove_row xos-folder
open_import "$OUT/plain.zip"; how "Add its torrents to this list"
D click "button:Import"; D wait "label:~Add 1 torrent"; D click "button:OK"
summary=$(D text "label:~from the backup.")
D click "button:Close"
wait_rows 3
log=$(logger)
if echo "$summary" | grep -q "2 were left out" && row_of xos-folder | grep -q "100.0 %" \
   && [ "$(echo "$log" | grep -c 'Not imported from the backup: .*already in the list')" = 2 ]; then
  pass "4 add"
else fail "4 add: $summary / $(row_of xos-folder) / $(echo "$log" | grep -c 'Not imported')"; fi

# ---- 5. a new profile -----------------------------------------------------------------------
open_import "$OUT/plain.zip"; how "Make a new profile from it"
D settext "text:Name (letters a-z, digits and hyphens):" e2enew
D click "button:Import"; D wait "label:~Make the profile e2enew"; D click "button:OK"
sleep 5; D click "button:Close"
p=$(profile_pid e2enew)
if [ -n "$p" ] && wait_rows 3 "$p" && row_of xos-single.bin "$p" | grep -q xoslabel \
   && row_of xos-small.txt "$p" | stopped_rows >/dev/null \
   && grep -qx lt.proxy_username=xosuser "$HOME/.config/rookparcel/profiles/e2enew/gtk/rookparcel.ini" \
   && [ -f "$HOME/.local/share/rookparcel/profiles/e2enew/gtk/resume.log" ]; then
  pass "5 new profile (8: both XDG folders)"
else fail "5 new profile"; fi
[ -n "$p" ] && D --pid "$p" menu File Exit; sleep 2

# ---- 6 and 9. Replace this profile ----------------------------------------------------------
remove_row xos-single.bin
D menu Options; D click "menu item:Preferences"; D wait "frame:Preferences"
D press "label:Connection"; D settext "text:Username:" changeduser; D click "button:OK"; sleep 1
old=$(main_pid)
open_import "$OUT/secrets.zip"; how "Replace this profile with it"
D click "button:Import"; D wait "label:~Replace this profile"; D click "button:OK"
for _ in $(seq 1 60); do new=$(main_pid); [ -n "$new" ] && [ "$new" != "$old" ] && break; sleep 0.5; done
sleep 4
D wait "frame:~Rookparcel 1"
wait_rows 3
log=$(logger)
nwin=$(D windows | grep -c "frame: 'Rookparcel")
if [ "$(mine | wc -l)" = 1 ] && [ "$nwin" = 1 ] && tr '\0' ' ' </proc/"$new"/cmdline | grep -q -- --after-restore \
   && grep -qx lt.proxy_username=xosuser "$CFG/rookparcel.ini" && row_of xos-single.bin | grep -q xoslabel \
   && ls -d "$CFG"/before-restore-* "$LIB"/before-restore-* >/dev/null 2>&1 \
   && grep -qx lt.proxy_username=changeduser "$CFG"/before-restore-*/rookparcel.ini \
   && echo "$log" | grep -q "The backup was restored"; then
  pass "6 replace (8: both folders' before-restore, 9: one process, one window)"
else
  fail "6 replace: processes $(mine | tr '\n' ' '), windows $nwin, $(grep proxy_username "$CFG/rookparcel.ini")," \
    "$(row_of xos-single.bin), $(ls -d "$CFG"/before-restore-* "$LIB"/before-restore-* 2>&1 | tr '\n' ' ')," \
    "$(echo "$log" | grep -c 'backup was restored') restore lines"
fi

# ---- 6b. the restarted process killed at once; the next plain starts finish the swap --------
remove_row xos-folder
old=$(main_pid)
open_import "$OUT/plain.zip"; how "Replace this profile with it"
D click "button:Import"; D wait "label:~Replace this profile"; D click "button:OK"
killed=
for _ in $(seq 1 2000); do
  for p in $(mine); do
    [ "$p" = "$old" ] && continue
    tr '\0' ' ' </proc/"$p"/cmdline 2>/dev/null | grep -q -- --after-restore && kill -9 "$p" && killed=$p
  done
  [ -n "$killed" ] && break; sleep 0.005
done
sleep 2
# (killed before or after it applied the restore: either way the next start must leave it whole)
[ -n "$killed" ] || fail "6b: no restart seen to kill"
echo "     6b: killed $killed; $(cat "$CFG/.restore-pending/journal.ini" 2>/dev/null | grep phase || echo 'no journal left')"
start; start; sleep 8
if [ "$(mine | wc -l)" = 1 ] && [ ! -e "$CFG/.restore-pending" ] && [ ! -e "$LIB/.restore-pending" ] \
   && wait_rows 3 && [ "$(ls -d "$CFG"/before-restore-* | wc -l)" = 2 ]; then
  pass "6b interrupted replace finished by a later start (two at once)"
else fail "6b interrupted replace"; fi

# ---- 7. other systems' backups --------------------------------------------------------------
for z in ${ZIPS:+"$ZIPS"/*.zip}; do
  os=$(basename "$z" .zip); [ "$os" = linux ] && continue
  name="from-$os"; root="$HOME/root-$os"
  open_import "$z"
  # the folders page's first row: the backup's save folder root; DATA goes below it
  D wait "label:~Made by Rookparcel" && D click "button:Next >"
  if D --timeout 5 wait "button:Browse..." >/dev/null 2>&1; then
    from=$(D tree "frame:Import Backup" | grep -o "label: '[^']*'" | sed -n "/'Used by'/{n;p;q}" | sed "s/^label: //" \
      | python3 -c 'import ast, sys; print(ast.literal_eval(sys.stdin.read().strip()))')
    save=$(unzip -p "$z" 'torrents/*.ini' | sed -n 's/^save_path=//p' | head -1 | tr -d '\r')
    rel=${save#"$from"}; rel=${rel//\\//}; rel=${rel#/}
    mkdir -p "$root/$rel"; cp -r "$DATA/." "$root/$rel/"
    D click "button:Browse..."; D wait "dialog:On this computer"; D openfile "$root" Select; sleep 0.5
    D click "button:Next >"
  else
    fail "7 $os: no folders page"; D click "button:Cancel"; continue
  fi
  D wait "label:How should it be imported?"; D click "radio button:Make a new profile from it"
  D settext "text:Name (letters a-z, digits and hyphens):" "$name"
  D click "button:Import"; D wait "label:~Make the profile $name"; D click "button:OK"
  sleep 6; D click "button:Close"
  p=$(profile_pid "$name")
  stopped=$(unzip -p "$z" 'torrents/*.ini' | grep -c '^auto_managed=0')
  labels=$(unzip -p "$z" 'torrents/*.ini' | sed -n 's/^pref.label=//p' | tr -d '\r' | sort -u)
  labelled=$(echo "$labels" | grep -c .)
  if [ -n "$p" ] && wait_rows 3 "$p"; then
    r=$(rows "$p")
    # Start any stopped torrents still waiting for their first check.
    for n in $(echo "$r" | grep Stopped | sed "s/table row: '\([^ ]*\) .*/\1/"); do
      select_row "$n" "$p"; D --pid "$p" click "button:~Hands the selected"
    done
    sleep 4; r2=$(rows "$p")
    if [ "$(echo "$r" | stopped_rows | wc -l)" = "$stopped" ] && [ "$(echo "$r" | grep -cF "${labels:-no label}")" = "$labelled" ] \
       && [ "$(echo "$r2" | grep -c '100.0 %')" = 3 ]; then
      pass "7 $os backup: mapped, 3 at 100 %, $labelled labelled, $stopped stopped"
    else fail "7 $os backup: $r2"; fi
    D --pid "$p" menu File Exit; sleep 2
  else fail "7 $os backup: profile window"; fi
done

"$HERE/session.sh" down "$RUN" >/dev/null
echo "failures: $fails"
exit "$fails"

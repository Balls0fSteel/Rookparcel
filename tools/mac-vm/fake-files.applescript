-- fake-files.applescript (through run.sh, with held torrents on the command line): for each of the
-- first RP_ROWS rows (default 2), selects it, opens Why Suspicious? (its file list, D93), keeps a
-- screen picture and the sheet's texts, closes it with Escape and checks it stayed held; then
-- opens the Files tab (its ⚠ marks) for the last row.
set shots to system attribute "RP_SHOTS"
set rowsWanted to system attribute "RP_ROWS"
if rowsWanted is "" then set rowsWanted to "2"
set mouse to (POSIX path of (path to home folder)) & "rp/L/mouse"
set out to ""
on shot(shots, n)
	do shell script "screencapture -x " & quoted form of (shots & "/" & n & ".png")
end shot
on clickAt(mouse, x, y)
	do shell script quoted form of mouse & " click " & (x as integer) & " " & (y as integer)
end clickAt
on sheetInfo(p)
	tell application "System Events"
		try
			set sh to sheet 1 of window 1 of p
		on error
			return "no sheet" & linefeed
		end try
		set t to ""
		repeat with e in (every static text of sh)
			set t to t & "text: " & (value of e) & linefeed
		end repeat
		try
			repeat with e in (every text area of every scroll area of sh)
				set t to t & "files: " & (value of e) & linefeed
			end repeat
		end try
		repeat with b in (every button of sh)
			set t to t & "button: " & (name of b) & linefeed
		end repeat
		return t
	end tell
end sheetInfo

tell application "System Events"
	set p to first process whose name is "Rookparcel"
	set frontmost of p to true
	delay 1
	set {wx, wy} to position of window 1 of p
	set {ww, wh} to size of window 1 of p
end tell
set out to out & "window " & wx & "," & wy & " " & ww & "x" & wh & linefeed
repeat with i from 1 to (rowsWanted as integer)
	clickAt(mouse, wx + 300, wy + 89 + (i - 1) * 18)
	delay 1
	tell application "System Events"
		tell process "Rookparcel"
			click (first menu item of menu 1 of menu bar item "Torrent" of menu bar 1 whose name starts with "Why")
		end tell
	end tell
	delay 2
	shot(shots, "review-" & i)
	set out to out & "== review " & i & linefeed & sheetInfo(p)
	tell application "System Events" to key code 53
	delay 1.5
	set out to out & "== after Escape" & linefeed & sheetInfo(p)
end repeat
-- the Files tab of the last row (its marks; the Status column shows whether the rows stayed held)
tell application "System Events"
	tell process "Rookparcel"
		try
			click radio button "Files" of tab group 1 of splitter group 1 of splitter group 1 of window 1
			set out to out & "clicked Files" & linefeed
		on error e
			set out to out & "no Files tab: " & e & linefeed
		end try
	end tell
end tell
delay 2
shot(shots, "files-tab")
-- and the first row's files
clickAt(mouse, wx + 300, wy + 89)
delay 2
shot(shots, "files-tab-1")
return out

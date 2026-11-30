-- header-menu.applescript (through run.sh): right-clicks, then Control-clicks, the torrent
-- table's Status header with real mouse events (~/rp/L/mouse, CGEvent) and saves a screen
-- picture after each, then lists the open menu's items (issue #4: the column menu).
set shots to system attribute "RP_SHOTS"
set mouse to (POSIX path of (path to home folder)) & "rp/L/mouse"
tell application "System Events"
	set p to first process whose name is "Rookparcel"
	set frontmost of p to true
	delay 1
	set {wx, wy} to position of window 1 of p
end tell
-- the Status header in a fresh portable run's window (default frame, 1440x900 screen): 715 pt
-- right of the window's left edge and 66 pt below its top (seen on the VM, 2026-11-30)
set cx to (wx + 715) as integer
set cy to (wy + 66) as integer
set out to "Status header at " & cx & "," & cy & linefeed
repeat with step in {{"rclick", ""}, {"click", "ctrl"}}
	set {how, mods} to contents of step
	do shell script quoted form of mouse & " " & how & " " & cx & " " & cy & " " & mods
	delay 1.5
	do shell script "screencapture -x " & quoted form of (shots & "/header-" & how & ".png")
	tell application "System Events"
		try
			set m to menu 1 of window 1 of p
			set out to out & how & ": menu with " & (count of menu items of m) & " items: " & (name of menu items of m as text) & linefeed
		on error
			try
				set names to name of menu items of menu 1 of p
				set out to out & how & ": menu " & (names as text) & linefeed
			on error
				set out to out & how & ": no menu found by System Events" & linefeed
			end try
		end try
		key code 53
	end tell
	delay 1
end repeat
return out

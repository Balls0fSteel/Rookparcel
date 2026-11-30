-- peers-flags.applescript (through run.sh, with RP_INI='peers.resolve_country=1' and --demo):
-- selects the first torrent, opens the Peers tab, saves a screen picture of the flags, then
-- right-clicks the peer list (D82's Resolve Countries menu) and saves another. Points are for a
-- fresh portable run's default window on the VM's 1440x900 screen, relative to the window.
set shots to system attribute "RP_SHOTS"
set mouse to (POSIX path of (path to home folder)) & "rp/L/mouse"
tell application "System Events"
	set p to first process whose name is "Rookparcel"
	set frontmost of p to true
	delay 1
	set {wx, wy} to position of window 1 of p
end tell
on clickAt(mouse, how, x, y)
	do shell script quoted form of mouse & " " & how & " " & (x as integer) & " " & (y as integer)
end clickAt
clickAt(mouse, "click", wx + 300, wy + 89) -- the first torrent
delay 1
clickAt(mouse, "click", wx + 542, wy + 486) -- the Peers tab
delay 4
do shell script "screencapture -x " & quoted form of (shots & "/peers-flags.png")
clickAt(mouse, "rclick", wx + 500, wy + 560) -- the peer list
delay 1.5
do shell script "screencapture -x " & quoted form of (shots & "/peers-menu.png")
tell application "System Events" to key code 53
delay 1
return "done"

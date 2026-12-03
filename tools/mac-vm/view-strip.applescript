-- view-strip.applescript (through run.sh, with --demo): the View pull-downs over the Files and
-- Peers tabs (1.2.105), with real mouse clicks and keys (the tab's controls are not in AX's
-- entire contents). Window at its default place; View at (+213, +517) on Files and Peers.
set shots to system attribute "RP_SHOTS"
set mouse to (POSIX path of (path to home folder)) & "rp/L/mouse"
on clickAt(mouse, how, x, y)
	do shell script quoted form of mouse & " " & how & " " & (x as integer) & " " & (y as integer)
end clickAt
on shot(shots, n)
	do shell script "screencapture -x " & quoted form of (shots & "/" & n & ".png")
end shot
on keys(codes)
	repeat with k in codes
		tell application "System Events" to key code k
		delay 0.4
	end repeat
end keys
tell application "System Events"
	set p to first process whose name is "Rookparcel"
	set frontmost of p to true
	delay 1
	set {wx, wy} to position of window 1 of p
end tell
clickAt(mouse, "click", wx + 300, wy + 89) -- the first torrent
delay 1
clickAt(mouse, "click", wx + 658, wy + 486) -- Files
delay 2
clickAt(mouse, "click", wx + 213, wy + 517) -- View
delay 1.5
shot(shots, "a-files-view-menu")
keys({125, 125, 36}) -- down, down, Return: Show Piece Bars
delay 2.5
shot(shots, "b-files-piece-bars")
clickAt(mouse, "click", wx + 213, wy + 517)
delay 1.5
shot(shots, "c-files-view-menu-after-bars")
keys({125, 36}) -- Tree View
delay 2.5
shot(shots, "d-files-tree-toggled")
clickAt(mouse, "click", wx + 213, wy + 517)
delay 1.5
shot(shots, "e-files-view-menu-after-tree")
keys({53})
delay 1
clickAt(mouse, "click", wx + 542, wy + 486) -- Peers
delay 2.5
shot(shots, "f-peers-strip")
clickAt(mouse, "click", wx + 213, wy + 517)
delay 1.5
shot(shots, "g-peers-view-menu")
keys({125, 36}) -- Resolve Countries
delay 4
shot(shots, "h-peers-countries")
clickAt(mouse, "click", wx + 213, wy + 517)
delay 1.5
shot(shots, "i-peers-view-menu-after")
keys({53})
return "done"

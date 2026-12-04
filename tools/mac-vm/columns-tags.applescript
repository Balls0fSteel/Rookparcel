-- columns-tags.applescript (through run.sh, with --demo): View > Columns ▸ and the sidebar's
-- Tags buttons. The menu bar is driven through System Events; the sidebar with real
-- mouse clicks (~/rp/L/mouse) and keys, as its buttons are not in AX's entire contents.
-- RP_TAGS="PLUS_X MINUS_X TAGS_Y TAG_Y TORRENTS_Y" (points from the window's top left corner):
-- the "+" at the Tags heading's end, the selected tag's "−" (a tag row's cell ends before the
-- heading's), the heading's row, the first tag's row below No Tag, and the
-- sidebar's Torrents row. Without it, only the menus and a picture of the window.
set shots to system attribute "RP_SHOTS"
set mouse to (POSIX path of (path to home folder)) & "rp/L/mouse"
set out to ""
on clickAt(mouse, how, x, y, mods)
	do shell script quoted form of mouse & " " & how & " " & (x as integer) & " " & (y as integer) & " " & mods
end clickAt
on shot(shots, n)
	do shell script "screencapture -x " & quoted form of (shots & "/" & n & ".png")
end shot
on viewColumns(p)
	tell application "System Events" to tell p
		click menu bar item "View" of menu bar 1
		delay 0.8
		click menu item "Columns" of menu 1 of menu bar item "View" of menu bar 1
		delay 1.2
		return menu 1 of menu item "Columns" of menu 1 of menu bar item "View" of menu bar 1
	end tell
end viewColumns
on marks(p, m)
	tell application "System Events" to tell p
		set s to ""
		repeat with i in menu items of m
			set c to value of attribute "AXMenuItemMarkChar" of i
			if c is missing value then set c to " "
			set s to s & c & (name of i) & ", "
		end repeat
		return s
	end tell
end marks
tell application "System Events"
	set p to first process whose name is "Rookparcel"
	set frontmost of p to true
	delay 1
	set {wx, wy} to position of window 1 of p
	set {ww, wh} to size of window 1 of p
end tell
set out to out & "window " & wx & "," & wy & " " & ww & "x" & wh & linefeed

-- View > Columns: every column but Name, checked while shown; Size off, then on again
set m to viewColumns(p)
shot(shots, "a-view-columns")
set out to out & "columns: " & marks(p, m) & linefeed
tell application "System Events" to tell p to click menu item "Size" of m
delay 1.5
shot(shots, "b-size-hidden")
-- the header's own menu agrees (the Status header, header-menu.applescript)
clickAt(mouse, "rclick", wx + 715, wy + 66, "")
delay 1.5
shot(shots, "c-header-menu-size-off")
tell application "System Events" to key code 53
delay 1
set m to viewColumns(p)
set out to out & "after Size off: " & marks(p, m) & linefeed
shot(shots, "d-view-columns-size-off")
tell application "System Events" to tell p to click menu item "Size" of m
delay 1.5
set m to viewColumns(p)
set out to out & "after Size on: " & marks(p, m) & linefeed
shot(shots, "e-view-columns-size-on")
tell application "System Events" to key code 53
delay 1

set spots to system attribute "RP_TAGS"
if spots is "" then
	shot(shots, "f-window")
	return out
end if
set {plusX, minusX, tagsY, tagY, torY} to words of spots
set {plusX, minusX, tagsY, tagY, torY} to {plusX as integer, minusX as integer, tagsY as integer, tagY as integer, torY as integer}
shot(shots, "f-sidebar-plus")
-- "+": New Tag (a tag with no torrent)
clickAt(mouse, "click", wx + plusX, wy + tagsY, "")
delay 1.5
shot(shots, "g-new-tag-dialog")
tell application "System Events"
	keystroke "Films"
	delay 0.5
	key code 36
end tell
delay 2
shot(shots, "h-tag-made")
-- tag the first torrent too (Torrents, the first torrent, Torrent > Tags > Films)
clickAt(mouse, "click", wx + 60, wy + torY, "")
delay 1
clickAt(mouse, "click", wx + 300, wy + 89, "")
delay 1
tell application "System Events" to tell p
	click menu bar item "Torrent" of menu bar 1
	delay 0.8
	click menu item "Tags" of menu 1 of menu bar item "Torrent" of menu bar 1
	delay 0.8
	click menu item "Films" of menu 1 of menu item "Tags" of menu 1 of menu bar item "Torrent" of menu bar 1
end tell
delay 1.5
-- the tag's row selected: its "−" shows
clickAt(mouse, "click", wx + 80, wy + tagY, "")
delay 1.5
shot(shots, "i-tag-selected")
-- "−": Delete Tag's question; Cancel
clickAt(mouse, "click", wx + minusX, wy + tagY, "")
delay 1.5
shot(shots, "j-minus-asks")
tell application "System Events" to key code 53
delay 1
-- ⌫ in the sidebar: the same question; Cancel
clickAt(mouse, "click", wx + 80, wy + tagY, "")
delay 1
tell application "System Events" to key code 51
delay 1.5
shot(shots, "k-delete-key-asks")
tell application "System Events" to key code 53
delay 1
-- the tagged torrent selected in the list, then the tag's row: ⌘⌫ asks to delete the tag, not
-- to remove the torrent; OK deletes the tag and every torrent stays
clickAt(mouse, "click", wx + 300, wy + 89, "")
delay 1
clickAt(mouse, "click", wx + 80, wy + tagY, "")
delay 1
tell application "System Events" to key code 51 using command down
delay 1.5
shot(shots, "l-cmd-delete-asks")
tell application "System Events" to key code 36
delay 2
shot(shots, "m-tag-deleted")
return out

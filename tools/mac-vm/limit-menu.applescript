-- limit-menu.applescript (through run.sh): the status bar's speed parts and their global limit
-- menus. Clicks the download part (its action pops the menu up), pictures the open menu, picks
-- 500 kB/s with the keyboard, pictures the bar with "(limit 500 kB/s)"; then opens the upload
-- part's menu through its right-click menu (AXShowMenu), lists its items and their marks, and
-- closes it. script.log gets the texts.
set shots to system attribute "RP_SHOTS"
on shot(shots, n)
	do shell script "screencapture -x " & quoted form of (shots & "/" & n & ".png")
end shot
on speedButton(p, prefix)
	tell application "System Events"
		-- the status bar's parts are the window's own buttons
		repeat with e in (buttons of window 1 of p)
			try
				if (title of e as text) starts with prefix then return e
			end try
		end repeat
	end tell
	return missing value
end speedButton
on bar(p)
	set out to ""
	tell application "System Events"
		repeat with e in (buttons of window 1 of p)
			try
				set t to title of e as text
				if t starts with "D:" or t starts with "U:" then set out to out & t & " | help: " & (help of e as text) & linefeed
			end try
		end repeat
	end tell
	return out
end bar

set log_ to ""
tell application "System Events"
	set p to first process whose name is "Rookparcel"
	set frontmost of p to true
end tell
delay 1
set log_ to log_ & "before:" & linefeed & bar(p)
set dPart to speedButton(p, "D:")
if dPart is missing value then return log_ & "no download part"
-- a click: the action pops the menu up (System Events would wait for the menu to close)
tell application "System Events"
	ignoring application responses
		click dPart
	end ignoring
end tell
delay 1.5
shot(shots, "a-down-menu")
-- type-select the 500 kB/s item and pick it
tell application "System Events"
	keystroke "500"
	delay 0.5
	key code 36
end tell
delay 2.5
shot(shots, "b-down-500")
set log_ to log_ & "after 500:" & linefeed & bar(p)
-- the upload part's right-click menu (the same items, from the button's own menu)
set uPart to speedButton(p, "U:")
tell application "System Events"
	ignoring application responses
		perform action "AXShowMenu" of uPart
	end ignoring
end tell
delay 1.5
shot(shots, "c-up-menu")
try
	tell application "System Events"
		set m to menu 1 of uPart
		repeat with i in (menu items of m)
			set mark to ""
			try
				set mark to value of attribute "AXMenuItemMarkChar" of i
			end try
			set log_ to log_ & "up item: " & (title of i as text) & " enabled=" & (enabled of i as text) & " mark=" & (mark as text) & linefeed
		end repeat
	end tell
end try
tell application "System Events" to key code 53
delay 1
return log_

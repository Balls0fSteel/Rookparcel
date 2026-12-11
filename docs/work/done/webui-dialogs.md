# WebUI dialog movement and resizing

Add desktop title dragging and border resizing to Add New Torrent, Preferences,
Torrent Properties, RSS Downloader and Search Torrents.

- [x] Share viewport-bounded pointer gestures and preserve modal and phone behavior.
- [x] Verify desktop geometry, scrolling, nested modals and the phone breakpoint.
- [x] Bump the patch version and record validation.

Headless Chrome exercised the frame gestures using native modal opens in a fixture.
The nox library and WebUI integration suites passed 190 tests.

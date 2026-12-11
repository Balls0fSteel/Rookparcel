# What's New after an update (D105)

Goal (the owner, 2026-12-11): a "new wizard" so that new features, such as 1.3.15-1.3.16's storage agnostic throttle, are offered to users instead of being buried in Preferences; in this version for the Web UI as well, all variants; in remote mode "they just have to answer wherever they see it".

## Done means

- One list of features in `frontend`, shown once after an update in every GUI (Win32, GTK, Mac), the Web UI (nox and hosted), and remote windows, with the settings that go with each feature.
- Answered once per install: wherever it shows first.
- Help > What's New everywhere; strings in 34 languages; tests; wiki; version bump.

## Checklist

- [x] `frontend::whats_new` (entries, version seen, pending, marking) and `Guide::whats_new` (the Setup Guide's window, generalised: title, page text, step line).
- [x] `Core` (the Mac's controller) holds it until the window shows.
- [x] Remote protocol 28: `Hello::whats_new_seen`, `Command::WhatsNewSeen` / `Request::WhatsNewSeen`.
- [x] nox: `hello.whats_new`, `GET /pa/whats-new[?all=1]`, `POST /pa/whats-new`; first start and `--no-state` marked as seen; the page's dialog, toolbar button and phone menu item.
- [x] Win32, GTK, Mac: shown when the main window is first on screen (held through tray, minimized and locked starts), Help > What's New.
- [x] Strings and help text in 34 languages (helper agent), wiki "Updating Rookparcel" in five languages, WEBUI.md, D105.
- [x] Tests on macOS, Linux (Ubuntu VM) and Windows (ARM64 VM); on screen: Web UI (desktop, phone), GTK, Mac.

## Decisions

- The baseline for an install without the key is `check.version` (D70's stamp, the version that last wrote the settings), so an upgrade sees exactly what came since; files older than the stamp see every entry.
- An entry's `offer` hides a page whose setting is already on (in-order downloads also need the disk pace on).
- Closing the program while the window is up: GTK counts it as Skip (its close handler runs); Win32 and the Mac ask again at the next start.

## Findings

- The Web UI page's static English text cannot carry a bare `<` (the page test compares it with the table), so Back and Next are labelled by the script.
- Translators' unsure spots: the hu and tr version line, the hr and sr form of address.

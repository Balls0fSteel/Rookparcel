# Rookparcel Store listing

The published listing is in English (United States). [Localized drafts](descriptions.csv)
cover the other 92 UI languages (D110). Have speakers review translations before
publication. Use a fresh Partner Center export for bulk import. Map draft codes to
[Store resource tags](../../../.github/scripts/test_windows_languages.py) and skip
Esperanto, which has no Store tag. The MSIX declares 92 languages with en-US first.
All 93 remain available in the app.

## Product details

| Field | Value |
|---|---|
| Product name | Rookparcel |
| Category | Utilities & tools |
| Price and availability | Free, all available markets, Windows desktop x64 and Arm64 |
| Website | https://balls0fsteel.github.io/Rookparcel/ |
| Support | https://github.com/Balls0fSteel/Rookparcel/issues |
| Privacy policy | https://balls0fsteel.github.io/Rookparcel/privacy.html |
| Additional license terms | https://github.com/Balls0fSteel/Rookparcel/blob/main/LICENSE.md |
| Keywords | BitTorrent, torrent client, magnet links, RSS, bandwidth scheduler, download manager, seeding |

Verify the live privacy URL after site deployment. Include the following
notice from [LICENSE.md](../../../LICENSE.md) with the licence link.

> Required Notice: Copyright 2026 DukeCorp1996 (https://dukecorp1996.x35.in/)

Review the age rating answers, publisher type and release timing before
submitting. The minimum Windows version in the manifest is provisional.

## Short description

Choose which files to download, schedule bandwidth and manage BitTorrent transfers from a native Windows app.

## Description

Open a magnet link or a .torrent file and choose what to download. Rookparcel puts your queue, transfer speeds and remaining time in one window. Select a torrent to see its files, check how many pieces are available or follow upload and download speeds over time.

Set a bandwidth schedule for busy hours and a seeding goal for each transfer. Keep large collections in order with labels, tags and separate profiles. You can also follow RSS feeds and manage your queue from a browser using the optional Web UI.

Rookparcel is free for noncommercial use under the PolyForm Noncommercial License 1.0.0. Bring your own torrents or links and share only material you have permission to distribute. BitTorrent can upload while downloading, and other participants can see your network address.

## Features

- Select files and set priorities within a torrent.
- Pause transfers and resume them after restarting Windows.
- Schedule speed limits and set seeding goals.
- Organize a library with labels, tags, filters and separate profiles.
- Follow RSS feeds and apply download rules.
- Choose light or dark mode and customize the columns in your torrent list.
- Enable the Web UI to manage transfers from a browser.

## What's new in 1.3.67

In Add New Torrent, click Name, Size or Priority to sort files within each folder. Click again to reverse the order and a third time to restore the original order. Your selections, check marks and priorities stay with the same files.

Rookparcel now runs natively on Windows on Arm. You can set a transfer cap, back up your profile with File > Export/Import and schedule shutdown when a chosen download finishes. This update also improves keyboard and screen reader support.

Before uninstalling the Store app or moving to the standalone edition, export your profile. Copy downloaded files separately.

## Notes for certification

Rookparcel is a native Win32 BitTorrent client. It runs under the signed-in
user’s account. It needs runFullTrust to manage user-selected files and
folders, communicate with peers, open separate profile windows and keep
transfers active in the notification area. No administrator access,
Windows service, subscription or Rookparcel login is required.

The app does not provide a content catalog. Users supply torrent files,
magnet links, feeds and optional search endpoints. The Store edition omits
the standalone updater, search helper installer and donation links.
The optional run-program setting can start a program chosen by the user.
The executable contains shell names used in command validation.

1. Download a current Ubuntu desktop torrent from
   [Ubuntu alternative downloads](https://ubuntu.com/download/alternative-downloads).
2. Open the file in Rookparcel and choose an empty writable folder. A small
   amount of progress is sufficient. Stop the transfer to limit data use.
3. Exit from the File menu, reopen Rookparcel and resume. Confirm progress
   continues and inspect the Files and Speed tabs.
4. Copy the torrent’s magnet link. Remove the test entry while keeping its
   files, then add the magnet link and select the same path. Metadata and
   peer availability depend on the network. Stop sharing after the test.
5. Remove the test torrent and delete only its test files.

## Desktop screenshots

Each PNG is a 1440 × 900 capture of the Store build using simulated transfers.

| File | Caption |
|---|---|
| [01-library.png](01-library.png) | Check progress, availability and sharing ratios from the transfer list. |
| [02-pieces.png](02-pieces.png) | Inspect individual pieces of a partially downloaded torrent in dark mode. |
| [03-files.png](03-files.png) | Compare file sizes, progress and priorities within a torrent. |
| [04-speed.png](04-speed.png) | Follow upload and download speeds over time. |

## Before upload

Check the [release gates](../../../docs/work/msix.md). Attach current
screenshots with synthetic data. Test the review instructions on the final
package and confirm a lawful small fixture if the network restricts BitTorrent.

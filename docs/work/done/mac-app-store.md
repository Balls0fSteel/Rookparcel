# A Mac App Store version (dropped)

**Dropped 2026-12-09_233354_1796855634** (the owner: "yeah scratch the idea then, due to Apple guidelines"): App Review's 5.2.3 makes a BitTorrent client unlikely to pass, and the sandbox work is large. Kept for the findings; reopen only if Apple's stance changes.

## Goal (the owner, 2026-12-09)

"investigate apple/ folder, and see how we could release a paid Apple Store version. or I mean
it could be free too, I don't really care, I pay the sub anyway for other things."

Done means: `Rookparcel.app` (the 1.3 line, macOS 26+) on the Mac App Store under the owner's
developer account, built and uploaded by a repeatable script, beside the free dmg.

## What `~/dev/apple` already gives us

- A working Mac App Store lane on this Mac: three SwiftUI Mac apps (Kettle & Whisker,
  Kilnlight, Hedgerow) went to TestFlight on 2026-12-04/05. Steps in `~/dev/apple/docs/MAC.md`
  "To TestFlight (Mac App Store)": `app-store-connect fetch-signing-files <id> --platform MAC_OS
  --type MAC_APP_STORE --create`, a temporary keychain, sign, `productbuild` with the Mac
  Installer Distribution certificate (438Z557YCV, until 2027-12-04), `xcrun altool
  --validate-app` / `--upload-app` with the App Store Connect API key.
- The account: seller "Squonk Studio" (an individual account), bundle prefix
  `com.squonkstudio`, the Apple Distribution certificate, the paid-apps agreement (the apps sell
  in-app purchases). The keys are in `~/dev-local/release/` (`asc.env`, the `.p8`,
  `cert_key.pem`); never copy them into this repository.
- The app record itself is made by hand in App Store Connect (the API cannot), then
  screenshots with `~/dev/apple/tools/asc_screenshots.py --platform MAC_OS`.

So signing and uploading are solved. What is not: Rookparcel.app is built by Cargo and
`.github/scripts/macos_bundle.py`, not by Xcode, and it is not sandboxed.

## App Review: the rules that bite

From <https://developer.apple.com/app-store/review/guidelines/> (read 2026-12-09):

- **5.2.3**: apps "should not facilitate illegal file sharing". This is the real risk. No
  stand-alone BitTorrent client was found on the Mac App Store (only remote controls for a
  client elsewhere, such as BitRemote and qRemote); second-hand reports say Apple has rejected
  BitTorrent clients under 5.2.3. Not proven either way: it has to be tried.
- **2.4.5 (i), 2.5.2**: sandboxed; no reading or writing outside the container except what
  the user grants.
- **2.4.5 (iv)**: no downloading or installing code: the search helper (Jackett) must be off.
- **2.4.5 (vii)**: updates only through the store: the update check must be off.
- **2.4.5 (iii)**: start at login only with consent (ours is an opt-in preference: fine).
- **3.1.1**: tips go through in-app purchase; a Donate link to PayPal or GitHub Sponsors is not
  allowed in the app.
- **2.4.5 (ii)**: "packaged and submitted using technologies provided in Xcode":
  `codesign`, `productbuild` and `altool` are Xcode's tools; an Xcode project is not needed.
  The Rust- and Electron-built apps on the store are packaged this way.

Internal TestFlight testers (the owner) need no App Review, so the app can be used through
TestFlight even if review says no.

## What the store build changes

A Store flavour exists already: `ROOKPARCEL_STORE` at build time (D46, `docs/STORE.md`, for
the Microsoft Store; today it only removes the search helper). The Mac store build sets it and
it grows to:

| Area | Store build | Why |
|---|---|---|
| Update check, Check for Updates, the status-bar notice | off (as `ROOKPARCEL_NO_UPDATE_CHECK`) | 2.4.5 (vii) |
| Search helper | off (already) | 2.4.5 (iv) |
| Help > Donate | gone (or a tip in-app purchase later) | 3.1.1 |
| Run Program on completion | hidden | a sandboxed child cannot run the user's scripts |
| Torrent search (the user's own Torznab sources) | hidden for the first review, at least | 5.2.3: a search box over indexers looks like what the rule is against |
| Importers (qBittorrent, µTorrent) | ask for the other client's folder (open panel) | their folders are outside the container |
| Profiles and portable mode | the default profile only | store apps start without arguments |
| `rookparcel-nox` | not shipped | one app bundle |

### Sandbox work (the big part)

- **Entitlements:** `com.apple.security.app-sandbox`, `network.client`, `network.server`
  (listening, the Web UI), `files.user-selected.read-write`, `files.downloads.read-write`,
  `files.bookmarks.app-scope`.
- **Folders outside Downloads** (the default save folder, each torrent's own, move on
  completion, categories', RSS rules', watched folders): picked through `NSOpenPanel` and kept
  as security-scoped bookmarks, resolved at start before the engine opens anything there. A
  torrent restored with a folder that has no bookmark asks for it again. This is the largest
  change: a bookmark store in the Mac frontend, beside each path the settings keep.
- **The library** moves into the container (`~/Library/Containers/<id>/Data/Library/Application
  Support/Rookparcel/mac`); a `container-migration.plist` can carry a dmg install's settings
  and torrents over on the first start.
- **LSD, UPnP and NAT-PMP** work with the network entitlements; the local-network prompt is as
  today.

### Packaging

`tools/mac-store/build.sh` (new): build with `ROOKPARCEL_STORE=1` and
`ROOKPARCEL_NO_UPDATE_CHECK=1`, bundle with `macos_bundle.py` (plus `LSApplicationCategoryType`
`public.app-category.utilities`, a `CFBundleVersion` that rises with every upload,
`ITSAppUsesNonExemptEncryption`), embed the Mac App Store profile, sign with the entitlements,
`productbuild`, validate, upload. It runs on this Mac with the apple repository's keys, as
`mac_kilnlight/dev/release.sh` does, not in GitHub Actions.

## Open questions for the owner

1. **Go ahead, knowing 5.2.3 may end it?** Suggested order: the Store flavour and the
   sandbox work, then internal TestFlight (no review), then a review submission with notes
   on lawful use (Linux images, the Internet Archive, Creative Commons; no search sites built
   in; the fake-download check).
2. **Free or paid:** free is suggested. The dmg stays free, so a price buys only convenience,
   and a paid torrent client may draw a closer look. The licence (PolyForm Noncommercial)
   binds others, not its licensor, so either is allowed.
3. **Seller and bundle id:** the store shows "Squonk Studio" as the seller. Keep the bundle id
   `io.github.balls0fsteel.Rookparcel` (same as the dmg, so a container migration can find the
   old library) or take `com.squonkstudio.rookparcel`.
4. **Export compliance:** Rookparcel has its own RC4/MSE and TLS. The answer to App Store
   Connect's encryption question (exempt or not, and whether a self-classification report is
   due) needs checking before the first upload.

## Checklist

- [ ] The owner's answers to the questions above
- [ ] `ROOKPARCEL_STORE` on the Mac: the table above
- [ ] Security-scoped bookmarks for every folder outside Downloads; the container migration
- [ ] `tools/mac-store/build.sh`: sign, package, validate, upload
- [ ] App record, listing, privacy policy page on the website (nothing is collected), screenshots
- [ ] Internal TestFlight on this Mac; then review

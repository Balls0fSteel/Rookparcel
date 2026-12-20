# Menu icons, accessibility and shortcuts, more languages

## Release checklist

D112–D114 replace the open choices in the original survey. Use one release after 1.3.57.
Bump the patch per program change. Keep the 35 core languages and download the rest.
Use count-neutral wording throughout. Retain the five documentation languages.

- [x] Check Mac localizations against the language registry, include the two new CI targets
  and move Docker latest promotion to publication. Offline checks passed.
- [x] Fix counts and access keys and cover menus and dialogs in tests.
- [x] Check keyboard and icon behavior and sample assistive technology (coverage below).
  Keep GTK menus native and match AppKit for standard items. Keep the Windows General
  drawing and expose the existing fields through UI Automation.
- [x] Translate missing help, review the next language group, then check rendering (C).
- [x] Update release notes, packaging and documentation. Verify builds and benchmarks,
  review the outgoing history, push main and wait for green CI on the same commit.
- [x] Tag and check the draft, real language download and versioned Docker image.
  Keep latest unchanged until publication.

## Release verification

The annotated tag `v1.3.60` points to `19cee2774eacaefc6b437f894ffe93d4fbb70025`.
[CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/50673834382),
[FreeBSD](https://github.com/Balls0fSteel/Rookparcel/actions/runs/50673834345)
and [Fuzz](https://github.com/Balls0fSteel/Rookparcel/actions/runs/50673834336)
completed successfully before the tag. The upstream releases remained at the
reviewed 2.0.16 and 2.1.3.

[Release](https://github.com/Balls0fSteel/Rookparcel/actions/runs/50675460142)
passed all 18 jobs. The draft had 19 payloads and SHA256SUMS. Their GitHub digests
and all 19 listed sums matched. Tested both Windows upgrades, the ad-hoc signed universal
Mac bundle, both Mac nox architectures, the ARM64 Linux bundles and both Docker
architectures. The workflow also launched both GTK AppImages. The Hindi table
downloaded from the tag matched all 286,341 bytes and worked on restart.
The Docker manifest matched the digest in the release notes. The stable manifest
still matched 1.3.51 before publication.

Live Narrator, a real clipboard write and an exhaustive keyboard walkthrough
remain unverified. VoiceOver and Orca checks sampled the controls listed below.

## Verification in 1.3.58

- Windows UI Automation read General's fields, changed with the selection, reached a field
  using Tab and moved to the end. The keyboard copy test compares the selected value and the
  full text. It does not write to the clipboard. The scheduler announced the selected mode
  through UI Automation. Audited detail tabs, Preferences and the main dialogs. Guest focus
  prevented a final Add Torrent pass. Bitmap checks covered English and Arabic, both themes
  and 96, 120, 144 and 192 DPI. Exit and checkable menu choices keep their native space.
- GTK AT-SPI exposed seven tabs, 15 Preferences pages and the main dialogs. Fixed labels in
  Add, Create, Properties and RSS. Arrows and Space changed the scheduler's hour and mode.
  Local backup checks passed across reruns, including restored completed torrents.
- Mac tests loaded the menu symbols and checked keyboard shortcuts. Quit and system selectors
  stay with AppKit. Dynamic choices with check marks have no added symbol. The external
  accessibility driver lacked permission for a live run.
- Headless Chrome passed 39 views in light English and 39 in dark Arabic. The checks include
  the mobile drawer, menu focus and scheduler edits at day boundaries.
- Still unverified are live Narrator and VoiceOver, visual menu appearance and clipping,
  actual clipboard writes, and script rendering. Keep these separate from automated tests.

## Verification in 1.3.59

- A silent Orca session with the Braille monitor read Setup Guide, Preferences, Create,
  the scheduler checkbox and grid, and the change to Tuesday 01:00 Limited after pressing
  Right, Down and Space. Other dialog coverage used AT-SPI. The full reader pass remains open.
- Windows measured the Add dialog's filter count in every language. Belarusian, Bengali,
  Bosnian and Malayalam clipped at 100,000 of 100,000. All fit the wider field.
- [Web UI checks](../../../tools/gui-drive/web/README.md) include a delayed local download,
  restart from cache, an older cached table, failed refresh, retry and deferred reload
  while a dialog has unsaved edits. Desktop restart checks are separate.

## Verification in 1.3.60

- Script samples covered the three desktop applications and the Web UI.
  The final GTK release build was also checked in Greek, Serbian, Sorani Kurdish,
  Uyghur, Amharic, Khmer, Lao, Sinhala, Odia and Assamese on an isolated display.
- The final registry lists 93 languages. Headless Chrome selected all of them,
  downloaded all 58 optional files from a local mirror and checked the bytes and
  text direction. All 93 shipped tables include all 371 help entries. Only the 35
  core languages are built into release binaries.
- Windows tests exercised the six-digit filter count and navigation through every
  What's New page. Installer compile checks passed for both architectures with
  placeholder payloads. Mac and Windows language metadata tests, AppStream validation
  and all 47 tests of the staged website passed.

- Filled all 12,614 missing help entries across 34 languages. CI checks the order and
  completeness of every table. Rust compares the shipped help with each source file.
  A custom file or an older cache can still fall back to English.
- Debian ARM64 release benchmark with all built-in help texts and 38 downloadable
  languages registered. Added 10,000 torrents in 2.33 s, restarted in 0.34 s and
  saw all 10,000 at 71.8 MiB RSS and 0.1% idle CPU after restart. Three loopback
  1 GiB downloads from qBittorrent 5.1.0 verified. The benchmark reported 1,315,
  1,327 and 890 MiB/s during transfer, excluding initial connection time.
- The pinned NSIS 3.13 package has no Swahili language file. Use the English setup
  for Swahili and keep the Swahili app translation. NSIS Kurdish uses Latin script and does not
  match the Sorani table. Mongolian and Tatar have matching installer resources.
- On Windows, long translated labels in General ran into values in Georgian, Armenian
  and Malayalam. The drawing now leaves a gap and uses an ellipsis where necessary.
  UI Automation reported the full label, value and keyboard focusability in those
  languages, English, Arabic, Hebrew and Urdu at widths of 545 and 900 pixels.
- A macOS 26 guest exposed the app's accessibility tree. The first tour found
  unnamed tables, outlines, prompt fields, PIN fields and the notices text area.
  The repeat tour (81 captures) read localized names for all of those controls,
  masked secure values and reported no clipped text. AppKit's standard About
  panel and credits, cell containers and scroll areas still include unnamed nodes.
- Mac File menu screenshots in English and Arabic showed aligned icons, shortcuts
  and mirrored submenu arrows in light mode. Verified Arabic again in system dark
  mode. The full Telugu status now fits alongside the corrected Kannada and Tamil.
- In a disposable Mac guest with audio and clipboard passthrough disabled, the
  VoiceOver caption panel reported the selected Preferences row, keyboard focus,
  the torrent list, Search Sources, Properties, the label, tag and profile prompts,
  the backup password checkbox, the import choice, Notices and Add Torrent.
  This was a sample of live announcements, not a full keyboard walkthrough.
- The Windows audit now opens its one-byte torrent in the original demo process.
  It found and verified fixes for the file filter and creation progress labels.
  The guest passed General selection changes, Tab and End, scheduler arrows and
  Space, status pane text, seven detail tabs, 16 Preferences pages, Add, Create,
  Setup Guide, RSS, Properties and both backup dialogs. The harness stops if
  the shell holds focus. The complete pass used a fresh guest session.
  Narrator speech and an actual clipboard write remain unverified.
- The longer scheduler help exposed a keyboard scrolling problem in Web UI Preferences.
  F1 now moves focus to the pane and back to the same setting. All 78 automated views
  passed after the change.
- GTK restarted in Bengali, Windows in Hindi. On the Mac the layout audit
  found no clipped text in English, Hindi or Urdu. The main status column needed
  shorter text for Kannada, Telugu and Tamil.
- Each desktop restored test backups from the other two systems, checking path
  remapping, excluded secrets, torrent metadata and piece checks. See
  [the exchange procedure](../../../tools/gui-drive/README.md).

## What the survey found (2026-12-19)

### Menu icons

Icons come from `rookparcel_frontend::icons::UiIcon` (Win32, GTK) and SF Symbols
(`crates/cocoa/src/symbols.rs`, Mac). BACKLOG "UI icon coverage" records the first pass (1.0.4-1.0.7).

- **macOS: no menu item has an icon.** `symbols::command` exists and its doc comment says it is
  for "the menus (macOS 26 and later only)", but `menu.rs` `make()` never calls `setImage`; only
  the toolbar uses it (`window.rs`). On macOS 26, AppKit draws symbols beside its own standard
  items (Hide, Close, Minimize, Cut/Copy/Paste ...), so the menu bar is half with icons and half
  without. This is probably what the owner saw. It is the most visible gap.
  - Commands with no symbol in `symbols::command`: `SetupGuide`, `Quit`, `Lock`, `WhatsNew`,
    `CopyMagnet`, `ExportTorrent`, `NewTag`, `ClearTags`, `WhySuspicious`, `ToggleWindow`,
    `Profile(_)`, `Label(_)`, `Tag(_)`, the limit and Auto Shutdown entries, the search and Files
    commands (`SearchNames`, `ManageSources`, `FileOpen`, `FileRelocate` ...), `UpdateNotice`.
  - Submenus (File > Export/Import, Profiles, Torrent > Label/Tags/Bandwidth, Options > Auto
    Shutdown, View > Columns) have none either.
- **Windows:** `command_icon` (`crates/win32/src/app.rs`) plus `icons::tag_item` for submenus.
  Main-menu items without an icon: File > Export/Import (the submenu), Export Backup, Profiles
  (the submenu) and its New Profile / Create Shortcut / Open Profile Folder, Lock Rookparcel
  (`UiIcon::Lock` exists and is unused here), Exit; Options > Setup Guide, Columns; Help >
  Statistics, What's New, Donate. Check-marked items (Show Toolbar ..., Close to Tray, Auto
  Shutdown's choices, the profile list) stay icon-less on purpose: the mark takes that place.
  The torrent context menu, the tray menu, the Files/RSS/Add menus were not listed item by item.
- **GTK:** menus are text only, on purpose: GTK 4 popover menus hide an item's icon when it has
  a label (`GtkModelButton` shows it only in "iconic" button rows). Keep the native menus (D113).
- **Web UI:** not audited.

### Accessibility (screen readers)

- **macOS:** the best covered. Standard AppKit controls, and `RPCanvas` and the drawn views
  carry accessibility labels and values (MACOS_GUI.md). `tools/gui-drive/macos` already
  drives the app through accessibility, so the tree is at least partly sensible. VoiceOver
  has not been tried by hand.
- **GTK:** standard GTK 4 widgets reach Orca through AT-SPI; `canvas.rs` sets some accessible
  properties; 1.3.55 had to add accessible names to the wizard's fields, which suggests other
  unnamed fields exist. `tools/gui-drive/linux` drives it through AT-SPI.
- **Windows: the weakest.** No code handles `WM_GETOBJECT` or raises UI Automation events.
  Lists, trees, tabs, the toolbar and dialogs are common controls, which Narrator reads. But
  everything drawn by hand in `RookparcelPanel` (`panel_proc`) is invisible to a screen reader:
  the **General tab** (all its fields), the **Pieces** map, the **Speed** graph; the same for
  the scheduler grid (`sched_grid.rs`) and the transfer-cap chart (`cap_chart.rs`). Dark mode
  repaints lists and the menu bar (`theme.rs`); check those still report their items. The custom-drawn
  Done column must still carry its value as item text. `tools/gui-drive/windows`
  (`RpUia.psm1`) reads the UI Automation tree.
- The Microsoft Store's readiness list includes keyboard and screen-reader checks
  (docs/STORE.md).

### Keyboard shortcuts

- **Accelerators:** Win32's table (`app.rs`, `CreateAcceleratorTableW`) has no duplicates
  today (Ctrl+O U N P G A F L S T, Ctrl+Shift+P, Del, Shift+Del, Enter). macOS has a test,
  `every_command_is_somewhere_and_keys_are_unique` (`cocoa/src/menu.rs`). **Win32 and GTK
  have no such test.** GTK's keys are set in `app.rs` (`set_accels_for_action`, `LIST_KEYS`).
- **Access keys (the `&` letters):** a test checks them only within each Preferences page
  (`a_pages_access_keys_differ`, `frontend/src/lang/mod.rs`). Nothing checks them **within a
  menu** in any language. English is clean on the menu bar (checked by hand), but a translation
  can give two items of one menu the same letter, and D109's strings were checked only by hand.
  The same gap holds for dialogs' buttons and labels.
- The wiki's Keyboard-shortcuts page lists all four front ends and must follow any change.

### Languages

- **The programs already ship 35 languages** (English and 34 tables; D20, D24, D26), and every
  table is complete: 1,301 of 1,301 strings. They cover Win32, GTK, macOS (the bundle declares
  `CFBundleLocalizations`), the Web UI and nox; the Windows setup has all 35 too.
- **Gaps inside those 35:**
  - The 371 **help texts** (D55, the description pane and F1) are English in every language.
  - **Plurals:** the tables have no plural forms; 39 non-comment strings take `{n}`/`{count}`. Russian,
    Polish, Czech, Arabic and others need several forms.
  - Native review is still open for hu/tr and hr/sr (PLAN).
  - The **Store listing** declares only `en-US` (`packaging/msix/AppxManifest.xml`
    `<Resources>`), so the Store may present the app as English-only.
- **Website and wiki: 5 languages** (en, de, es, fr, hu: `site/i18n/*.json`, `docs/wiki/<code>/`).
  V2.0 goal 4 already wants the wiki in the other D24 languages.
- **Cost of each language:** about 75 KB of text, about 25 KB deflated, in **every** binary
  (D26); with its help texts translated too, about 50 KB. ~60 more languages plus the 34
  tables' help texts would add about 4.5 MB to each (`rookparcel-nox` is 5.9 MB today; Q5). More
  important is the running cost: every new string must then be translated 100 times, as D109's
  63 keys were translated 34 times.
- **Not every script will just work.** Indic scripts (Hindi, Bengali, Tamil ...), Khmer,
  Myanmar and Sinhala need complex text shaping; the Win32 GUI draws much of its text by hand
  with GDI, so check those paths. New right-to-left languages (Urdu, Pashto, Sorani Kurdish,
  Uyghur) use the existing `rtl` flag. Some locale names map badly to our codes, for example
  Latin American Spanish (`es-419`) and Serbian in Latin script (`sr-Latn`). Today `sr` is
  Cyrillic.

## Track A: menu icons

Done when every menu item on Win32 and macOS 26+ that is not check-marked has an icon (or is
on a short written list of items left bare on purpose), and a test keeps it that way.

- [x] A1 **Mac (the visible gap).** In `menu.rs` `make()`, for `Item::Cmd` and `Item::Sub`, set
  an image from `symbols::command` (submenus need a symbol per `Role` or per title) **only on
  macOS 26 and later**. Earlier systems show no menu icons, and D98's 1.2 line serves them.
  Check items keep no image (the mark and an image fight). Use `images::symbol` so the PNG
  fallback still applies. First look at what AppKit itself draws for Settings, About, Hide,
  Quit on macOS 26, and use the same symbols for ours.
- [x] A2 Fill the missing commands in `symbols::command` (list above), SF Symbols 2 names only
  (the existing test checks the form, not existence; consider a macOS-only test that
  `NSImage(systemSymbolName:)` returns Some for every name).
- [x] A3 **Win32.** Add `command_icon` entries: `EXPORT_BACKUP` (an export icon; draw one if the
  set has none: the D27 bold set, `assets/`), `LOCK` → `Lock`, `SETUP_GUIDE`, `STATISTICS`,
  `WHATS_NEW`, `DONATE`, `PROFILE_NEW`, `PROFILE_SHORTCUT`, `PROFILE_FOLDER` → `OpenFolder`;
  `submenu_icon` for Export/Import, Profiles, Columns. Exit stays bare (BACKLOG records it was
  chosen). New icons need artwork in light and dark at 16/20/24/32 px (BACKLOG "UI icon coverage").
- [x] A4 Walk the Win32 context menus (torrent list, tray, Files tab, RSS, Add dialog, the
  category list's) the same way; list what is left bare and why.
- [x] A5 A test per GUI: every command in a menu has an icon or is on the allow-list. Mac's
  tree is plain data and testable anywhere; on Win32, build `main_menu()` in the window
  tests and walk it.
- [x] A6 Keep GTK menus native.
- [x] A7 Check on screen through the gui-drive tools: light, dark, 100-200 % DPI, an RTL
  language (mirrored menus may mirror bitmaps: BACKLOG).

## Track B: accessibility and shortcuts

Done when Narrator (Windows), Orca (GTK) and VoiceOver (Mac) can reach and read every control
of the main window and the main dialogs; no window has two accelerators on one key; and no
menu or dialog has two items with one access key in any of the shipped languages, all backed by tests.

### B1 Shortcut and access-key tests (start here: cheap, no decisions)

- [x] Win32: a test that the accelerator table has no repeated key+modifier set. Move the
  table into a function so the test can read it.
- [x] GTK: the same over the `set_accels_for_action` lists, including `LIST_KEYS`, and across
  actions shared between `app.` and `win.`.
- [x] **Found 2026-12-19:** `tools/lang/check_lng.py` (written for D110) already checks the
  main menu bar's menus. It finds 24 of the 34 older tables giving two items of the **Options**
  menu one access key (ar 4, tr 4, bg/el/fi/fr/hr/id/nb 3, cs/da/he/hu/it/sk/sr/sv/vi 2,
  ca/de/fa/nl/pl/ru 1): `python3 tools/lang/check_lng.py crates/frontend/lang/*.lng`. Fix them.
- [x] All languages: generalize `a_pages_access_keys_differ` to menus. Give each menu its list
  of string keys (the menu builders already name them; a shared list in `frontend` that the
  builders and the test both use is best) and assert no two items share an access key per
  language. Fix the clashes it finds in the `.lng` files. Then do the same for dialogs whose
  labels carry `&`.
- [x] Every menu command has an access key in every language. Default (a profile name)
  and Unlimited (a rate) are values in generated lists. They follow other list entries.
- [x] Keep the Keyboard-shortcuts wiki page in step (five languages).

### B2 Audit with the gui-drive tools

- [x] Add a "dump the accessibility tree" mode to each driver (`RpUia.psm1`, `rpdrive.py`,
  `rpmac.sh`). It lists every focusable element with its role, name and value, and flags those
  with an empty name. Run it over the main window, each detail tab, Preferences (every page),
  Add Torrent, Create, RSS, Properties, Setup Guide, the backup wizard.
- [x] Record the findings per GUI in this file. Fix the small ones (missing names, labels not
  linked to their fields, tab order) as found.
- [ ] Check keyboard-only use: everything reachable by Tab/arrows, visible focus, Esc closes
  dialogs.
- [ ] One pass by hand with each real screen reader, if a VM session allows audio-free use
  (Narrator and VoiceOver can be checked through their text output and caption panels).
  Use no sound (AGENTS: muted runs).

### B3 Win32 drawn views (larger; after B2 shows the scale)

- [x] Make General readable through UI Automation, keeping its layout. Check field
  navigation, Copy and Copy All while scrolling and switching torrents.
- [x] Pieces map, Speed graph, scheduler grid and cap chart: give each a name and a value
  summary ("312 of 2,048 pieces", "down 1.2 MB/s, up 80 kB/s"), like the Mac's `RPCanvas`. The
  scheduler grid also needs keyboard editing if it lacks it.
- [ ] Raise UI Automation events for the status bar's changes only if a screen reader user asks
  (live regions are noisy).

### B4 Web UI

- [x] Run an automated check (axe-core in a headless browser) over the Web UI pages; fix
  missing labels, contrast, landmarks. Keep it out of the shipped page.

## Track C: languages (D110)

The owner's direction: as many languages as we can do well. Done when waves 1 and 2 ship,
every table (old and new) has its help texts, counts read correctly in every language, and the
35 core languages remain available offline (D111).

**A language goes in when all three hold:**

1. **The systems support it:** Windows offers it as a display language or language
   interface pack, or macOS or GNOME as a UI language, so users have its fonts and locale.
2. **The translation is good:** A second model, working without the English source,
   back-translates a sample of 60 strings
   (menus, Preferences, errors, help) and flags meaning changes. A language with more than a
   few real errors after one fix round is left out rather than shipped poor, and recorded here.
3. **It renders:** text shows correctly in all three GUIs and the Web UI (C0 checks the
   scripts once; after that a language in a checked script needs no new look).

### C0 Before adding languages (prerequisites)

- [x] **Count-neutral wording (D112).** Use labels such as “Files: 3” so counts work
  without changing the translation format. Check zero, one and several items.
- [x] **Scripts:** add a test table in Devanagari (hi), one in Khmer (km), one in Myanmar
  (my) and one RTL with a new script feature (ur, Nastaliq fonts). Look at Win32's hand-drawn
  text (General tab, status bar, list cells, the toolbar's search box) on the Windows VM, GTK
  under Xvfb, and the Mac. Fix the drawing code where shaping or font fallback fails.
- [x] **Language picker:** Preferences' list at ~95 entries: sorted by own name? Grouped?
  Check it on all GUIs and the Web UI; make the English name visible beside the native one if
  it helps finding.
- [x] **Detection** (1.3.56): extend `system_languages` → code matching for `es-419` (all Latin
  American Spanish locales), `sr-Latn` (Serbian locales in Latin script; `sr` stays
  Cyrillic), `nn`, `fil` (`tl`), `ckb`, and fall back sensibly (`pa-Arab` has no table: English).
- [x] **Translation pipeline** (1.3.56: [TRANSLATING.md](../../TRANSLATING.md) and
  `tools/lang/check_lng.py`; wave 1 was translated by Codex `gpt-6.3-astra` at medium effort
  from a brief per language and reviewed by Claude, the reverse of the plan below): a script that hands one language's table (English source +
  comments) to a Claude worker and checks the result with the table tests; one worker per
  language file at a time. Write it down in `docs/HELP_TEXTS.md` or a new `docs/TRANSLATING.md`.

### C1 Finish the 35

- [x] Translate the 371 help texts (`help.<Key>=` lines) into the 34 tables, in batches by
  language, checked by the existing tests (placeholders, line breaks).
- [x] Count-neutral text in every table (D112).
- [x] Store listing: add the languages to `AppxManifest.xml` `<Resources>`; check whether the
  Store wants per-language listing text (docs/STORE.md, docs/work/msix.md). The owner uploads.
- [x] Ask for native reviewers in the release notes or an issue (hu/tr, hr/sr first).

### C2 Wave 1 (large speaker bases, strong machine translation; ~33) — done in 1.3.56

Built 2026-12-20 at the owner's word ("let's do the first batch"), **before plural forms**: the
new tables word counts the way the 34 old ones do, so C0's plural work covers all 67 at once.
How it went, for wave 2:

- Codex wrote each full table (strings and help texts, ~13-16 minutes and ~125k tokens each,
  three at a time). Claude agents back-translated a fixed 60-key sample of each blind; a table
  with 3 or more real errors was proofread whole and sampled again (sw, af, fil, ta, az: all
  passed the second sample). Then six weak keys were compared across all 33 tables.
- Mistakes that recurred across languages (check these first in wave 2): "never" dropped
  (FcProgramIn*, help.PrefCurrentPassword); "the selected seeds" read as people
  (help.MenuInitialSeeding); "gently" as "slowly" (PrefCheckGently); "Peer dl." losing
  "download"; "Postal Rook" as the chess piece; "(all)" left in English (its note was wrong,
  fixed in en.rs); bracketed access keys must be one uppercase ASCII letter; tray-menu access
  keys (now in the checker).
- At the end of wave 1, still pending: the look of each new script (C0 "Scripts"; Win32's fit tests measure every
  language's text and pass, after shortening two Malayalam labels); GTK's tests on Linux;
  native speakers' review.
- Setup: 19 of the 33 have an NSIS language (`MUI_LANGUAGE` + `strings.nsh`); es-419, az, bn,
  fil, gu, kk, kn, ml, mr, pa, sw, ta, te, ur get the English setup (Latin American Spanish gets
  Spanish). The Store manifest declares all 68; the listing CSV has all 67 descriptions.

Hindi `hi`, Bengali `bn`, Urdu `ur` (RTL), Tamil `ta`, Telugu `te`, Marathi `mr`, Gujarati
`gu`, Kannada `kn`, Malayalam `ml`, Punjabi `pa` (Gurmukhi), Malay `ms`, Filipino `fil`,
Swahili `sw`, Afrikaans `af`, Spanish (Latin America) `es-419`, Serbian (Latin) `sr-Latn`,
Lithuanian `lt`, Latvian `lv`, Estonian `et`, Slovenian `sl`, Macedonian `mk`, Albanian `sq`,
Bosnian `bs`, Belarusian `be`, Icelandic `is`, Galician `gl`, Basque `eu`, Georgian `ka`,
Armenian `hy`, Azerbaijani `az`, Kazakh `kk`, Uzbek `uz` (Latin), Norwegian Nynorsk `nn`.

### C3 Wave 2 (smaller, or harder to translate or render; ~28)

Amharic `am`, Khmer `km`, Lao `lo`, Burmese `my`, Nepali `ne`, Sinhala `si`, Odia `or`,
Assamese `as`, Mongolian `mn` (Cyrillic), Kyrgyz `ky`, Tajik `tg`, Turkmen `tk`, Tatar `tt`,
Sorani Kurdish `ckb` (RTL), Pashto `ps` (RTL), Uyghur `ug` (RTL), Welsh `cy`, Irish `ga`,
Maltese `mt`, Luxembourgish `lb`, Hausa `ha`, Yoruba `yo`, Igbo `ig`, Zulu `zu`, Xhosa `xh`,
Somali `so`, Esperanto `eo` ([GNOME supports it](https://l10n.gnome.org/teams/eo/)), Quechua `qu`. Expect several to fail criterion 2; that is fine.

#### Desktop support check

The [Microsoft language pack list](https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/available-language-packs-for-windows?view=windows-11)
includes 24 of the candidates across Windows 10 and 11. Match `ku-ARAB-IQ` to `ckb`
and `quz-PE` to Peruvian Quechua. Check OS-specific coverage before promising setup
translations. [GNOME 50](https://l10n.gnome.org/releases/gnome-50/) also qualifies
Esperanto. These 25 passed the desktop eligibility check.

Hold Burmese, Pashto and Somali at the OS check. No Windows display pack or macOS UI
translation was established for them. GNOME 50 lists Burmese at 14% and Pashto at 2%,
below its [UI support threshold](https://wiki.gnome.org/TranslationProject%282f%29LanguageCompletionStatus.html).
The [Somali team](https://l10n.gnome.org/teams/so/) has no complete desktop UI.
Keyboard input and font availability alone do not establish display language support.

#### First translation sample

The pilot uses 60 controls and help texts from 1.3.51 for each language. A second
model translated each sample back to English without the original. These are review
notes for the translators. A pilot alone does not qualify a finished table.

| Language | Recheck when preparing the full translation |
|---|---|
| Amharic | Reset became restart, export became send, the shutdown condition became a single torrent finishing, and gentle checking became slow checking. Correct and resample. |
| Khmer | Keep tags distinct from labels. |
| Lao | Use a comma to separate hosts. Keep the download direction in Peer dl. |
| Nepali | Shutdown requires every torrent to finish. Keep the low priority and peer download meanings. Correct and resample. |
| Sinhala, Odia | The resume record describes transfer progress. Recheck Peer dl. in Odia too. |
| Assamese | Stop leaves the torrent on the list. |
| Mongolian | Check Windows integration and shutdown after all torrents finish. |
| Kyrgyz | Use network headers in the cap explanation and preserve the peer download direction. |
| Tajik, Turkmen | Make the direction of Peer dl. unambiguous. |
| Tatar | Keep ratio distinct from rating. |
| Sorani Kurdish | Resume means continuing the transfer. |
| Uyghur | Keep low priority in the file check description. |
| Welsh, Irish | Check that the terminology for Preferences and standby matches the rest of the table. |
| Maltese | Gentle checking refers to giving other programs priority. |
| Luxembourgish | Check the terms used for icon packs and file selection. |
| Hausa | Protocol encryption was read as hiding data. |
| Yoruba | Automatic meeting replaced shutdown, Advanced became Progress and locking could mean closing. Correct and resample. |
| Igbo | Distinguish themes from topics and encryption from secrecy. Recheck gentle verification. |
| Zulu | Preserve the direction of peer downloads and clarify export. |
| Xhosa | Distinguish key and button in the password help. |
| Esperanto | Distinguish labels and tags. Use TTT-interfaco for the Web UI. |
| Quechua | Advanced and Preferences lost their technical meanings. Distinguish standby and hibernation, and lock and close. Correct and resample. |

Sample labels for Ethiopic, Khmer, Lao, Sinhala, Odia and Myanmar were visible in
the Windows and Mac lists, GTK Preferences and Chrome. UI Automation preserved the
full Windows label in each case. This checks rendering separately from desktop
language eligibility. The Burmese table remains on hold.

#### Second review

The corrected Amharic, Nepali, Yoruba, Igbo and Quechua samples each repeated
12 difficult labels and added 48 different entries. The Amharic shutdown and standby
help still suggested a single transfer could trigger them. The Nepali menu help
had the same problem. The full tables now require all started torrents to finish.
Igbo distinguishes encryption from hiding data. Quechua distinguishes standby from
hibernation and closing from locking.
The review compares the original and the translation alongside a blind English
back-translation. A mistranslation by the reviewer alone does not disqualify a table.

#### Final tables

All 25 eligible candidates passed the complete-table checks. Each has 1,308 UI
strings and 371 help entries. For each translated table a local Qwen model translated
60 entries back to English without access to the source. A second offline translation
with NLLB helped resolve disputed meanings. Both models made errors, particularly in
Amharic, Yoruba and Quechua. The review used the actual translated text alongside
the source, including the pilot findings. Native review remains welcome.

The final pass clarified transfer progress in Odia, backup and tray terminology
in Igbo, updating a feed in Yoruba and the connection limit in Assamese.
The Windows import guide now gives the three steps without assuming a Store profile
is always separate. The language picker keeps System Default and English first,
then sorts by the lowercased native name before adding the download marker.

### For each wave

- [x] Write each table with its help texts and count-neutral wording, checked by the tests and the
  back-translation sample (criterion 2).
- [x] Add it to `LANGUAGES` (with `rtl`), the NSIS `MUI_LANGUAGE` list where NSIS 3 has the
  language (its `Contrib/Language files`; otherwise the setup stays English for it) and
  `packaging/windows/strings.nsh`, `macos_bundle.py`'s `CFBundleLocalizations`, the Store
  manifest, the Web UI's list, and What's New's text for the release.
- [x] Measure each binary's size before and after (record in CHANGELOG); after wave 1 bring
  the numbers to the owner for Q5 (answered: D111).
- [x] Add a new language as `downloaded!` (D111), not `translated!`.
- [x] Screenshot a sample (one per script) through `tools/gui-drive/` on each GUI.

### C4 Website and wiki

- [x] Update the five current languages for the release, including download behavior,
  shortcuts and backups. Keep publication news off main until the draft is published.

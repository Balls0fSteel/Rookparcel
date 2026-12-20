# Menu icons, accessibility and shortcuts, more languages

Planned 2026-12-19_205355_1797710035 from the owner's three wishes. C2 (wave 1, 33 languages)
was built 2026-12-20 in 1.3.56; the rest is not started. Each
track stands on its own: take one, mark its checklist, and leave the others alone. Read the
"Questions for the owner" first: B3 waits on a spike and the owner's choice; C has its
direction (D110) but Q5 (binary size) is decided after wave 1.

Rules that apply to every track: the patch-version bump (AGENTS.md, D37) with each program
change; new strings go into every shipped table (`crates/frontend/lang/*.lng`, 68 today) in the same change, as
D109 did; run builds and tests with `nice -n 19`; GUI checks through `tools/gui-drive/` rather
than by taking the owner's screen.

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
  a label (`GtkModelButton` shows it only in "iconic" button rows). GNOME's guidelines also
  say not to put icons in menus. So GTK needs an owner decision, not code (Q1).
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
  - **Plurals:** the tables have no plural forms; 69 strings take `{n}`/`{count}`. Russian,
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

## Questions for the owner

1. **GTK menu icons:** leave GTK menus text only, as GTK 4 and GNOME intend (recommended), or
   build custom menu rows to show icons anyway?
2. **Mac standard items:** give our own items symbols that match AppKit's (recommended), and
   also give symbols to items AppKit leaves bare, such as Quit and the Torrent menu's toggles?
3. ~~How many languages~~ **Answered 2026-12-19 (D110):** "it's okay if we support most
   languages that we can". Track C below turns that into criteria and two waves.
4. **Website and wiki:** keep 5, or bring them up to the app's languages? Each extra language
   there means 28 wiki pages and the site's strings, kept current on every change.
   Recommended: keep 5 for now; revisit after wave 1.
5. **Binary size (new, from D110):** the tables are compiled into every binary (D26). A full
   table with its help texts is about 50 KB deflated (strings ~25 KB, help ~22 KB), so ~95
   languages add about 4.5 MB to each binary (`rookparcel-nox` is 5.9 MB today). Keep them all
   compiled in (recommended: one file stays one file, and it is still far below other clients),
   or compile in a core set and offer the rest as `.lng` downloads? **Measured after wave 1
   (2026-12-20):** the 33 new tables deflate to 1.30 MB in all (40 KB each; Indic scripts take
   three bytes a letter); the 34 older ones, still without help texts, are 0.62 MB. So wave 1
   adds 1.3 MB to every binary; their help texts would add ~0.7 MB more, wave 2 ~1.1 MB.
   **Answered 2026-12-20 ("Core set plus downloads"): D111**, built in 1.3.57. The core (English
   and the 34 older languages) stays compiled in; wave 1 and later are fetched from the
   release tag when chosen and checked against a SHA-256 in the binary (`lang/download.rs`).
   `rookparcel-nox` went from 7.28 MB to 5.95 MB.

## Track A: menu icons

Done when every menu item on Win32 and macOS 26+ that is not check-marked has an icon (or is
on a short written list of items left bare on purpose), and a test keeps it that way.

- [ ] A1 **Mac (the visible gap).** In `menu.rs` `make()`, for `Item::Cmd` and `Item::Sub`, set
  an image from `symbols::command` (submenus need a symbol per `Role` or per title) **only on
  macOS 26 and later**. Earlier systems show no menu icons, and D98's 1.2 line serves them.
  Check items keep no image (the mark and an image fight). Use `images::symbol` so the PNG
  fallback still applies. First look at what AppKit itself draws for Settings, About, Hide,
  Quit on macOS 26, and use the same symbols for ours.
- [ ] A2 Fill the missing commands in `symbols::command` (list above), SF Symbols 2 names only
  (the existing test checks the form, not existence; consider a macOS-only test that
  `NSImage(systemSymbolName:)` returns Some for every name).
- [ ] A3 **Win32.** Add `command_icon` entries: `EXPORT_BACKUP` (an export icon; draw one if the
  set has none: the D27 bold set, `assets/`), `LOCK` → `Lock`, `SETUP_GUIDE`, `STATISTICS`,
  `WHATS_NEW`, `DONATE`, `PROFILE_NEW`, `PROFILE_SHORTCUT`, `PROFILE_FOLDER` → `OpenFolder`;
  `submenu_icon` for Export/Import, Profiles, Columns. Exit stays bare (BACKLOG records it was
  chosen). New icons need artwork in light and dark at 16/20/24/32 px (BACKLOG "UI icon coverage").
- [ ] A4 Walk the Win32 context menus (torrent list, tray, Files tab, RSS, Add dialog, the
  category list's) the same way; list what is left bare and why.
- [ ] A5 A test per GUI: every command in a menu has an icon or is on the allow-list. Mac's
  tree is plain data and testable anywhere; on Win32, build `main_menu()` in the window
  tests and walk it.
- [ ] A6 GTK only if Q1 says so.
- [ ] A7 Check on screen through the gui-drive tools: light, dark, 100-200 % DPI, an RTL
  language (mirrored menus may mirror bitmaps: BACKLOG).

## Track B: accessibility and shortcuts

Done when Narrator (Windows), Orca (GTK) and VoiceOver (Mac) can reach and read every control
of the main window and the main dialogs; no window has two accelerators on one key; and no
menu or dialog has two items with one access key in any of the 35 languages, all backed by tests.

### B1 Shortcut and access-key tests (start here: cheap, no decisions)

- [ ] Win32: a test that the accelerator table has no repeated key+modifier set. Move the
  table into a function so the test can read it.
- [ ] GTK: the same over the `set_accels_for_action` lists, including `LIST_KEYS`, and across
  actions shared between `app.` and `win.`.
- [ ] **Found 2026-12-19:** `tools/lang/check_lng.py` (written for D110) already checks the
  main menu bar's menus. It finds 24 of the 34 older tables giving two items of the **Options**
  menu one access key (ar 4, tr 4, bg/el/fi/fr/hr/id/nb 3, cs/da/he/hu/it/sk/sr/sv/vi 2,
  ca/de/fa/nl/pl/ru 1): `python3 tools/lang/check_lng.py crates/frontend/lang/*.lng`. Fix them.
- [ ] All languages: generalize `a_pages_access_keys_differ` to menus. Give each menu its list
  of string keys (the menu builders already name them; a shared list in `frontend` that the
  builders and the test both use is best) and assert no two items share an access key per
  language. Fix the clashes it finds in the `.lng` files. Then do the same for dialogs whose
  labels carry `&`.
- [ ] Check that every menu item has an access key at all (a missing `&` makes Alt navigation
  skip it), in every language.
- [ ] Keep the Keyboard-shortcuts wiki page in step (five languages).

### B2 Audit with the gui-drive tools

- [ ] Add a "dump the accessibility tree" mode to each driver (`RpUia.psm1`, `rpdrive.py`,
  `rpmac.sh`). It lists every focusable element with its role, name and value, and flags those
  with an empty name. Run it over the main window, each detail tab, Preferences (every page),
  Add Torrent, Create, RSS, Properties, Setup Guide, the backup wizard.
- [ ] Record the findings per GUI in this file. Fix the small ones (missing names, labels not
  linked to their fields, tab order) as found.
- [ ] Check keyboard-only use: everything reachable by Tab/arrows, visible focus, Esc closes
  dialogs.
- [ ] One pass by hand with each real screen reader, if a VM session allows audio-free use
  (Narrator and VoiceOver can be checked through their text output and caption panels).
  Use no sound (AGENTS: muted runs).

### B3 Win32 drawn views (larger; after B2 shows the scale)

- [ ] Make the General tab readable. Options: (a) answer `WM_GETOBJECT` with a UI Automation
  provider (`IRawElementProviderSimple` and fragments) that exposes each field as a text
  element; (b) rebuild the General tab from read-only Static/Edit controls. (b) is simpler and
  gives selection and copy for free, but costs paint speed and the 2.2.1 look. Choose with the
  owner after a spike.
- [ ] Pieces map, Speed graph, scheduler grid and cap chart: give each a name and a value
  summary ("312 of 2,048 pieces", "down 1.2 MB/s, up 80 kB/s"), like the Mac's `RPCanvas`. The
  scheduler grid also needs keyboard editing if it lacks it.
- [ ] Raise UI Automation events for the status bar's changes only if a screen reader user asks
  (live regions are noisy).

### B4 Web UI

- [ ] Run an automated check (axe-core in a headless browser) over the Web UI pages; fix
  missing labels, contrast, landmarks. Keep it out of the shipped page.

## Track C: languages (D110)

The owner's direction: as many languages as we can do well. Done when waves 1 and 2 ship,
every table (old and new) has its help texts, counts read correctly in every language, and the
binary-size question (Q5) is settled.

**A language goes in when all three hold:**

1. **The systems support it:** Windows offers it as a display language or language
   interface pack, or macOS or GNOME as a UI language, so users have its fonts and locale.
2. **The translation is good:** Claude translates the table; a second model (Gemini or Codex,
   per the owner's helper notes, no personal data) back-translates a sample of 60 strings
   (menus, Preferences, errors, help) and flags meaning changes. A language with more than a
   few real errors after one fix round is left out rather than shipped poor, and recorded here.
3. **It renders:** text shows correctly in all three GUIs and the Web UI (C0 checks the
   scripts once; after that a language in a checked script needs no new look).

### C0 Before adding languages (prerequisites)

- [ ] **Plural forms first:** otherwise every new table would be redone. Design it as a new
  decision: CLDR plural categories with `Key[one]=`/`Key[few]=`/`Key[many]=`/`Key[other]=` lines
  and a small built-in rule table per language (CLDR's rules are short; no new dependency),
  or reword the 69 counted strings so no noun follows a number ("Files: 3"). Keep the `.lng`
  format readable for translators and the table tests strict (placeholders per form).
- [ ] **Scripts:** add a test table in Devanagari (hi), one in Khmer (km), one in Myanmar
  (my) and one RTL with a new script feature (ur, Nastaliq fonts). Look at Win32's hand-drawn
  text (General tab, status bar, list cells, the toolbar's search box) on the Windows VM, GTK
  under Xvfb, and the Mac. Fix the drawing code where shaping or font fallback fails.
- [ ] **Language picker:** Preferences' list at ~95 entries: sorted by own name? Grouped?
  Check it on all GUIs and the Web UI; make the English name visible beside the native one if
  it helps finding.
- [x] **Detection** (1.3.56): extend `system_languages` → code matching for `es-419` (all Latin
  American Spanish locales), `sr-Latn` (Serbian locales in Latin script; `sr` stays
  Cyrillic), `nn`, `fil` (`tl`), `ckb`, and fall back sensibly (`pa-Arab` has no table: English).
- [x] **Translation pipeline** (1.3.56: [TRANSLATING.md](../TRANSLATING.md) and
  `tools/lang/check_lng.py`; wave 1 was translated by Codex `gpt-6.3-astra` at medium effort
  from a brief per language and reviewed by Claude, the reverse of the plan below): a script that hands one language's table (English source +
  comments) to a Claude worker and checks the result with the table tests; one worker per
  language file at a time. Write it down in `docs/HELP_TEXTS.md` or a new `docs/TRANSLATING.md`.

### C1 Finish the 35

- [ ] Translate the 371 help texts (`help.<Key>=` lines) into the 34 tables, in batches by
  language, checked by the existing tests (placeholders, line breaks).
- [ ] Plural forms in the 34 tables (after C0).
- [ ] Store listing: add the languages to `AppxManifest.xml` `<Resources>`; check whether the
  Store wants per-language listing text (docs/STORE.md, docs/work/msix.md). The owner uploads.
- [ ] Ask for native reviewers in the release notes or an issue (hu/tr, hr/sr first).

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
- Not done: the look of each new script (C0 "Scripts"; Win32's fit tests measure every
  language's text and pass, after shortening two Malayalam labels); GTK's tests on Linux;
  native speakers' review.
- Setup: 20 of the 33 have an NSIS language (`MUI_LANGUAGE` + `strings.nsh`); es-419, az, bn,
  fil, gu, kk, kn, ml, mr, pa, ta, te, ur get the English setup (Latin American Spanish gets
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
Somali `so`, Esperanto `eo` (no OS support, but a long FOSS tradition: criterion 1 waived
if the owner wants it), Quechua `qu`. Expect several to fail criterion 2; that is fine.

### For each wave

- [ ] Write each table with its help texts and plural forms, checked by the tests and the
  back-translation sample (criterion 2).
- [ ] Add it to `LANGUAGES` (with `rtl`), the NSIS `MUI_LANGUAGE` list where NSIS 3 has the
  language (its `Contrib/Language files`; otherwise the setup stays English for it) and
  `packaging/windows/strings.nsh`, `macos_bundle.py`'s `CFBundleLocalizations`, the Store
  manifest, the Web UI's list, and What's New's text for the release.
- [x] Measure each binary's size before and after (record in CHANGELOG); after wave 1 bring
  the numbers to the owner for Q5 (answered: D111).
- [ ] Add a new language as `downloaded!` (D111), not `translated!`.
- [ ] Screenshot a sample (one per script) through `tools/gui-drive/` on each GUI.

### C4 Website and wiki (only if Q4 says so)

- [ ] `site/i18n/<code>.json` and `site/build.py` for each new site language;
  `docs/wiki/<code>/` per BRIEF.md. Five languages today; each new one is 28 pages to keep
  current with every change.

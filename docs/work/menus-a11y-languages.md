# Menu icons, accessibility and shortcuts, more languages

Planned 2026-12-19_205355_1797710035 from the owner's three wishes. Nothing is built yet. Each
track stands on its own: take one, mark its checklist, and leave the others alone. Read the
"Questions for the owner" before starting tracks B3 or C, which need the owner's answers.

Rules that apply to every track: the patch-version bump (AGENTS.md, D37) with each program
change; new strings go into all 35 tables (`crates/frontend/lang/*.lng`) in the same change, as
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
  (D26). 65 more would add about 1.6 MB to each (`rookparcel-nox` is 5.9 MB today). More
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
3. **How many languages:** (a) finish the 35 first: help texts, plurals, Store listing
   (recommended before growing); (b) add a second tier of about 20-30 widely used languages
   (list below); (c) go to ~100. With (b) or (c), may a new feature ship with English plus
   machine translations done in the same change, as now, with no native check?
4. **Website and wiki:** keep 5, or bring them up to the app's 35? Each extra language there
   means 28 wiki pages and the site's strings, kept current on every change.

A possible second tier (more than ~10 M speakers each, with Windows, macOS and GNOME support):
Hindi, Bengali, Urdu (RTL), Malay, Filipino, Swahili, Tamil, Telugu, Marathi, Gujarati,
Punjabi (Gurmukhi), Kannada, Malayalam, Lithuanian, Latvian, Estonian, Slovenian, Belarusian,
Kazakh, Uzbek, Azerbaijani, Georgian, Armenian, Galician, Basque, Albanian, Macedonian,
Bosnian, Spanish (Latin America), Serbian (Latin), Afrikaans, Amharic, Khmer, Nepali,
Mongolian, Icelandic, Welsh, Esperanto.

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

## Track C: languages (after the owner answers Q3 and Q4)

Done when the chosen languages are complete and tested, and the cost of keeping them is written
down.

### C1 Finish the 35 (recommended first)

- [ ] Translate the 371 help texts (`help.<Key>=` lines) into the 34 tables, with Claude workers
  in batches by language, checked by the existing table tests (placeholders, line breaks).
- [ ] Plural forms: design first (a new decision). Options: CLDR plural categories with
  `Key[one]=`/`Key[few]=`/`Key[other]=` lines and a small built-in rule table per language,
  or rewording the 69 strings to avoid counts next to nouns ("Files: 3"). Measure the size.
- [ ] Store listing: add the 35 languages to `AppxManifest.xml` `<Resources>`, check whether
  the Store wants per-language listing text (docs/STORE.md, docs/work/msix.md). The owner
  uploads.
- [ ] Ask for native reviewers in the release notes or an issue (hu/tr, hr/sr first).

### C2 More languages (if chosen)

- [ ] Write down the decision (next free number: D110): which languages, and the rule for new
  strings (all languages in the same change, or English first with a later batch).
- [ ] Before adding many: a pseudo-locale pass already exists (`pseudo_keeps_placeholders_and_mnemonics`);
  add one long and one complex-script test language and look at Win32's hand-drawn text
  (General tab, status bar, list cells) on the Windows VM with a Devanagari and a Khmer table.
- [ ] Measure the binary size per added table; if 100 languages is chosen, consider keeping
  a smaller set compiled in and the rest as downloadable `.lng` files. D26 chose
  compiled-in tables, so this needs a new decision.
- [ ] Add to `LANGUAGES` (sorted list in Preferences still readable at 100?), the language
  detection mapping (`system_languages` → our codes, e.g. `es-419`, `sr-Latn`), the NSIS
  `MUI_LANGUAGE` list (NSIS has no strings for some languages: fall back to English there),
  `macos_bundle.py`'s `CFBundleLocalizations`, the Web UI's list, and What's New.
- [ ] Translate with Claude workers, a batch of languages per worker, one language file per
  worker at a time (never two workers on one file). Check every table with the existing tests.

### C3 Website and wiki (if chosen)

- [ ] `site/i18n/<code>.json` and `site/build.py` for each new site language;
  `docs/wiki/<code>/` per BRIEF.md. Five languages today; each new one is 28 pages to keep
  current with every change.

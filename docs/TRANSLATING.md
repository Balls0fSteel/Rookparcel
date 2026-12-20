# Translating Rookparcel

Rookparcel's texts are string tables shared by the Windows, GTK and Mac programs, the Web UI and
`rookparcel-nox` (D20, D26). English is the source; every other language is one file,
`crates/frontend/lang/<code>.lng`. English and the 34 languages from before D110 are compiled
into every binary; every later one is downloaded from the repository at the release's tag when
it is chosen, and checked against the SHA-256 the binary carries (D111). See D24, D110 and D111
in [DECISIONS.md](DECISIONS.md) and the [release review](work/done/menus-a11y-languages.md)
for the selection criteria and test results.

## The file

```text
# Rookparcel string table: <its own name> (<code>), translated from en.lng.
# Key=Text; en.lng has the notes on each text.
StatusError=...
...
help.PrefUiLanguage=...
```

- One `Key=Text` line per key, in `en.lng`'s order: first the strings, then the `help.<Key>`
  lines. No other comments. UTF-8, no BOM.
- `\n` is a line break and `\\` a backslash. A text never starts or ends with a space.
- `en.lng` is written from `crates/frontend/src/lang/en.rs`: never edit it by hand. Its `#`
  comments explain what each text is and where it shows. Read them.

## Rules (the tests enforce the first group)

- **Placeholders** such as `{name}`, `{count}`, `{percent}` stay exactly as they are, all of them,
  in any order the sentence needs.
- **Line breaks:** as many `\n` as the English text.
- **Access keys:** `&` marks the next character as the Alt key (`&&` is a literal `&`). A text
  has one exactly when the English has one, on a letter or digit:
  - Latin, Cyrillic, Greek, Georgian, Armenian and Arabic-script languages put `&` before a
    letter of their own text, as `de`, `ru`, `ar` do.
  - Scripts that keyboards seldom type letter by letter in menus (Chinese, Japanese, Korean,
    Thai, and the Indic scripts: Hindi, Bengali, Tamil, Telugu, Marathi, Gujarati, Kannada,
    Malayalam, Punjabi) keep the English letter in brackets at the end, before any `...`:
    `फ़ाइल(&F)`, `टोरेंट जोड़ें(&A)...`. The letter in brackets is one ASCII letter or digit,
    upper case (`(&M)` for µTorrent): the Web UI removes `(&F)` only in that form.
  - Within one menu, and within one Preferences page (keys `Pref<Page>...`), no two texts may
    share an access key. The tray menu reuses File's items with Show or Hide, Start All, Stop
    All and the two limits, so those must differ from each other too. The checker and Rust
    tests share the [menu and dialog groups](../crates/frontend/src/lang/access_keys.txt).
    Keep the groups in sync when changing a menu or dialog.
- A text that ends in `:` or `...` in English ends the same way (`：` and `…` also pass).
- **Help texts** (`help.` lines) have no `&` and no placeholders. Where they name a control or
  menu item, use that item's text from this same file (without its `&`).

And by judgement:

- **Keep as they are:** Rookparcel, µTorrent, qBittorrent, BitTorrent, Windows, macOS, Linux,
  GTK, `[S]`, `[F]`, file names, settings names in `code` style, units such as kB/s, MB, GiB.
- **BitTorrent words** (torrent, seed, seeding, peer, tracker, magnet link, DHT, piece): use
  the terms that the language's translations of qBittorrent and Transmission use. Where those
  keep the English word, keep it.
- **Tone:** short, neutral, the way the operating system's own menus and buttons in that
  language say it ("Settings", "Cancel", "Open").
- **Counts (D112).** Write a single translation that works with 0, 1, 2 and 100000.
  Use labels such as "Files: {count}" or "Add from backup? (Torrents: {count})"
  where a sentence would need different plural forms. Check `{added}`, `{skipped}`,
  `{shown}` and `{secs}` as well. This applies to screen reader summaries too.
- **Width:** the Windows dialogs have fixed layouts; stay close to the English length where the
  language allows.

## Checking

```bash
python3 tools/lang/check_lng.py --strict-order --help-required crates/frontend/lang/<code>.lng
```

It applies the rules above without a build. Then the Rust tests (`cargo nextest run -p
rookparcel-frontend lang::`) check every shipped table, once the language is in `LANGUAGES`.

## Adding a language

1. Write `crates/frontend/lang/<code>.lng` and pass the checker.
2. Add it to `LANGUAGES` (`crates/frontend/src/lang/mod.rs`, sorted by code) as
   `downloaded!` (D111: new languages are not compiled in; `translated!` is the core set), with
   `rtl` for right-to-left scripts (and the RTL list in `every_table_is_shipped_and_complete`),
   and teach `canonical()` any locale names that should find it. Fixing a downloaded table
   after a release changes its hash: the fix reaches users with the next release.
3. The Windows setup: `packaging/windows/rookparcel.nsi` (`MUI_LANGUAGE`, where NSIS has the
   language) and `packaging/windows/strings.nsh`.
4. The Mac bundle lists `lang/*.lng` by itself (`.github/scripts/macos_bundle.py`); the Store
   manifest (`packaging/msix/AppxManifest.xml`) and Store listing
   (`packaging/msix/listing/descriptions.csv`) need matching language tags. Run
   `.github/scripts/test_windows_languages.py` and `.github/scripts/test_macos_bundle.py`.
5. Update the list and counts in What's New, the README and the five wiki FAQs.
6. Check each script in every GUI for shaping, fonts and text direction. Exercise the
   [Web UI picker](../tools/gui-drive/web/README.md#downloaded-languages) with `--all-languages`.

## Machine translation (D20, D110)

The tables are translated by AI workers from `en.lng`, one language per worker, each checked by
the checker and the tests. Before a new language ships, a second model translates a sample of
its texts back to English to catch changed meanings. Native speakers' corrections are welcome
and win over the machine's.

# Peer countries plan (issue #4, D82 proposed)

Planned 2026-11-30_140432_1796043872; **built in 1.2.83** (2026-11-30_151111_1796047871; D82 approved). As built: no Country column (the flag sits in the IP cell, all four front ends); the Web UI serves three strips (`/flags-16x12.png`, `-24x18`, `-32x24`); `ROOKPARCEL_GEOIP_DEMO` makes any program use the demo table (for GUI checks against a mock engine). The design below is the plan as written. The owner's choices of 2026-11-30: the IP-to-country database is downloaded when the user turns the feature on (not bundled: DB-IP's country data packed would add an estimated 2-3 MB to each ~6.4 MB binary), and the feature is off by default. The Peers tab of every program (Windows, GTK, macOS, Web UI) shows a flag before the address and a Country column (ISO code); the qBittorrent API fills `country_code` and `country`. Lookups stay on the machine; no address is sent anywhere, and there is no reverse DNS.

Issue #4's other points (Downloaded and Added On columns, the header's column menu) were already there; the Windows menu did not open and was fixed in 1.2.82.

## Design

### B1. Database module: `crates/frontend/src/geoip.rs` (new)

Model it on `frontend::ip_filter_list` (D75), which already has the right shape: settings-dir cache, `INFO_FILE`, gzip with `MAX_INFLATED`, a worker thread with a swappable fetcher, waiting on `rookparcel_core::fetch::held` (D70), and fetching through the session proxy with `core::net::fetch::http_get`.

**Source.** DB-IP IP to Country Lite (CC BY 4.0), `https://download.db-ip.com/free/dbip-country-lite-YYYY-MM.csv.gz`.
- Try the current month first, then fall back to the previous month on a 404.
- The URL is fixed in code and not a user setting, so it does not become a security field.
- https only, no downgrade on redirects. Caps: about 32 MiB compressed, 256 MiB inflated.

**Validation (D66/D75 style).** Data only.
- Each line must be `start,end,CC`, where start and end are the same address family, `start <= end`, and `CC` is two ASCII uppercase letters or `ZZ`.
- Rows must be sorted and must not overlap.
- If more than a small share of lines is invalid, refuse the whole file and keep the last good cache.

**Packed table.** Not `IpFilter`, whose BTreeMap costs too much for about 10^6 ranges.
- IPv4: `Vec<u32>` of range starts plus `Vec<u8>` country indices, with adjacent equal ranges merged.
- IPv6: `Vec<u64>` of /64 prefixes plus `Vec<u8>`.
- Country index points into a fixed ISO 3166 table of about 250 codes with English names. That table is also used by the shim.
- Lookup is a binary search.
- After a good fetch, write the packed form to `geoip.bin` (with a magic number and version) so a later start loads without parsing CSV. Read `geoip.bin` through the same bounds checks.

**Refresh and lifetime.**
- Load the cache at start if it exists.
- Refresh when the cached month is older than the current month, at most once a day, with an hour's wait after a failure.
- Only while the option is on. Turning it off drops the table from memory and keeps the files.

**API (mirrors `IpFilterList`).**
- `GeoIp::new(settings_dir, enabled)`, `configure(enabled)`, `tick(proxy) -> Vec<String>` (log lines), `status()`.
- `handle() -> Option<Arc<CountryTable>>`.
- `CountryTable::lookup(IpAddr) -> Option<Country>`.
- Return `None` for LAN, loopback, link-local and unknown addresses, and for web seeds.

**Tests.** Parser refusals, merging, IPv4/IPv6 lookup edges, round trip of the packed file, a corrupt cache, month fallback with a mock fetcher, and "never fetches while off".

**Option.** `peers.resolve_country` (bool, default false) in `GuiOptions` (`crates/frontend/src/options.rs:19`, load/save around :162/:230).

### B2. Shared peer model: `crates/frontend/src/detail.rs`

- Add a `Country` column at the **end** of `PEER_COLUMNS` (:1048).
  - The peer sort pref is stored by column index (`ui.peers_sort`, :116; `sort_from_pref`), so appending keeps saved sorts valid.
  - Show it only while the option is on. `Tab::Peers.columns()` returns the shorter set when off; check that `sort_from_pref_of` rejects an out-of-range index.
- `Detail::set_country_table(Option<Arc<CountryTable>>)`.
- `set_peers` (:650) resolves once per peer into a parallel `Vec<Option<u8>>`.
- `peer_cell` gives the ISO code. `peer_cmp` sorts by code, with unknown last.
- Add `Detail::peer_country(row) -> Option<Country>` so the GUIs can draw the flag in the IP cell, as µTorrent does.
- Update the tests at `detail.rs:1505` and `crates/nox/src/webui/native.rs:1422`.

**No remote-protocol change (`PROTOCOL` stays 21).** Every program resolves from `ip` with its own table:
- nox does it for the Web UI and the shim.
- The Win32 host does it for a Web UI it serves.
- A remote GUI uses its own cache, fetched on its own machine.

### B3. Flag artwork

- Source: lipis `flag-icons` (MIT) SVGs, 4:3.
- Rasterise with the existing sharp pipeline (see the memory note on its path under Strata/harness) into atlases at 16×12, 24×18 and 32×24 (100/150/200 %). Add a 1-px neutral border so white flags read on white.
- Store under `assets/flags/` with a `manifest.json` (code → atlas index) and a build script beside `assets/ui-icon-explorations/build.cjs`.
- Embed with `include_bytes!` in `crates/frontend/src/icons.rs`, next to `bold_png!`. Expected size is tens of KB, which needs to be measured and recorded.
- Flag emoji are not used: Windows shows them as letters.

### B4. Per platform

The hosts own a `GeoIp` beside their `IpFilterList`, tick it in the same once-a-second tick, and pass `handle()` to `Detail`.

**Win32** (`crates/win32/src/`):
- Give the Peers list view an image list from the flag atlas at the current DPI, and rebuild it on DPI change as the other lists do.
- Set `iImage` for column 0 in the `LVN_GETDISPINFOW` handler (`app.rs:8573`). Trackers already does this.
- Add a new Peers right-click menu in `on_context_menu` (`app.rs:4663`) with a checked **Resolve Countries** item (µTorrent's "Resolve IPs" spot).
- Add a check box in `preferences.rs` (UI Settings, Display group, :1206) with the DB-IP attribution link (SysLink) and the status line from `status()`.

**GTK** (`crates/gtk/src/`):
- Generalise `CellIcon` (`table.rs:110`) from `StateIcon` to a texture source, so `Table::with_icon` can draw flags in the Peers table (`detail.rs:124`).
- Add a Peers popover menu with the same check action.
- The preference comes from `pref_pages.rs` automatically, once the checkbox is added to the UI page (:625).

**macOS** (`crates/cocoa/src/`):
- Use `CellValue::IconText(Some(NSImage), ip)` in `detail/tables.rs:117`, with an `NSImage` holding @1x and @2x reps from the atlas.
- Add a Peers `NSMenu` with a **Resolve Countries** item.
- The preference comes from `pref_pages` as on GTK.

**Web UI** (`crates/nox/src/webui/`):
- Serve `flags.png` (24×18 atlas, scaled by CSS for HiDPI) as a same-origin `StaticFile` (`api.rs:63-66`). The CSP is `default-src 'self'`, so `data:` URIs are blocked.
- Peer rows from `native.rs:787` carry the country index.
- `tableView` (`app.js:2058`) draws a sprite span before the IP for the Peers tab.
- Add a Peers right-click menu and the preference checkbox. It is a plain option, not a security field, because it changes no fetch target.
- Show "IP Geolocation by DB-IP" as a link in the Peers tab while it is on. The licence requires this on web pages that show the results.

**qBittorrent shim** (`api.rs`):
- `peer_fields` (:1560) fills `country_code` (lowercase, as qBittorrent does) and `country` (the English name).
- `app/preferences` reads and writes `resolve_peer_countries`, mapped to the option.
- Keep `show_flags: true`, and update `crates/nox/tests/webui.rs:2504` accordingly.

**nox**: owns a `GeoIp` in its run loop and logs its lines to stdout and the Logger.

### B5. Strings, notices, decision, version

- New `en.rs` keys:
  - Resolve Countries
  - Show peer countries (downloads a database from DB-IP)
  - IP Geolocation by DB-IP
  - Country column title
  - Status texts

  Add them to all 34 `.lng` files (machine translations, as before). Country names are not translated: the column shows the ISO code. A tooltip with a name is a BACKLOG item; Win32 `GetGeoInfoEx`, `NSLocale` and `Intl.DisplayNames` could provide it later.
- `THIRD-PARTY-NOTICES.md`: new sections for flag-icons (MIT) and DB-IP data (CC BY 4.0, downloaded at run time, not shipped).
- `docs/DECISIONS.md`: **D82**, covering:
  - the data source and why it is downloaded rather than bundled (an estimated 2-3 MB per binary)
  - off by default
  - the fixed URL
  - the validation rules
  - local lookups only, with no IP sent anywhere
  - no reverse DNS
- Updates to `PLAN.md` / `CHANGELOG.md` (timestamped), and BACKLOG hand checks per platform.
- Patch bump (`Cargo.toml` `[workspace.package] version` and `crates/win32/res/rookparcel.exe.manifest`).
- Release notes, and the wiki in 5 languages.

## Order of work

1. B1 + B2 + B3: frontend and assets only, testable headless.
2. B4 per platform: Win32, Web UI + shim, GTK and macOS are independent once B1-B3 have landed. Only one owner edits `en.rs` and the `.lng` files.
3. B5, then the release.

## Verification

- `cargo test --workspace` (geoip unit tests with a mock fetcher and a fixture CSV; detail and nox webui tests: `sync/torrentPeers` country fields, the `resolve_peer_countries` round trip).
- Win32 `--demo` on the hidden desktop with fixed public peer IPs and a fixture `geoip.bin`: the Peers tab at 100/150/200 %, the menu, Preferences.
- Web UI with a mock nox in a browser: flags, the attribution link, the menu, no CSP errors, dark theme.
- GTK on the Xubuntu VM (mock nox, `--remote`); macOS on a Mac.
- One real fetch with a scratch profile: download, cache files, a restart without refetching; off means no further fetch.
- Binary sizes before and after in CHANGELOG.

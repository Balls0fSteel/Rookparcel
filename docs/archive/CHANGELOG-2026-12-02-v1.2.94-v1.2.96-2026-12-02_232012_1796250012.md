# Changelog archive: 2026-12-02 (1.2.94 to 1.2.96)

Moved verbatim from the root `CHANGELOG.md` on 2026-12-02_232012_1796250012. Links and paths keep their original repository-root context.

## 2026-12-02_073759_1796193479: 1.2.96, the release's security review and its two fixes

- **The owner asked** to plan the release and carry it out. RELEASING.md and the per-release security review first: a fresh reviewer read `v1.2.81..HEAD` (crates and the mirror workflow) for what an attacker controls; SECURITY-REVIEW.md "Release 1.2.96" has the findings and what was judged fine. No critical or high.
- **Medium, fixed:** `geoip-mirror.yml` gave `GH_TOKEN` with `contents: write` to the whole job, the cargo build of the checker (every dependency's build script) included, and checkout kept the token in `.git/config`. Now two jobs: `fetch` (read-only token, `persist-credentials: false`) downloads, builds and checks, and hands the files over as an artifact; `publish` has the write token and runs only `gh`.
- **Low, fixed:** with the 4 MiB uTP window (D85) each accepted socket could hold 4 MiB of out-of-order data before any BitTorrent handshake (about 400 sockets at the default limit: 1.6 GB). A socket now starts at libtorrent's 1 MiB and grows to 4 MiB once the application has read 1 MiB from it in order. `-RP1015-` was never published, so the peer ID stays.
- **Release texts:** `docs/releases/1.2.96.md` sums up 1.2.82-1.2.96 for users of 1.2.81 (none of them was published); README and the wiki name 1.2.96.

## 2026-12-02_065958_1796191198: 1.2.95, a GitHub mirror of the country list as a fallback (D89)

- **The owner asked** for the country data to be mirrored ("i swear it won't work for some by default ... do it as a fallback"). The flags were never at risk (embedded in each binary); DB-IP's download was the one outside dependency.
- **Built (D89):** `.github/workflows/geoip-mirror.yml`, daily: this month's and last month's file missing from the release `geoip` (pre-release, tag not a version) is downloaded from DB-IP, read whole by `crates/frontend/examples/geoip_check.rs` (the programs' `parse_csv`, at least 100,000 ranges, DB-IP's file name) and uploaded unchanged; the three newest months stay. `geoip::fetch_month` tries `Source::DbIp`, then `Source::Mirror` when DB-IP fails or answers with no list; "not found" from either moves to the month before. Help text and THIRD-PARTY-NOTICES name the mirror; the release notes carry DB-IP's attribution.
- **Checked:** the checker on DB-IP's real 2026-12 and 2026-11 files (711,085 and 732,642 ranges, about 4.5 MB each) and refusing a renamed and a truncated one; a test of the source order; the updater already downloads GitHub release files through the same `http_get` (redirects to GitHub's file host).
- **Tried after the push (the owner: "try it in a build after, like the main is unreachable"):** the first run of "GeoIP mirror" (run 46822348544) downloaded both months from DB-IP on GitHub's runner, read them (711,085 and 732,642 ranges) and made the `geoip` pre-release with the two files; 1.2.81 stays "Latest". A release `rookparcel-nox` behind a local CONNECT proxy that refuses `*.db-ip.com` (scratch state, loopback listen, peers through the proxy): with peer countries turned on through the API, the proxy logged `download.db-ip.com:443 blocked`, then `github.com` and `release-assets.githubusercontent.com` tunnelled, and the daemon logged "Peer countries: 711085 address ranges from DB-IP (2026-12)" and wrote `geoip.bin` (4.9 MB). CI, FreeBSD and Fuzz green for `5e0e1c9d`, the first CI of 1.2.82-1.2.95.

## 2026-12-02_054308_1796186588: 1.2.94, the release review of 1.2.82-1.2.93 and its fixes

- **The owner asked** for a check of the new code before the release ("We have to make sure the release is solid"), then to note the findings and fix them all. Five parallel reviewers each read one area of `v1.2.81..35714c1d`; every finding was checked against the source. The list: BACKLOG "Release review 1.2.93".
- **Blocker:** the Mac menu tests of 1.2.89 called the macOS-only `detail` module, so `cargo test --workspace` no longer compiled on Windows, Linux or FreeBSD. None of the 23 commits had been through CI. Gated to macOS.
- **Fixed:** a seed under check ranked 0 by `seed_rank` (its fresh picker knows no piece) and was paused for queued seeds while a seed limit bound; it now ranks as a seed. GeoIP never fetched a new month's list in a running process; no longer re-fetches last month's list it holds while this month's is not out; an off/on during a fetch waits for it instead of starting a second. Auto-scrape now stops for `session_halted()` (a network-rule hold), not only a pause. The check takes file stamps outside the check-point lock; a continued check reports its real count at once. An IPv6 range starting in the previous range's last /64 is trimmed, not dropped. Win32's Show Piece Bars keeps the other Files columns' widths. `nox <torrent>` adds get the per-torrent upload slots. `changed_status`'s doc line is back.
- **Not changed:** Linux's 208 KiB UDP buffer cap without raised `rmem_max` (the log shows the granted size); the Web UI's Peers context menu replacing the browser's.
- **Problems:** a Python edit inserted at the top of a CRLF file (`rfind("

")` found nothing); redone with line endings normalised.

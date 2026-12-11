# Changelog archive: 1.2.152 and 1.3.0

Moved verbatim from the root CHANGELOG.md on 2026-12-11_012139_1796948499. Paths are relative to the repository root.

## 2026-12-09_224755_1796852875: 1.3.0 instead of 1.2.152; kept lines for dropped platforms (D98)

- **The owner:** "come up with a way for dropping unsupported platforms ... we could still give
  them security release for example, until its totally end of life", then "Yes, make it 1.3.0".
  The release prepared as 1.2.152 (not tagged) is 1.3.0: dropping a platform bumps the minor
  version, and macOS 11-15 keep the 1.2 line for `Rookparcel.app` (1.2.153 from
  `release/1.2`, cut at `v1.2.147`).
- **Update check:** `update.txt`'s `stable-<program>-below-<floor>=` (`update::Manifest::parse_for`,
  `update::set_platform`; the Mac app reports `macos-app` and its macOS version). The site build
  writes the line from its `HELD` table once the main line is past it, and the home and download
  pages point macOS 11-15 to it (four translations). Copies older than 1.3.0 and 1.2.153 read
  only `stable=`.
- Docs: D98, WEBSITE.md's contract, RELEASING.md "Dropping a platform", the notes
  (docs/releases/1.3.0.md), the wiki's install page (five languages), the site news.
- **Validation:** frontend update tests (12, one new), site tests (43, two new), a strict site
  build against the real releases plus simulated 1.3.0 and 1.2.153 (`stable-macos-app-below-26=1.2.153`,
  the pages' links in every language).

## 2026-12-09_223645_1796852205: 1.2.152, the release: Port and Peer dl. columns, the Trackers tab's peer sources, the Mac in the system look

- **Release text:** docs/releases/1.2.152.md (1.2.148-1.2.152; macOS 15 and older keep 1.2.147,
  as D95 chose), the Flatpak metainfo, the version lines of the README and the wiki;
  docs/SECURITY-REVIEW.md "Release 1.2.152". The wiki's icon-pack pages no longer say 1.2.100
  is unpublished (in all five languages).

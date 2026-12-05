# Changelog archive: 1.2.127-1.2.128

Moved verbatim from the root changelog on 2026-12-05_090050_1796457650.

## 2026-12-04_170906_1796400546: 1.2.128, the 1.2.127 review's open items

- **Add Torrent's re-entrant state (soundness):** `SetWindowPos` and `layout` send
  `WM_GETMINMAXINFO` and `WM_SIZE` back into the dialog procedure, which derived a second
  `&mut State` while the resize code held one. The sizing fields (`base`, `rects`, `min`,
  `min_at_open`, `rescaling`, `cut`) are now `Cell`/`RefCell`; the resize path and those two
  messages use `&State`, and `layout` works on a copy of the rects. Behaviour unchanged.
- **Workflow tokens:** `fuzz.yml`, `ci.yml`, `freebsd.yml` and `macos-gate8.yml` run with
  `permissions: contents: read` (none of them writes back; the Docker job only loads its image).
- Win32 207 tests (both rescale tests among them), clippy `-D warnings`.

## 2026-12-04_162232_1796397752: 1.2.127 released; the release review's two Low findings fixed

- **Release 1.2.127** (1.2.103-1.2.126 unpublished): notes in
  [docs/releases/1.2.127.md](docs/releases/1.2.127.md).
- **Security review** ([SECURITY-REVIEW.md](docs/SECURITY-REVIEW.md#release-12127-since-v12102)):
  nothing critical, high or medium. Fixed: the v2 path budget now charges what the file storage
  really holds per directory (`2 * len + 64`, about half the earlier ceiling); the cursor depth
  for tooltips no longer slices past a smaller mask, which would have aborted the GUI. Open in
  the backlog: Add Torrent's re-entrant `&mut State` (soundness) and `fuzz.yml` permissions.
- Core metainfo 179 tests, Win32 207 tests, clippy `-D warnings`.

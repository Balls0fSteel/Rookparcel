## 2026-12-11_230406_1797026646: 1.3.21 published

- **Published:** <https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.21> (17 files,
  `SHA256SUMS` checked), the container image `:1.3.21` and `:latest`, the website's news
  entry, `update.txt` at `stable=1.3.21`, and the GitHub wiki (65 pages, five languages).
- **Tried before publishing:** the macOS dmg (universal, signed ad hoc, `LSMinimumSystemVersion`
  26.0, `--version` 1.3.21) and nox tarball here; the release job's Mac and AppImage start
  pictures; the Linux aarch64 tarball and both AppImages (Ubuntu VM: `--version`, and the GTK
  AppImage started over a 1.3.3 settings file showed What's New); the Windows zip on the ARM64
  VM (nox `--version`, the GUI over a 1.3.3 settings file showed What's New). The installer was
  checked by the release job only; Docker by its build and start in the job.
- **Note:** What's New names the internal versions (New in version 1.3.16, 1.3.15, ...), which
  were never released on their own, as the wiki's "New in" markers do (D37).

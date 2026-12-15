# Scoop

`bucket/rookparcel.json` installs the portable zip. Status and open steps:
[docs/work/winget-scoop.md](../../docs/work/winget-scoop.md).

- **Where it goes:** the [Extras](https://github.com/ScoopInstaller/Extras) bucket asks for at
  least 100 stars and/or 50 forks (its package request form), so until then the manifest lives in
  a bucket of our own: a small repository with `bucket/rookparcel.json` (this repository is
  ~90 MB, and Scoop clones a bucket whole): [Balls0fSteel/scoop-rookparcel](https://github.com/Balls0fSteel/scoop-rookparcel).
  Users run:

  ```powershell
  scoop bucket add rookparcel https://github.com/Balls0fSteel/scoop-rookparcel
  scoop install rookparcel/rookparcel
  ```

- **Settings:** not portable (no `rookparcel.ini`, no `persist`): settings and torrents are in
  `%APPDATA%\Rookparcel`, the same place as the setup's and the zip's, so switching between them
  keeps everything and `scoop update` never touches them.
- **Programs:** a Start menu shortcut for `rookparcel.exe`; `rookparcel-nox` on `PATH`.
- **Associations** are the app's (Preferences > General). They name the path Rookparcel was started
  from; Scoop's shortcut starts it from `apps\rookparcel\current`, which stays valid across updates.
  The manifest's `uninstaller` runs `current\rookparcel.exe --unregister` on `scoop uninstall`, so
  none is left pointing at a deleted exe.
- **Updates:** `checkver` reads the latest GitHub release (the macOS 11-15 line is published
  without the "latest" mark), and `autoupdate` takes the hash from the release's `SHA256SUMS`.
  In the bucket repository, the [BucketTemplate](https://github.com/ScoopInstaller/BucketTemplate)
  `excavator.yml` workflow runs Scoop's checker on a schedule and commits new versions.

Check a change on Windows with `scoop install .\packaging\scoop\bucket\rookparcel.json`, and
the update path with Scoop's `bin\checkver.ps1 -Dir packaging\scoop\bucket -Update` (in Scoop's
own folder, `~\scoop\apps\scoop\current`).

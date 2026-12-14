# Microsoft Store validation

**Goal** — a free x64 GUI package that can share the setup client's library
without losing files or allowing concurrent writers (D46). See the
[release checklist](../STORE.md) and [build and test commands](../../packaging/msix/README.md).

## 1.3.32 prototype on Windows 11

- [x] Built the x64 GUI under Windows 11 ARM64 (build 26100), using Windows'
  x64 emulation, Windows SDK MakeAppx and SignTool. Development identity only.
  No Store credentials or additional virtualization capability. Also checked
  the unsigned package path with a mock identity and verified the manifest.
- [x] Verified signatures and running process package identity. The desktop
  activation API launched a named profile with the packaged and regular
  clients in both orders. The test creates a settings file first. The session
  files are new. The default profile and system defaults are untouched.
- [x] Checked the loopback Web UI login, magnet and file arguments, second
  writer exclusion, settings, resume journal and metadata visible outside
  the package. A small library uses `state/resume.log` until compaction.
- [x] Completed a 2 MiB loopback download. Repeated with a capped local
  seed and interrupted it in the packaged client. The ordinary client resumed
  at 11.7% with TCP and 17.2% with uTP. The upgraded package started hidden
  with `--minimized` and served the Web UI.
- [x] Installed 1.3.32.0, upgraded to 1.3.32.1 and removed it. These are
  test revisions of one binary. The unpackaged client retained all three
  torrents and the downloaded file matched its original SHA-256.
- [x] Win32 nextest passed in both Store and ordinary modes, 229 tests each
  with three skipped per run. Shared frontend passed 600 tests on macOS,
  three skipped. Windows cross-check and Store Clippy passed.

## Still needed for release

- [ ] Repeat on Windows 10 and native x64. Test a clean default profile,
  actual setup installation and removal in both orders, new named profiles,
  journal compaction, settings replacements and switching between releases.
- [ ] Open a file in Explorer and a magnet in a browser with the GUI closed
  and running. Check real login startup and Windows settings. The automated
  test uses explicit activation arguments and checks the installed manifest.
- [ ] Check the firewall prompt, inbound traffic, port mapping, other drives,
  network shares, remote mode, Auto Shutdown and keyboard and screen reader
  use. Run the Windows App Certification Kit on the release candidate.
- [ ] Verify Store identity packaging, privacy, licensing, donations, localised
  listings and reviewer instructions with the owner before submission.

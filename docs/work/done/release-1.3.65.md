# Rookparcel 1.3.65

Publish the [1.3.61–1.3.65 changes](../../releases/1.3.65.md) and check the downloads, update feed, wiki and container images.

- [x] Confirm the reviewed libtorrent versions (2.0.16 and 2.1.3), the workspace, Windows and Flatpak versions and the 43 successful jobs on `39437fa6`.
- [x] Push the annotated tag `v1.3.65` for that commit. [Release workflow](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52180627642).
- [x] Verify the draft, packages and container images.
- [x] Publish the stable release, website news and five wiki editions.
- [x] Verify the public downloads, update feed and Docker latest. Record the status of separate stores.

## Package verification

The [tag](https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.3.65) stayed on `39437fa6`. The Release workflow passed 17 jobs and stopped before the draft because the packer expected 24 state icons. The power icon is number 25. [CI on the packaging fix](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52181997491) produced both ZIPs from unchanged artwork. The copies matched local generation byte for byte, including all eight state power images. Assembled the draft from those packs and the original 17 tagged files. Downloaded it again and compared all files, GitHub digests, SHA256SUMS, release text and container digest.

- Windows ARM64 and x64 upgrades from 1.3.60 matched both portable executables. The x64 silent uninstall succeeded on retry. The existing profile stayed intact.
- Verified the Mac disk image, universal app signature and Setup Guide screenshot. Both nox architectures reported 1.3.65. The daemon passed the per-torrent Quit and restart check and the IP filter test in English, German, Spanish, French and Hungarian. No power actions ran.
- Debian ARM64 opened Setup Guide from the tarball and AppImage. The regular, static and AppImage daemons ran. The 10,000-torrent benchmark restored all entries in 0.35 s with a 10 s settling period and 15 s sample. Three isolated 1 GiB transfers matched the source hashes. The transfer check used nox at both ends because qBittorrent was unavailable. The TCP sampler missed the transfers, so no rates are reported.
- Both Flatpak bundles passed libflatpak metadata checks. There was no local Flatpak or Docker runtime for launch tests. Hosted runners started both Docker images. The [promotion](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52182561395) preserved the versioned index digest.
- The strict site builds and 49 site tests passed. Checked all 20 asset links in each of five live download pages, the home page, Atom feed and updater. Macs below 26 stay on 1.2.153. The wiki changed 40 pages and matched all 208 source files.
- Workspace builds occupied 11 GiB and fuzz builds 59 MiB, below the cleanup threshold.

[Post-release CI](https://github.com/Balls0fSteel/Rookparcel/actions/runs/52182688295) flagged the closure in `frontend::closing::fraction` introduced in 1.1.28. Neither the packaging fix nor the publication changed program sources.

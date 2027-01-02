# DigitalOcean client comparison

Measure current stable headless clients with an identical private payload across two regions and check library behavior on the same receiver.

- [x] Verify DigitalOcean access and upstream release versions. Keep the 1.3.79 local UI changes out of the comparison.
- [x] Prepare two dedicated hosts. Restrict seed traffic to the receiver and keep credentials and network addresses out of the results.
- [x] Verify runtime versions, measure the link and run rotating transfers with file checks. All 25 files matched. Removed the seed after six TCP checks.
- [x] Measure adding and restoring a generated library. Every run restored all 10,000 entries.
- [x] Record [methods, limits and results](../../BENCHMARKS.md). Both hosts and the one-off SSH key were confirmed gone by 09:30:44 UTC on 2027-01-02.

Compiled Transmission and rTorrent from release archives. Used the qBittorrent stable PPA and isolated Deluge's Python bindings for compatibility. The stable Rookparcel release came from its published Linux archive.

Six offline regression tests cover old and new batch replies, tracker responses, incomplete runs and unavailable proportional memory. A separate 512 MiB Linux loopback download passed. Pilot and smoke runs are excluded from the timed data.

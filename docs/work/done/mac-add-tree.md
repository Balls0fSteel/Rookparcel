# Add window freeze on macOS

The Add window should respond to input with a large file tree, including when
the preferred download volume is absent.

- [x] Identify the stall. The 1.3.21 macOS CPU report showed AppKit expanding
  an outline, attaching it to a scroll view and later removing row views. Most
  samples were in the delayed removal of Auto Layout constraints.
- [x] Reproduce with synthetic input in a headless macOS 26.6.2 VM. With a
  working local destination and 3,000 generated files in one folder, the
  1.3.21 executable reached 3.5 GiB resident and failed to finish a filter
  before the 35-second test deadline. The 1.3.25 build finished at 124 MiB.
  The script waits six seconds before opening Add and three more before filtering.
- [x] Attach the outline to its scroll view before loading the data source,
  including the Files tab. Honor collapsed startup without first expanding.
  Take just one snapshot of folder states for each scripted row listing.
- [x] Run [the regression script](../../../tools/mac-vm/add-tree.sh) against
  the packaged executable. Both initial states passed, including a match on
  the last file, clearing the filter and closing and reopening all folders.
  A separate 50,000-file sample opened and filtered with the drive absent.
- [x] Check a newly created disk image in the VM. The dialog showed its free
  space for a new subdirectory while mounted and omitted it after ejection.
  The parent search now stops at `/Volumes`. Save and download behavior is unchanged.

## Checks on other desktops

- [x] GTK 4.22.4 under Xvfb on Ubuntu 26.04.1 ARM64. A temporary test opened
  the Add window with 50,000 synthetic files in one folder and counted 210
  check buttons across the entire window. It filtered to the last row, cleared
  the filter, collapsed and expanded the folder with both initial states.
- [x] GTK reported space on `/` or `/run` for missing drives. In 1.3.26 the
  estimate under `/media`, `/run/media` and `/mnt` requires a mount at or below
  the corresponding root. Each passed with a private 32 MiB tmpfs, after
  unmounting it and after deleting its empty mount directory. A new subfolder
  on the mounted volume still showed the correct space. Custom mount locations
  keep the usual nearest-parent estimate.
- [x] Windows 11 ARM64 VM, x64 debug build of 1.3.25 under emulation. The
  5,000-file lazy list test passed. A temporary hidden Add dialog test opened
  50,000 synthetic files on a local path and an unused drive letter. The size
  line showed free space only for the local path. Both initial folder states
  worked. Preparing the input and opening took 6.0–7.2 s. Filtering for the
  last file, clearing, collapsing, expanding and toggling the last row took
  under 0.3 s combined per run. Timings include VM overhead and debug checks.

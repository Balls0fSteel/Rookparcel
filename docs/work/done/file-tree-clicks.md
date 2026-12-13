# File tree clicks (#28)

The [recording](https://github.com/Balls0fSteel/Rookparcel/issues/28) showed a working
top-level check box. One level down, the same click opened or closed the folder.

- [x] Reproduce at 100% scaling. The Windows list asks for the row indent through
  `LVN_GETDISPINFOW` while handling `LVM_SUBITEMHITTEST`. Add already held the dialog
  state, so the callback could not supply the indent. The test clicked the nested
  check box and the row count fell from five to three.
- [x] Hit-test before borrowing the state. Keep the existing guard against reentrant
  writes. Use the same icon rectangle for positioning and clicking the arrow in Add and
  Files. Keep the shell icon clickable. Filters pin folders open, so hide the arrows then.
- [x] Run `cargo test -p rookparcel -- clicks_on_nested the_files_tab_folds` on a Windows
  desktop. The tests cover nested, mixed, collapsed and filtered rows, icon and arrow
  clicks and switching to the flat list. Parallel tests now serialize the initial shell
  icon lookup because simultaneous calls could return a null image list.
- [x] Windows 11 ARM64 VM. Both tests also passed under x64 emulation. Inspected open
  and closed Files rows and sent mouse messages to the x64 Add dialog in light and dark
  mode. The check box changed only the subtree. The arrow folded it independently.
- [x] Click a nested check box on macOS 26, Ubuntu with GTK 4 under Xvfb and Chrome
  at 1280 and 390 pixels wide. All kept the folder open. GTK already has separate
  arrow buttons in Add and Files. The macOS, shared frontend and GTK suites passed.
  BSD shares the GTK code and was not run separately.

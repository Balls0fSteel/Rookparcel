# Win32 resize trails (#29)

The goal was to catch stale pixels while the divider is moving. A screenshot taken after
the mouse stops can miss the bug. On a Windows desktop, run
`cargo test -p rookparcel resize_paints` to exercise the real window with a mock session.

- [x] Reproduce the [report](https://github.com/Balls0fSteel/Rookparcel/issues/29).
  With the old layout calls, a four-pixel drag already left a stale pixel at (156, 286)
  on General. The report showed Pieces with the tree hidden and a horizontal scrollbar.
- [x] After each resize, deliver pending paints to the window and its children before
  handling another mouse move. Only the test requests a full repaint for comparison.
- [x] Compare RGB pixels immediately after each step with that same window redrawn
  from scratch. The 95 checks cover both dividers and the outer window on seven tabs
  at 900×600, plus longer drags at 1600×1000 on Files and on Pieces without the tree.
  This catches missed invalidation too. Removing the Tags column repaint (#15) in a
  trial build left copies of the button. The Files strip fix from 1.2.103 stays in place.
- [x] Share class registration with the application. Other tests could register the
  panel class first without horizontal and vertical redraw, leaving the Speed graph's
  labels at the old height in parallel runs.
- [x] Run the Win32 suite on Windows 11 ARM64 at 1024×768 and repeat the pixel test
  three times at 1920×1200. Cross-check Windows x64 with Clippy.

The comparison covers the main window. It does not measure flicker within a single
layout call or exercise separate dialogs.

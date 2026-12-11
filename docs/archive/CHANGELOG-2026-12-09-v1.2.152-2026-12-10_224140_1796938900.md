# Changelog archive: 1.2.152

Moved verbatim from the root CHANGELOG.md on 2026-12-10_224140_1796938900. Paths are relative to the repository root.

## 2026-12-09_211944_1796847584: 1.2.152, no trail of Tags buttons when the side panel is widened (issue #15)

- **Reported:** Nemo-qB, Windows: widening the side panel smeared copies of the Tags icon
  along the Tags row until Tags was expanded. The owner had seen the same with the Tree View
  box on the Files strip (fixed in 1.2.103).
- **Cause:** the + (New Tag) and a selected tag's delete button are drawn by us at the
  category list's right edge. A tree view keeps its pixels when it is resized and paints only
  the strip it uncovers, so each step of a drag drew the button further right and left the
  old one: no Rust quirk, the same as the strip's copied bits.
- **Fixed:** the list's subclass paints the buttons' column again, at the old edge and the new,
  whenever its width changes (the splitter, the window's edge, a DPI change). Narrowing had
  the opposite fault, no button until the next repaint; fixed by the same.
- **Test:** `the_tree_buttons_leave_no_trail_when_the_panel_is_resized` widens and narrows the
  real list and reads its update region: both buttons' old and new places are covered.
- **Validation:** Windows (cx43, the desktop session): Win32 218 passed with the new test,
  clippy clean; with the repaint taken out, the test failed with the old buttons unpainted.
  Mac: clippy for the Windows target.

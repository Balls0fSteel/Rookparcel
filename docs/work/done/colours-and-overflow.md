# Colours and cut-off text on every platform (after issue #21)

Started 2026-12-10 after 1.3.6 (issue #21's Done bar colours and Comment line, D99).

## Goal (the owner's words)

"So colors and text overflow are all fixed on all platforms, right?" Not yet; the owner chose
to do all four of:

1. Audit the remaining drawn colours on each platform; move the Mac's onto the shared palette.
2. Run the Win32 cut-off text audit in every language.
3. Do a similar check on GTK (Linux) and the Mac.
4. Fix the Win32 General tab being cut off when the detail pane is short (it does not scroll).

## Done means

- Every colour a GUI draws itself comes from `frontend::palette::DrawPalette` (or the Web UI
  theme tokens), light and dark, with tests for contrast where text sits on a colour and for
  text tokens against their backgrounds; failures fixed.
- Win32 `capture.ps1 -Audit` clean in all 35 languages, plus the main window and detail tabs.
- GTK and the Mac report cut-off labels and buttons (a snapshot aid), run in all 35 languages
  on the windows they can open; findings fixed or recorded with a reason.
- The Win32 General tab scrolls when it does not fit; seen on the Windows VM.
- Version bump, CHANGELOG, PLAN, BACKLOG; this file moved to `docs/work/done/`.

## Checklist

- [x] Colours: Mac General bars, Pieces map and blocks, Speed graph on `DrawPalette` (main
      agent).
- [x] Colours: contrast tests for Win32's dark system colours, the Web UI themes' text tokens,
      the palette's graph and block colours; fixes (main agent).
- [x] Win32 General tab scroll (main agent; `crates/win32/src/details.rs`, `app.rs`); seen on the
      Windows VM with `ui.detail_height=150`: the scroll bar appears, the content follows.
- [x] Win32 audit in 35 languages (agent "win-audit"; reports only, edits nothing in `crates/`).
- [x] GTK and Mac cut-off aid + runs in 35 languages (agent "gtk-mac-audit"; edits only
      `crates/gtk/src/snapshots.rs`, `crates/cocoa/src/snapshots.rs` and new scripts under
      `tools/`).
- [x] Fix the findings (main agent; translations in `crates/frontend/lang/*.lng`, control sizes).
- [x] Tests on every platform, docs, version (stays 1.3.6: not released or committed).

## Who uses what

- Windows UTM VM (`~/dev/apple/tools/mac/utm_vm.sh windows ...`): the win-audit agent runs its
  audits from a frozen copy of the exe under `C:\scratch\audit\`; the main agent builds in
  `C:\rp` and tests the General tab on desktop name `AgentI21`. Audits use their own desktop
  names (`AgentAudit*`).
- UbuntuARM and the macOS tart VM: the gtk-mac-audit agent until it reports.

## Findings

- Win32's dark system colours all pass 4.5:1 for text (lowest: grey text on a button face,
  4.90). No change.
- The palette's light `bar_green` (#4bb543, 2.63:1 on white) and `block_requested` (#e8a000,
  2.22:1) were below the 3:1 graphics floor: now #46a83e and #c68900. The dark set passed.
- Web UI themes, text at 4.5:1: postal-rook's `--muted` (3.6), solarized-dark's `--muted`,
  `--err` and `--accent`, and solarized-light's `--fg` on `--bg2`, `--muted` (2.2), `--err` and
  `--accent` failed. Each was moved in lightness only, keeping its hue.
- Web UI graphics at 3:1 on `--bar-bg`: the light set's (and light.css's) `--bar-dl`,
  `--bar-seed` and `--blk-req` (the orange blocks 1.78), high-contrast's `--bar-dl`,
  postal-rook's three, solarized-dark's `--blk-req` and solarized-light's `--bar-seed`. Fixed
  the same way.
- Win32 audit, 35 languages, 100 %: no findings of ours. Every language reports only the hidden
  "Files of type" label of Windows' own file picker (the known false positive); zh-Hant's picker
  opened after the script's 4 s wait, so only that picker went unchecked there. Not covered:
  menus, toolbar, tree, list headers, tab labels, drawn panels (General, Pieces, Speed). The
  agent added `tools/win32-shots/audit-all.ps1` (runs every language on N hidden desktops).
- Win32 tests on the VM desktop: 220 passed.
- GTK/Mac audit (agent): Mac 17 findings, all list headers narrower than their translated
  titles (worst vi Peer dl. 141/75 pt); GTK 14: search placeholders, General captions, sidebar
  rows, the Files filter, Priority in the Add dialog, the Properties window 836 px high on an
  800 px screen (ar, fa), and three left as they are (BACKLOG "Colours and cut-off text").
- After the fixes: Mac re-audit in all 35 languages, 0 findings, every tour finished; GTK
  re-audit in the 16 affected languages, only the three left as they are. Wrapping the Add
  dialog's size line made the Greek window 812 px high, so that was undone.
- Final checks: fmt, workspace clippy and Win32 cross-clippy clean; frontend, nox and mac tests
  here; GTK 41 and frontend on UbuntuARM (two timing tests slow under load there, pass here).
- GTK and the Mac already scroll the General tab; only Win32 did not.

## Decisions

- Text tokens 4.5:1 (WCAG AA body text), drawn graphics 3:1 (WCAG non-text). The Done bar's
  fills are exempt from 3:1 against the empty bar (its percentage is written on it, tested at
  3:1 against `bar_fg`); availability shades are steps of one green by design (only the
  strongest is held to 2:1); grid lines are decoration.
- Fixes change lightness only (HLS), the smallest step that passes, so each theme keeps its
  look. Solarized themes leave the canonical Solarized values where those fail.
- Win32 General scrolls by a computed content height (`details::general_height`) rather than
  by measuring a paint: a test paints into a memory DC and checks that both agree, at 96 and
  192 DPI, with and without the optional lines.

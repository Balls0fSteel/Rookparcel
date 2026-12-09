# The Mac app in the system look: Liquid Glass (D95)

Started 2026-12-09_120244_1796814164. Branch `claude/macos-liquid-glass-702414`, version 1.2.149.

## Goal (the owner's words)

> our client is very functional, but somehow the looks don't really reflect the MacOS 27 Liquid
> Glass looks. does Apple publish some guidance on this? how to make a fitting look? we could
> have both new and old looks but that'd be just even more tech debt. use sub agents.

**Done means:** Apple's guidance found and cited; `crates/cocoa` audited against it; the
changes that plainly follow it built, with before and after pictures in light and dark from a
macOS 26 Mac; the choices that change the µTorrent layout put to the owner with pictures. One
look only, no old/new switch. The app needs macOS 26 or later (see the second addition).

Added 2026-12-09 (the owner, relayed): "just make sure run on both old and new Macs please. (the
liquid run), like we should support older OSX versions too - as long as they are supported by
Apple too." So every change must look right on every macOS Apple still supports, with pictures
from a system before Liquid Glass and one with it.

Replaced the same day (the owner, relayed, 2026-12-09): "I mean, lets just do MacOS 26. even
Intel Mac can do Mac 26." So the app's floor is **macOS 26**: deployment target 26.0 and
`LSMinimumSystemVersion` 26.0; the universal build stays, since 26 is the last macOS for Intel
Macs. The macOS 15 pictures are no longer wanted. nox keeps its own floor (11 on Apple silicon,
10.14 on Intel): it has no look.

## Checklist

- [x] Research Apple's guidance (HIG, "Adopting Liquid Glass", WWDC25 310/219/356, WWDC26 289,
      the macOS 26 and 27 release notes)
- [x] Audit `crates/cocoa`
- [x] Release and CI builds link the macOS 26 SDK (`macos-26` runners, a guard step)
- [x] Full-size content: the sidebar runs the window's height, the list scrolls under the toolbar
- [x] The toolbar's buttons start at the sidebar's edge (tracking separator)
- [x] `NSSearchToolbarItem` for the search; ⌘F opens it when it has folded into a button
- [x] Sidebars (main window, Preferences) take the system's row height
- [x] Preferences: full-size content, the sidebar runs its whole height
- [x] Before and after pictures, light and dark, on NoMac (macOS 26.6.2, arm64)
- [ ] The owner's choices (below): row height, status bar
- [x] Every API used is macOS 26 or older (SDK headers); nothing needs `available!`
- [x] Floor raised to macOS 26: workflows, `macos_bundle.py`, `tools/mac-vm/build.sh`, README, wiki, RELEASING, MACOS_GUI
- [x] The macOS 15.7.7 crash traced (below)
- [x] macOS 27: the app's own snapshots on the local Mac (`open -g`)
- [x] The 26.0-floor build (81d6990f) on the Mini's VMs, 26.6.2 and 27.2: real pictures, light and dark
- [-] macOS 15 pictures: dropped with the floor of 26

## Findings

### What Apple says

- **Linking the SDK is most of it.** Standard AppKit controls, toolbars, sidebars and split
  views take Liquid Glass when the app is built with the macOS 26 SDK or later; nothing changes
  for an app linked against an older SDK
  ([Adopting Liquid Glass](https://developer.apple.com/documentation/TechnologyOverviews/adopting-liquid-glass),
  [WWDC25 310 "Build an AppKit app with the new design"](https://developer.apple.com/videos/play/wwdc2025/310/)).
- **The opt-out ends with the 27 SDK.** `UIDesignRequiresCompatibility` keeps the old look on 26
  and is ignored when building with the macOS 27 SDK
  ([its page](https://developer.apple.com/documentation/bundleresources/information-property-list/uidesignrequirescompatibility)).
  Two looks would not survive the next SDK anyway.
- **Sidebar:** an `NSSplitViewItem(sidebarWithViewController:)` becomes a floating glass pane on
  its own; a hand-made `NSVisualEffectView` or custom background in it blocks that. Content can
  run under it with `automaticallyAdjustsSafeAreaInsets` on the content item (26)
  ([HIG Sidebars](https://developer.apple.com/design/human-interface-guidelines/sidebars),
  [HIG Split views](https://developer.apple.com/design/human-interface-guidelines/split-views),
  [the property](https://developer.apple.com/documentation/appkit/nssplitviewitem/automaticallyadjustssafeareainsets),
  WWDC25 310).
- **Toolbar:** bordered items are grouped on shared glass automatically; spaces (or
  `NSToolbarItemGroup`) separate the groups; `style = .prominent` and `backgroundTintColor`
  mark one key action; `isBordered = false` for status-like items; custom toolbar backgrounds
  interfere ([HIG Toolbars](https://developer.apple.com/design/human-interface-guidelines/toolbars),
  [`NSToolbarItem.style`](https://developer.apple.com/documentation/appkit/nstoolbaritem/style-swift.property), WWDC25 310).
- **Search:** in the toolbar's trailing end, as the system's search item
  ([HIG Search fields](https://developer.apple.com/design/human-interface-guidelines/search-fields)).
- **Scroll edge effect** replaces hard dividers under the toolbar, title bar accessories and split
  item accessories; it is applied automatically, the hard style mostly on macOS (pinned table
  headers) ([WWDC25 356](https://developer.apple.com/videos/play/wwdc2025/356/),
  [`NSScrollEdgeEffectStyle`](https://developer.apple.com/documentation/appkit/nsscrolledgeeffectstyle), 26.1).
- **Content stays off glass:** never put the table itself on glass
  ([WWDC25 219 "Meet Liquid Glass"](https://developer.apple.com/videos/play/wwdc2025/219/),
  [HIG Materials](https://developer.apple.com/design/human-interface-guidelines/materials)).
- **Sizes:** controls are taller on 26 and tables get more row height and padding by default;
  `prefersCompactControlSizeMetrics` brings back the 15 sizes for dense panes
  ([Adopting Liquid Glass](https://developer.apple.com/documentation/TechnologyOverviews/adopting-liquid-glass),
  [`rowSizeStyle`](https://developer.apple.com/documentation/appkit/nstableview/rowsizestyle-swift.property)).
- **Bottom bars:** `setContentBorderThickness:forEdge:` is not deprecated and has no 26 note
  ([its page](https://developer.apple.com/documentation/appkit/nswindow/setcontentborderthickness(_:for:))).
  Apple's 26 way to put a bar over scrolling content is a bottom-aligned
  `NSSplitViewItemAccessoryViewController` on a split item (WWDC25 310); it spans that item, not
  the sidebar. The HIG still allows a small Finder-like bottom bar
  ([HIG Windows](https://developer.apple.com/design/human-interface-guidelines/windows)).
- **Menus:** macOS 26 showed symbols in menus; **macOS 27 hides menu images by default** for apps
  linked against the 26 SDK or later (Settings, Share, Print keep theirs;
  `NSMenuItem.preferredImageVisibility` keeps one)
  ([macOS 27 release notes](https://developer.apple.com/documentation/macos-release-notes/macos-27-release-notes),
  [HIG Menus](https://developer.apple.com/design/human-interface-guidelines/menus)).
- **macOS 27** ([WWDC26 289](https://developer.apple.com/videos/play/wwdc2026/289/), release notes):
  without rebuilding, a harder edge under the title, sidebars to the window's edges, semibold
  sidebar selection, glass on bordered toolbar items over the sidebar. New: concentric corners
  (`NSView.cornerConfiguration`), `NSGlassEffectView.effectIsInteractive`, a `.tabs` role for
  `NSSegmentedControl` and `NSToolbarItemGroup`.
- Also read: [Designing for macOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-macos),
  [HIG Lists and tables](https://developer.apple.com/design/human-interface-guidelines/lists-and-tables),
  [HIG Tab views](https://developer.apple.com/design/human-interface-guidelines/tab-views),
  [HIG App icons](https://developer.apple.com/design/human-interface-guidelines/app-icons),
  [AppKit updates](https://developer.apple.com/documentation/updates/appkit).

### The app before this work (audit of 1.2.146)

1. **The release linked the macOS 15 SDK** (`release.yml`'s `macos-15` runner, Xcode 16.4): the
   published app got no Liquid Glass at all, whatever the code did. Local builds (SDK 27.2) did.
2. The main window had no full-size content: the glass sidebar stopped under the toolbar, an
   inset box below the title bar (`before-*.jpg`).
3. The search was a plain `NSSearchField` in a toolbar item; no tracking separator, so the
   buttons began after the title, over the sidebar.
4. Every table and outline, the sidebars included, had fixed 18-point rows.
5. Neutral or good already: a real `NSToolbar` with bordered items and spaces between the
   groups (26 makes them capsules), a real sidebar split item with the source-list style,
   semantic colours, no `NSVisualEffectView`, no custom title bar.
6. Not changed: the status bar in the bottom content border; the detail tabs as an `NSTabView`;
   icon-pack toolbar PNGs are full colour, not templates (D91, by design); `BezelBorder` scroll
   views in the Add and Properties dialogs.

objc2-app-kit 0.3.2 binds what is needed (`NSSearchToolbarItem`, `NSTrackingSeparatorToolbarItem`,
`NSSplitViewItemAccessoryViewController`, `NSGlassEffectView`, `NSToolbarItem::setStyle`,
`prefersCompactControlSizeMetrics`); `NSScrollEdgeEffectStyle` is not bound.

## Changes (1.2.149)

| Change | Why | Systems |
|---|---|---|
| `release.yml` and `ci.yml` Mac jobs on `macos-26`; the release fails if the SDK is older than 26 | the SDK decides the look | build |
| Main window `FullSizeContentView` | the sidebar runs the window's height; the list scrolls under the toolbar | 26+ (floating glass) |
| `NSTrackingSeparatorToolbarItem` on the sidebar's divider, first in the toolbar; kept toolbars get it too | buttons over the content they act on | 26+ |
| `NSSearchToolbarItem` holding the existing field (its mode menu kept), 220 pt preferred width; ⌘F and the search modes go through `Ui::focus_search` (`beginSearchInteraction`) | the system's search; folds into a button when room is short | 26+ |
| Source-list outlines `rowSizeStyle = Default` | the system's sidebar rows (and its icon-size setting) | 26+ |
| Preferences `FullSizeContentView`, page below the safe area | a System Settings-like full-height sidebar | 26+ |
| `.github/workflows/macos-look.yml`, run by hand: builds with the 26 SDK on a macOS 26 runner (default `macos-26`), pictures of the main window and Preferences in light and dark | pictures from GitHub without a cloud Mac | build |
| Floor macOS 26: `MACOSX_DEPLOYMENT_TARGET=26.0` (release, `macos-look.yml`, `macos-gate8.yml` now on `macos-26`, `tools/mac-vm/build.sh`), `macos_bundle.py` writes at least 26.0 into `LSMinimumSystemVersion` | the owner's choice; Finder refuses the app on 15 instead of it crashing | 26+ |

Pictures (NoMac, macOS 26.6.2, default window, `--demo 40`, second torrent selected):
`docs/work/macos-liquid-glass/before-{light,dark}.jpg` (1.2.146 built with SDK 27.2, so already
partly glass; the released 1.2.146 looked older still), `after-{light,dark}.jpg`,
`after-prefs-{light,dark}.jpg`, `after-find.jpg` (⌘F with the search folded).

## Supported systems, and where it ran

The app needs **macOS 26 Tahoe or later** (the owner, 2026-12-09), on Apple silicon and Intel:
26 is the last macOS for Intel Macs, so the dmg stays universal. Apple still ships security
updates for 27 and 26 ([Apple security releases](https://support.apple.com/en-us/100100)).

- **Code:** every API this work uses is in the macOS 26 SDK and older (`NSSearchToolbarItem`,
  `NSTrackingSeparatorToolbarItem`, `safeAreaLayoutGuide` 11.0; `FullSizeContentView` 10.10;
  `rowSizeStyle` 10.7), so nothing needs `available!` at a floor of 26.
- **macOS 26.6.2 (NoMac, arm64): run.** Before and after, light and dark, Preferences, ⌘F
  (the pictures above).
- **macOS 27.2 (this Mac, arm64): run** in the background (`open -g`, `--demo 40`, the app's own
  `ROOKPARCEL_SNAPSHOTS`); it starts, lists, and the window text dump has the sidebar, list,
  tabs and status bar. The snapshots (`cacheDisplayInRect:`) cannot draw glass: the sidebar and
  the toolbar capsules come out blank. The same happens on 26, where a screen picture of the
  same window shows them right, so this is the snapshot's limit, not the app. The forced dark
  appearance (`-AppleInterfaceStyle Dark`) did not take there. No screen picture on 27: the
  owner's screen is not used.
- **The Mini's VMs (the parent session, 2026-12-09), build 81d6990f (minos 26.0, SDK 27.2):
  run** on macOS 26.6.2 (`tahoe-base`) and 27.2 (`golden-gate-base`), `--demo 40`, main window
  and Preferences in light and dark; both look right. On 26 the sidebar floats as an inset
  glass pane; on 27 it runs the full height against the window's edge and the toolbar's buttons
  sit in grouped glass capsules: the system's own difference, not ours. Pictures:
  `vm26-{main,prefs}-{light,dark}.jpg` and `vm27-...` in `docs/work/macos-liquid-glass/`
  (screen captures, so the glass shows). Mac checks now go to these VMs
  (`~/dev/apple/tools/mac/mini_vm.sh`, `MINI_VM=golden-gate-base` for 27) instead of NoMac.
- **Intel on 26:** built and linted (`x86_64-apple-darwin` clippy); not run, no Intel 26 Mac here.

## The macOS 15.7.7 crash (before the floor was raised)

The parent session ran a build made for macOS 11 on macOS 15.7.7 (a tart VM on the Mini); it
panicked at launch: `class NSSplitViewItemAccessoryViewController could not be found`
(objc2-app-kit 0.3.2, `generated/NSSplitViewItemAccessoryViewController.rs:10`). The class
arrived in macOS 26, and objc2's class lookup panics where AppKit would have given nil.

What names it: **nothing in commit 50c69829.** No source in `crates/cocoa` names the class or the
split item's accessory methods, and the release and debug binaries built from 50c69829 contain
no `AccessoryViewController` string at all (`grep -a`; `NSTrackingSeparatorToolbarItem` is
there). The one build that does is the throwaway status-bar prototype of choice 2 below
(`option-*.jpg`), which put the status bar in a bottom `NSSplitViewItemAccessoryViewController`
(`addBottomAlignedAccessoryViewController`); it was never committed and lived only in this
session's scratch folder (`proto/Rookparcel.app`, 12:00). So the app that crashed was either
that prototype or a tree with other changes in it; 50c69829 itself would get past this lookup.
Lesson kept in MACOS_GUI.md's rule 5: objc2 panics on a missing class, so a class newer than the
floor is never named without `available!`. With the floor at 26, this class is safe if choice 2
is taken.

## For the owner to decide (pictures: `option-{light,dark}.jpg`, a throwaway prototype)

1. **Torrent list row height.** Now 18 points, µTorrent-dense. macOS 26's default is about 24:
   roomier, more like Finder and Mail, about a third fewer rows on screen.
2. **Status bar.** Now a full-width band in the window's bottom content border, under the sidebar
   too. Apple's 26 pattern is a bottom accessory of the content pane: the sidebar's glass runs to
   the window's bottom and the bar sits under the list and tabs only. The prototype also showed the details pane losing its left margin there;
   that would need fixing.

## Not done, and why

- **Menu symbols** (D61 planned them for 26): macOS 27 hides menu images by default; not added.
- **A prominent toolbar action** (`style = .prominent`, e.g. Add Torrent tinted): a look choice;
  not proposed unless the owner wants one.
- **Detail tabs as a segmented control with the 27 `.tabs` role:** a different control for a
  µTorrent trait; later, if at all.
- **Content under the sidebar** (`automaticallyAdjustsSafeAreaInsets`): the list would run under
  the glass; it changes the list's left edge, part of choice 2.
- **Layered app icon** (Icon Composer, Xcode 26): needs the app icon redrawn as layers; art work.

## Decisions

D95 (docs/DECISIONS.md).

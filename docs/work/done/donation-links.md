# Donation links in 1.3.29

Make PayPal and GitHub Sponsors easy to find on the website and in every Donate
dialog. Use the same two public destinations throughout.

- [x] Check the live site. Both buttons fit on the Donate page. The home page
  first named them about 5,000 pixels down on desktop and 8,800 on a phone.
- [x] Put both links beside or below the home page title. In the local build
  both fit without scrolling in all five languages at 360, 390, 768 and 1280 px.
  The strict build and all 45 website tests passed.
- [x] Add both buttons to Help > Donate and the Web UI. Keep the project's page
  as the default and Close on Escape. Remove the redundant last paragraph from
  all 35 languages. The server supplies the same links as the desktop apps.
- [x] Open GitHub Sponsors from the desktop Web UI and PayPal from More > Donate
  on a phone. Both loaded the expected destinations. No payment submitted.
  Also checked Close, Escape and Enter. Both phone buttons are 44 px tall.
- [x] Run the two Windows x64 dialog tests, including layout in all 35 languages.
  The macOS and GTK snapshots showed all four buttons with their full labels.
- [x] Run formatting, Clippy on macOS, Windows and Linux targets and the macOS
  workspace tests (2,178 passed, 16 skipped).

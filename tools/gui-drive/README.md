# GUI drivers

Scripts that drive Rookparcel's windows the way a user does, for checks a unit test cannot
make (D109's backups first). One folder per system:

- `windows/`: Windows' own UI Automation from PowerShell (`RpUia.psm1`), nothing to install.
- `linux/`: the GTK app under Xvfb with its own session bus, driven through AT-SPI.
- `macos/`: the Mac app started in the background and driven through accessibility.

The shared test set: `python3 make_fixture.py <folder>` writes `<folder>/torrents/{single,
folder,small}.torrent` (private v1 torrents whose tracker is 127.0.0.1:9, so they never reach
the internet), their complete data in `<folder>/data/`, and prints each info-hash (save them as
`hashes.txt`). Each system's scripts expect that folder where their README says.

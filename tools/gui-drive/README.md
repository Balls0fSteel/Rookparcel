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

## Exchange backups across all three systems

These two opt-in Rust tests exercise the shared backup code without opening a GUI.
On each system, set `ROOKPARCEL_EXCHANGE` to a new, empty, absolute scratch directory.
Keep that directory for both steps. The tests refuse to overwrite previous runs.

On macOS and Linux, run `export ROOKPARCEL_EXCHANGE="$(mktemp -d)"`. In PowerShell, run
`$env:ROOKPARCEL_EXCHANGE = [IO.Directory]::CreateTempSubdirectory().FullName` on .NET 7
or later, or set it to the full path of a directory you created. Then run on each system
from the repository root

```sh
cargo test -p rookparcel-frontend --lib backup::tests::exchange::export_archive -- --ignored --exact
```

Copy only the resulting `macos.zip`, `linux.zip` or `windows.zip` to the other two
machines' scratch directories. Once each holds all three files, run on each system

```sh
cargo test -p rookparcel-frontend --lib backup::tests::exchange::import_archives -- --ignored --exact --nocapture
```

Look for two passing directions per machine. Each archive comes from a synthetic named
profile in the source GUI's folder layout with passwords excluded. Each import checks
the manifest and file hashes, remaps the media folder, restores a new native profile
and reads it back. The torrent must keep its metadata and label but lose its claim of
completion, and the magnet must retain its tags without acquiring metadata.

"""Generate the Flatpak sources for the workspace's crates.io dependencies offline."""

import argparse
import json
from pathlib import Path
import re
import tomllib


HERE = Path(__file__).resolve().parent
LOCK = HERE.parents[1] / "Cargo.lock"
OUTPUT = HERE / "cargo-sources.json"


def sources(packages):
    # Cargo resolves the whole workspace even when building just rookparcel-gtk.
    for package in packages:
        if "source" not in package:
            continue  # local workspace crate
        name, version = package["name"], package["version"]
        if package["source"] != "registry+https://github.com/rust-lang/crates.io-index":
            raise SystemExit(f"Unsupported source for {name} {version}. Update the Flatpak generator.")
        checksum = package["checksum"]
        if not (re.fullmatch(r"[a-zA-Z0-9_-]+", name)
                and re.fullmatch(r"[a-zA-Z0-9.+-]+", version)
                and re.fullmatch(r"[0-9a-f]{64}", checksum)):
            raise SystemExit("Invalid crate name, version or checksum in Cargo.lock")
        dest = f"cargo/vendor/{name}-{version}"
        yield {
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
            "sha256": checksum,
            "dest": dest,
        }
        yield {
            "type": "inline",
            "contents": json.dumps({"package": checksum, "files": {}}),
            "dest": dest,
            "dest-filename": ".cargo-checksum.json",
        }
    yield {
        "type": "inline",
        "contents": '[source.vendored-sources]\ndirectory = "cargo/vendor"\n\n'
                    '[source.crates-io]\nreplace-with = "vendored-sources"\n',
        "dest": "cargo",
        "dest-filename": "config.toml",
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if cargo-sources.json is stale")
    args = parser.parse_args()
    with LOCK.open("rb") as file:
        packages = tomllib.load(file)["package"]
    expected = json.dumps(list(sources(packages)), indent=4) + "\n"
    if args.check:
        if not OUTPUT.is_file() or OUTPUT.read_text(encoding="utf-8") != expected:
            raise SystemExit("Stale cargo-sources.json. Run python3 packaging/flatpak/cargo_sources.py")
    else:
        OUTPUT.write_text(expected, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()

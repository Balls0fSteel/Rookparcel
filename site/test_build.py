"""Tests for site/build.py: version selection, the update manifest, file classification and a
whole build from site/testdata/releases.json (a made-up releases answer).

    python3 -m unittest discover -s site -v
"""

import importlib.util
import json
import re
import statistics
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
# loaded by path: "site" and "build" are also names of installed modules
_spec = importlib.util.spec_from_file_location("rookparcel_site_build", HERE / "build.py")
b = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = b  # dataclasses look their module up while the class is made
_spec.loader.exec_module(b)

SAMPLE = json.loads((HERE / "testdata" / "releases.json").read_text(encoding="utf-8"))
REPO = "Balls0fSteel/Rookparcel"


def rel(tag, prerelease=False, draft=False, assets=(), published="2026-11-01T00:00:00Z"):
    return {
        "tag_name": tag, "prerelease": prerelease, "draft": draft, "published_at": published,
        "html_url": f"https://github.com/{REPO}/releases/tag/{tag}",
        "assets": [{"name": n, "size": 1234567, "state": "uploaded",
                    "browser_download_url": f"https://github.com/{REPO}/releases/download/{tag}/{n}"}
                   for n in assets],
    }


class Versions(unittest.TestCase):
    def test_tags(self):
        good = {"v1.0.0": "1.0.0", "v1.0.0-rc.1": "1.0.0-rc.1", "1.2.3": "1.2.3",
                "v10.20.30-beta-2.x": "10.20.30-beta-2.x", "v0.0.1-0": "0.0.1-0"}
        for tag, version in good.items():
            self.assertEqual(b.version_of(tag), version, tag)
        for tag in ["v1.0", "v1", "1.0.0.0", "v1.0.0+build.5", "v1.0.0-", "v1.0.0-rc_1",
                    "nightly", "", "V1.0.0", "vv1.0.0", "v1.0.0\n", " v1.0.0", "v1.0.0 ",
                    "v١.0.0", "v1.0.0-rc.é", None, 7]:
            self.assertIsNone(b.version_of(tag), repr(tag))

    def test_precedence(self):
        ordered = ["0.9.9", "1.0.0-0", "1.0.0-1", "1.0.0-alpha", "1.0.0-alpha.1",
                   "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11",
                   "1.0.0-rc", "1.0.0-rc.1", "1.0.0-rc.2", "1.0.0-rc.9", "1.0.0-rc.10", "1.0.0",
                   "1.0.1-rc.1", "1.0.1", "1.9.0", "1.10.0", "2.0.0"]
        shuffled = list(reversed(ordered))
        self.assertEqual(sorted(shuffled, key=b.semver_key), ordered)
        self.assertLess(b.semver_key("1.0.0-rc.9"), b.semver_key("1.0.0-rc.10"))
        self.assertGreater(b.semver_key("1.0.0"), b.semver_key("1.0.0-rc.99"))


class Selection(unittest.TestCase):
    def pick(self, data):
        return b.pick(b.parse_releases(data))

    def test_sample(self):
        stable, pre = self.pick(SAMPLE)
        self.assertEqual(stable.version, "1.0.0")  # the draft v1.2.0 is not published
        self.assertEqual(pre.version, "1.1.0-rc.10")  # rc.10 above rc.2; the nightly tag skipped

    def test_only_prereleases(self):
        stable, pre = self.pick([rel("v1.0.0-rc.1", True), rel("v1.0.0-rc.2", True)])
        self.assertIsNone(stable)
        self.assertEqual(pre.version, "1.0.0-rc.2")

    def test_flag_not_suffix_decides(self):
        # what GitHub calls a pre-release is one, whatever its version looks like
        stable, pre = self.pick([rel("v1.0.0-rc.3", False), rel("v1.0.0", True)])
        self.assertEqual(stable.version, "1.0.0-rc.3")
        self.assertEqual(pre.version, "1.0.0")

    def test_nothing_usable(self):
        stable, pre = self.pick([rel("v2.0.0", draft=True), rel("latest"), rel("v1.0")])
        self.assertIsNone(stable)
        self.assertIsNone(pre)

    def test_not_a_list(self):
        with self.assertRaises(b.BuildError):
            b.parse_releases({"message": "Not Found"})


class Manifest(unittest.TestCase):
    HEAD = ("# Rookparcel update information: the newest releases at "
            "https://github.com/Balls0fSteel/Rookparcel/releases\n"
            "# Read by Rookparcel's update check; written by .github/workflows/pages.yml.\n")

    def manifest(self, data):
        stable, pre = b.pick(b.parse_releases(data))
        return b.update_manifest(stable, pre, REPO)

    def test_both(self):
        self.assertEqual(self.manifest(SAMPLE), self.HEAD + "stable=1.0.0\nprerelease=1.1.0-rc.10\n")

    def test_only_prerelease(self):
        self.assertEqual(self.manifest([rel("v1.0.0-rc.1", True)]), self.HEAD + "prerelease=1.0.0-rc.1\n")

    def test_older_prerelease_still_named(self):
        text = self.manifest([rel("v1.0.0"), rel("v1.0.0-rc.2", True)])
        self.assertEqual(text, self.HEAD + "stable=1.0.0\nprerelease=1.0.0-rc.2\n")

    def test_comments_only(self):
        self.assertEqual(self.manifest([]), self.HEAD)
        self.assertEqual(b.update_manifest(None, None, REPO), self.HEAD)

    def test_held_line(self):
        """A kept line for systems the main line dropped (D98): named once the main line has
        moved past it, with that line's newest release."""
        def text(data):
            parsed = b.parse_releases(data)
            stable, pre = b.pick(parsed)
            return b.update_manifest(stable, pre, REPO, b.held_releases(parsed, stable))
        old = [rel("v1.2.147"), rel("v1.2.153"), rel("v1.2.160-rc.1", True)]
        self.assertEqual(text(old + [rel("v1.3.0")]),
                         self.HEAD + "stable=1.3.0\nprerelease=1.2.160-rc.1\nstable-macos-app-below-26=1.2.153\n")
        # the main line still in 1.2: nothing kept
        self.assertEqual(text(old), self.HEAD + "stable=1.2.153\nprerelease=1.2.160-rc.1\n")
        # a pre-release of the next line does not move the main line
        self.assertNotIn("below", text(old + [rel("v1.3.0-rc.1", True)]))

    def test_held_line_on_the_pages(self):
        data = [rel("v1.2.153"), rel("v1.3.0", assets=["Rookparcel-1.3.0-macos.dmg"])]
        blocks = b.blocks_for(data, REPO)
        for block in ("hero-download", "files-macos"):
            self.assertIn(f'For macOS 11 to 15: <a href="https://github.com/{REPO}/releases/tag/v1.2.153">'
                          "Rookparcel 1.2.153</a>.", blocks[block])
        self.assertNotIn("macOS 11 to 15", b.blocks_for([rel("v1.2.153")], REPO)["hero-download"])

    def test_format(self):
        text = self.manifest(SAMPLE)
        self.assertNotIn("\r", text)
        self.assertTrue(text.endswith("\n"))
        for line in text.splitlines():
            self.assertTrue(line.startswith("#") or b.version_of(line.split("=", 1)[1]), line)


class Classification(unittest.TestCase):
    def test_release_files(self):
        v = "1.0.0-rc.1"
        new = {
            f"rookparcel-{v}-windows-x64-setup.exe": ("windows-setup", "x64"),
            f"rookparcel-{v}-windows-x64.zip": ("windows-zip", "x64"),
            f"rookparcel-{v}-linux-x86_64.tar.gz": ("linux-tar", "x86_64"),
            f"rookparcel-{v}-linux-aarch64.tar.gz": ("linux-tar", "aarch64"),
            f"Rookparcel-{v}-x86_64.AppImage": ("appimage", "x86_64"),
            f"Rookparcel-{v}-aarch64.AppImage": ("appimage", "aarch64"),
            f"rookparcel-nox-{v}-x86_64.AppImage": ("nox-appimage", "x86_64"),
            f"rookparcel-nox-{v}-aarch64.AppImage": ("nox-appimage", "aarch64"),
            f"Rookparcel-{v}-x86_64.flatpak": ("flatpak", "x86_64"),
            f"Rookparcel-{v}-aarch64.flatpak": ("flatpak", "aarch64"),
            f"Rookparcel-{v}-arm64.dmg": ("gtk-dmg", "arm64"),  # older releases' GTK bundle
            f"rookparcel-nox-{v}-macos-arm64.tar.gz": ("macos-nox", "arm64"),
            f"rookparcel-nox-{v}-macos-x86_64.tar.gz": ("macos-nox", "x86_64"),
            "SHA256SUMS": ("checksums", ""),
        }
        # D59: releases up to 1.2.0 were published as PaTorrent, with the old file names
        old = {n.replace("Rookparcel", "PaTorrent").replace("rookparcel", "patorrent"): k
               for n, k in new.items()}
        self.assertEqual(len(old), len(new))
        for name, kind in {**new, **old}.items():
            self.assertEqual(b.classify(name), kind, name)
        # the native app (D52, D61): one universal disk image, only ever named Rookparcel
        self.assertEqual(b.classify(f"Rookparcel-{v}-macos.dmg"), ("dmg", ""))
        self.assertEqual(b.classify("Rookparcel-1.2.17-macos.dmg"), ("dmg", ""))
        for name in ["SHA256SUMS.asc", "PaTorrent-1.0.0-macos.dmg", "rookparcel-1.0.0-macos.dmg",
                     "Rookparcel-1.0.0-macos.zip", "Rookparcel-macos.dmg", "rookparcel-1.0.0-windows-x64.zip.sig", "notes.txt",
                     "rookparcel-1.0.0-windows-x86.zip", "Rookparcel-1.0.0-x86_64.appimage",
                     "rookparcel-1.0.0-x86_64.AppImage", "rookparcel-nightly-windows-x64.zip",
                     "Rookparcel-1.0.0-riscv64.flatpak", "rookparcel-nox-1.0.0-macos-arm64.zip",
                     # the old names keep their old case too
                     "patorrent-1.0.0-x86_64.AppImage", "PaTorrent-1.0.0-windows-x64.zip",
                     "Patorrent-1.0.0-arm64.dmg", "rookparcel-1.0.0-arm64.dmg"]:
            self.assertIsNone(b.classify(name), name)

    def test_live_release_shape(self):
        # the 13 files of 1.0.0-rc.1, the first published release
        data = [rel("v1.0.0-rc.1", True, assets=[
            "PaTorrent-1.0.0-rc.1-aarch64.AppImage", "PaTorrent-1.0.0-rc.1-aarch64.flatpak",
            "PaTorrent-1.0.0-rc.1-arm64.dmg", "patorrent-1.0.0-rc.1-linux-aarch64.tar.gz",
            "patorrent-1.0.0-rc.1-linux-x86_64.tar.gz", "patorrent-1.0.0-rc.1-windows-x64.zip",
            "PaTorrent-1.0.0-rc.1-x86_64.AppImage", "PaTorrent-1.0.0-rc.1-x86_64.flatpak",
            "patorrent-nox-1.0.0-rc.1-aarch64.AppImage", "patorrent-nox-1.0.0-rc.1-macos-arm64.tar.gz",
            "patorrent-nox-1.0.0-rc.1-macos-x86_64.tar.gz", "patorrent-nox-1.0.0-rc.1-x86_64.AppImage",
            "SHA256SUMS"])]
        (r,) = b.parse_releases(data)
        self.assertTrue(all(a.kind for a in r.assets))
        groups = b.group(r)
        self.assertEqual([a.kind for a in groups["windows"]], ["windows-zip"])
        self.assertEqual([(a.kind, a.arch) for a in groups["linux"]], [
            ("appimage", "x86_64"), ("appimage", "aarch64"), ("flatpak", "x86_64"),
            ("flatpak", "aarch64"), ("linux-tar", "x86_64"), ("linux-tar", "aarch64"),
            ("nox-appimage", "x86_64"), ("nox-appimage", "aarch64")])
        self.assertEqual([(a.kind, a.arch) for a in groups["macos"]], [
            ("gtk-dmg", "arm64"), ("macos-nox", "arm64"), ("macos-nox", "x86_64")])
        self.assertNotIn("other", groups)

    def test_skipped_assets(self):
        data = [rel("v1.0.0", assets=["rookparcel-1.0.0-windows-x64.zip", "SHA256SUMS"])]
        data[0]["assets"][0]["state"] = "starter"  # an upload that never finished
        data[0]["assets"][1]["browser_download_url"] = "http://example.com/SHA256SUMS"
        (r,) = b.parse_releases(data)
        self.assertEqual(r.assets, [])


class Pages(unittest.TestCase):
    def test_fallback(self):
        blocks = b.blocks_for(None, REPO)
        for name in ("hero-download", "release", "files-windows", "files-linux", "files-macos",
                     "checksums"):
            self.assertIn(f"https://github.com/{REPO}/releases", blocks[name], name)
        self.assertEqual(blocks["if-prerelease"]("x"), "x")
        self.assertEqual(blocks["files-other"], "")

    def test_prerelease_only(self):
        blocks = b.blocks_for([rel("v1.0.0-rc.1", True, assets=["rookparcel-1.0.0-rc.1-windows-x64.zip"])], REPO)
        self.assertIn("Download Rookparcel 1.0.0-rc.1", blocks["hero-download"])
        self.assertIn("Release candidate", blocks["hero-download"])
        self.assertIn('data-os="windows"', blocks["hero-download"])
        self.assertNotIn('data-os="macos"', blocks["hero-download"])
        self.assertNotIn("setup.exe", blocks["files-windows"])
        self.assertIn("has no Linux files", blocks["files-linux"])
        self.assertEqual(blocks["if-prerelease"]("notice"), "notice")

    def test_stable_with_newer_prerelease(self):
        blocks = b.blocks_for(SAMPLE, REPO)
        self.assertIn("Download Rookparcel 1.0.0<", blocks["hero-download"])
        self.assertIn("Stable release", blocks["release"])
        self.assertIn("1.1.0-rc.10", blocks["release"])  # the newer pre-release is pointed at
        self.assertEqual(blocks["if-prerelease"]("notice"), "")
        self.assertIn("patorrent-1.0.0-windows-x64-setup.exe", blocks["files-windows"])
        self.assertIn("notes.txt", blocks["files-other"])
        self.assertIn("./patorrent-1.0.0-linux-x86_64/patorrent-gtk", blocks["files-linux"])
        self.assertIn("io.github.balls0fsteel.PaTorrent", blocks["files-linux"])
        self.assertNotIn("rookparcel-", blocks["files-linux"])
        self.assertNotIn("1.2.0", "".join(v for v in blocks.values() if isinstance(v, str)))

    def test_new_names(self):
        # D59: the first release after the rename has rookparcel-* files; the steps name its programs
        blocks = b.blocks_for([rel("v1.3.0", assets=[
            "rookparcel-1.3.0-windows-x64-setup.exe", "rookparcel-1.3.0-windows-x64.zip",
            "rookparcel-1.3.0-linux-x86_64.tar.gz", "Rookparcel-1.3.0-x86_64.flatpak",
            "Rookparcel-1.3.0-arm64.dmg", "rookparcel-nox-1.3.0-macos-arm64.tar.gz", "SHA256SUMS"]),
            rel("v1.2.0", assets=["patorrent-1.2.0-windows-x64.zip"])], REPO)
        self.assertIn("Download Rookparcel 1.3.0<", blocks["hero-download"])
        self.assertIn("rookparcel-1.3.0-windows-x64-setup.exe", blocks["files-windows"])
        self.assertIn("<code>rookparcel.exe</code>", blocks["files-windows"])
        self.assertIn("./rookparcel-1.3.0-linux-x86_64/rookparcel-gtk", blocks["files-linux"])
        self.assertIn("io.github.balls0fsteel.Rookparcel", blocks["files-linux"])
        self.assertIn("Rookparcel.app", blocks["files-macos"])
        self.assertIn("./rookparcel-nox-1.3.0-macos-arm64/rookparcel-nox", blocks["files-macos"])
        self.assertEqual(blocks["files-other"], "")
        for name in ("files-windows", "files-linux", "files-macos"):
            self.assertNotIn("patorrent", blocks[name].lower(), name)
        # the GTK bundle is for Apple silicon; Intel Macs are sent to the daemon
        self.assertIn("For a Mac with Apple silicon", blocks["hero-download"])
        self.assertIn("Rookparcel-1.3.0-arm64.dmg", blocks["hero-download"])
        self.assertIn("macOS 15 or newer", blocks["files-macos"])

    def test_chooser(self):
        # the Download page's chooser: each system's main file as a button, hidden without JS
        names = ["rookparcel-1.4.0-windows-x64-setup.exe", "rookparcel-1.4.0-windows-x64.zip",
                 "Rookparcel-1.4.0-x86_64.AppImage", "Rookparcel-1.4.0-aarch64.AppImage",
                 "Rookparcel-1.4.0-x86_64.flatpak", "Rookparcel-1.4.0-macos.dmg", "SHA256SUMS"]
        pick = b.blocks_for([rel("v1.4.0", assets=names), rel("v1.2.153", assets=["Rookparcel-1.2.153-macos.dmg"])],
                            REPO)["pick"]
        self.assertTrue(pick.startswith('<div class="guide-pick dl-pick" id="dl-pick" hidden>'))
        cards = dict(re.findall(r'<div class="dl-card" data-for="(\w+)" hidden>(.*?)</div>(?=<div class="dl-card"|</div>$)',
                                pick))
        self.assertEqual(sorted(cards), ["linux", "macos", "windows"])
        main = lambda card: re.findall(r'class="btn btn-primary dl-btn" href="[^"]*/([^"/]+)"', card)
        self.assertEqual(main(cards["windows"]), ["rookparcel-1.4.0-windows-x64-setup.exe"])
        self.assertIn("rookparcel-1.4.0-windows-x64.zip</a>", cards["windows"])
        self.assertIn('href="#smartscreen"', cards["windows"])
        self.assertEqual(main(cards["macos"]), ["Rookparcel-1.4.0-macos.dmg"])
        self.assertIn("For macOS 11 to 15", cards["macos"])
        self.assertIn('href="#gatekeeper"', cards["macos"])
        # one AppImage per processor, x86_64 shown first; download.js swaps them on ARM
        self.assertEqual(main(cards["linux"]), ["Rookparcel-1.4.0-x86_64.AppImage", "Rookparcel-1.4.0-aarch64.AppImage"])
        self.assertIn('<div class="dl-arch" data-arch="x86_64">', cards["linux"])
        self.assertIn('<div class="dl-arch" data-arch="aarch64" hidden>', cards["linux"])
        self.assertNotIn(".flatpak", cards["linux"])
        # a system without its main file gets no card; no release, no chooser
        pick = b.blocks_for([rel("v1.4.0", assets=["rookparcel-1.4.0-windows-x64.zip"])], REPO)["pick"]
        self.assertEqual(re.findall(r'data-for="(\w+)"', pick), ["windows"])
        self.assertIn("rookparcel-1.4.0-windows-x64.zip", pick)
        self.assertIn('install.html#windows-zip', pick)
        self.assertEqual(b.blocks_for(None, REPO)["pick"], "")
        self.assertEqual(b.blocks_for([rel("v1.2.0", assets=["patorrent-1.2.0-windows-x64.txt"])], REPO)["pick"], "")

    def test_windows_arm64(self):
        # D106: x64 stays the main button, the Arm64 files are named beside it and listed after x64
        names = ["rookparcel-1.4.0-windows-arm64-setup.exe", "rookparcel-1.4.0-windows-arm64.zip",
                 "rookparcel-1.4.0-windows-x64-setup.exe", "rookparcel-1.4.0-windows-x64.zip"]
        self.assertEqual(b.classify(names[0]), ("windows-setup", "arm64"))
        self.assertEqual(b.classify(names[1]), ("windows-zip", "arm64"))
        blocks = b.blocks_for([rel("v1.4.0", assets=names)], REPO)
        card = re.search(r'data-for="windows" hidden>(.*?)</div>', blocks["pick"]).group(1)
        self.assertEqual(re.findall(r'dl-btn" href="[^"]*/([^"/]+)"', card), ["rookparcel-1.4.0-windows-x64-setup.exe"])
        self.assertIn("For Windows on Arm (Arm64), native:", card)
        self.assertIn("rookparcel-1.4.0-windows-arm64-setup.exe</a>", card)
        self.assertIn("rookparcel-1.4.0-windows-arm64.zip</a>", card)
        # the Microsoft Store beside the downloads, in the card and on the home page
        self.assertIn(f'href="{b.STORE_URL}">Get it from the Microsoft Store</a>', blocks["pick"])
        self.assertIn('href="#store"', blocks["pick"])
        self.assertIn(f'data-os="windows" hidden href="{b.STORE_URL}">Microsoft Store</a>', blocks["hero-download"])
        hero = blocks["hero-download"]
        for x64, arm in [(names[2], names[0]), (names[3], names[1])]:
            self.assertLess(hero.index(x64), hero.index(arm))
            self.assertRegex(hero, f'{re.escape(x64)}" [^>]+>x64</a>')
            self.assertRegex(hero, f'{re.escape(arm)}" [^>]+>Arm64</a>')
        order = [a.name for a in b.group(b.parse_releases([rel("v1.4.0", assets=names)])[0])["windows"]]
        self.assertEqual(order, [names[2], names[0], names[3], names[1]])

    def test_nox_static(self):
        # the static daemon: its own kind, not the plain binaries' or the headless AppImage's
        names = ["rookparcel-nox-static-1.4.0-linux-x86_64.tar.gz", "rookparcel-nox-static-1.4.0-linux-aarch64.tar.gz",
                 "rookparcel-1.4.0-linux-x86_64.tar.gz", "rookparcel-nox-1.4.0-x86_64.AppImage"]
        self.assertEqual(b.classify(names[0]), ("nox-static", "x86_64"))
        self.assertEqual(b.classify(names[1]), ("nox-static", "aarch64"))
        self.assertEqual(b.classify(names[2]), ("linux-tar", "x86_64"))
        self.assertEqual(b.classify(names[3]), ("nox-appimage", "x86_64"))
        files = b.blocks_for([rel("v1.4.0", assets=names)], REPO)["files-linux"]
        self.assertIn("Headless, static", files)
        self.assertIn("./rookparcel-nox-static-1.4.0-linux-x86_64/rookparcel-nox run --webui 8080", files)
        self.assertIn("rookparcel-nox-static-1.4.0-linux-aarch64.tar.gz", files)

    def test_native_mac_dmg(self):
        # D52, D61: the native app is one universal dmg, offered to every Mac
        blocks = b.blocks_for([rel("v1.4.0", assets=[
            "rookparcel-1.4.0-windows-x64.zip", "Rookparcel-1.4.0-macos.dmg",
            "rookparcel-nox-1.4.0-macos-arm64.tar.gz", "rookparcel-nox-1.4.0-macos-x86_64.tar.gz",
            "SHA256SUMS"])], REPO)
        hero, files = blocks["hero-download"], blocks["files-macos"]
        self.assertIn("For a Mac (Apple silicon or Intel)", hero)
        self.assertIn("Rookparcel-1.4.0-macos.dmg", hero)
        self.assertNotIn("Intel Macs", hero)
        self.assertIn("Rookparcel-1.4.0-macos.dmg", files)
        self.assertIn("macOS 26 Tahoe or newer", files)  # D95
        self.assertNotIn("GTK", files)
        self.assertNotIn("macOS 15", files)
        self.assertIn('href="#gatekeeper"', files)
        self.assertIn('href="install.html#macos"', files)
        self.assertNotIn("right-click", files)  # macOS 15 and newer have no such way in
        self.assertEqual(blocks["files-other"], "")
        # the dmg row comes first, without an architecture
        self.assertLess(files.index("Rookparcel-1.4.0-macos.dmg"), files.index("macos-arm64.tar.gz"))
        self.assertNotIn("Disk image · ", files)

    def test_native_dmg_preferred(self):
        # a release carrying both disk images points Macs at the native one
        blocks = b.blocks_for([rel("v1.4.0", assets=[
            "Rookparcel-1.4.0-arm64.dmg", "Rookparcel-1.4.0-macos.dmg"])], REPO)
        hero = blocks["hero-download"]
        self.assertIn("Rookparcel-1.4.0-macos.dmg", hero)
        self.assertNotIn("Rookparcel-1.4.0-arm64.dmg", hero)
        files = blocks["files-macos"]
        self.assertLess(files.index("Rookparcel-1.4.0-macos.dmg"), files.index("Rookparcel-1.4.0-arm64.dmg"))

    def test_escaping(self):
        data = [rel("v1.0.0", assets=['rookparcel-1.0.0-windows-x64.zip', '<b>"x"</b>'])]
        blocks = b.blocks_for(data, REPO)
        self.assertNotIn("<b>", blocks["files-other"])
        self.assertIn("&lt;b&gt;&quot;x&quot;&lt;/b&gt;", blocks["files-other"])

    def test_fill(self):
        text = "a<!-- build:x -->old<!-- /build:x -->b<!-- build:keep -->in<!-- /build:keep -->c"
        self.assertEqual(b.fill(text, {"x": "NEW", "keep": lambda s: s.upper()}), "aNEWbINc")
        with self.assertRaises(b.BuildError):
            b.fill("<!-- build:nope -->x<!-- /build:nope -->", {})
        with self.assertRaises(b.BuildError):
            b.fill("<!-- build:x -->never closed", {"x": ""})

    def test_sizes(self):
        self.assertEqual(b.human_size(1263), "1.2 kB")
        self.assertEqual(b.human_size(4503783), "4.3 MB")
        self.assertEqual(b.human_size(127_000_000), "121 MB")
        self.assertEqual(b.human_size(512), "512 B")


def article(eid, date, title=None, lede="Short.", body="<ul><li>x</li></ul>"):
    title = title if title is not None else f"Rookparcel {eid[1:]}"
    return (f'<article class="news-entry" id="{eid}" data-date="{date}">'
            f'<h2><a href="#{eid}"><time>{date}</time> — <span class="news-title">{title}</span></a></h2>'
            f'<p class="news-lede">{lede}</p>{body}</article>')


class News(unittest.TestCase):
    SITE_URL = "https://balls0fsteel.github.io/Rookparcel/"

    def test_real_page(self):
        entries = b.parse_news((HERE / "news.html").read_text(encoding="utf-8"))
        ids = [e.id for e in entries]
        self.assertEqual(len(ids), len(set(ids)))
        for e in entries:
            if b.version_of(e.id):  # a release: v and the version
                self.assertTrue(e.id.startswith("v"), e.id)
                self.assertEqual(e.title, f"Rookparcel {e.id[1:]}")
            else:  # an announcement: a word id, never one that looks like a release
                self.assertRegex(e.id, r"^[a-z][a-z0-9-]*$")
                self.assertFalse(e.id.startswith("v") and e.id[1:2].isdigit(), e.id)
            self.assertTrue(e.lede)
        # newest first, by date and, within a day, by version
        self.assertEqual([e.date for e in entries], sorted((e.date for e in entries), reverse=True))
        versions = [e.id[1:] for e in entries if b.version_of(e.id)]
        self.assertEqual(versions, sorted(versions, key=b.semver_key, reverse=True))

    def test_parse(self):
        text = "<main>" + article("v1.1.0", "2026-10-28", lede="A <code>x</code> &amp; y.") \
               + '<article class="other">ignored</article>' + article("v1.0.1", "2026-10-27") + "</main>"
        e1, e2 = b.parse_news(text)
        self.assertEqual((e1.id, e1.date, e1.title), ("v1.1.0", "2026-10-28", "Rookparcel 1.1.0"))
        self.assertEqual(e1.lede, "A <code>x</code> &amp; y.")
        self.assertTrue(e1.body.startswith('<p class="news-lede">'))
        self.assertEqual(e2.id, "v1.0.1")

    def test_rejects(self):
        bad = [
            "<p>no entries</p>",
            article("v1.0.0", "2026-10-26") + article("v1.0.1", "2026-10-27"),  # oldest first
            article("v1.0.0", "2026-10-26") + article("v1.0.0", "2026-10-26"),  # same id twice
            article("v1.0.0", "26 Oct 2026"),
            article("v1.0.0", "2026-02-30"),
            article("", "2026-10-26"),
            article("v1.0.0", "2026-10-26").replace('class="news-lede"', 'class="x"'),
            article("v1.0.0", "2026-10-26").replace("news-title", "x"),
        ]
        for text in bad:
            with self.assertRaises(b.BuildError, msg=text):
                b.parse_news(text)

    def test_feed(self):
        entries = b.parse_news(
            article("v1.1.0", "2026-10-28", title="Rookparcel 1.1.0 &amp; &lt;more&gt;",
                    body='<p><a href="faq.html#search">FAQ</a> <a href="#v1.0.1">older</a> '
                         '<a href="https://example.com/x">out</a> <img src="img/a.png" alt=""></p>')
            + article("v1.0.1", "2026-10-27"))
        text = b.atom_feed(entries, self.SITE_URL)
        root = ET.fromstring(text.encode("utf-8"))
        ns = {"a": "http://www.w3.org/2005/Atom"}
        for tag in ("title", "id", "updated", "author/a:name"):
            self.assertIsNotNone(root.find(f"a:{tag}", ns), tag)
        self.assertEqual(root.find("a:id", ns).text, "tag:balls0fsteel.github.io,2026:Rookparcel/news")
        self.assertEqual(root.find("a:updated", ns).text, "2026-10-28T00:00:00Z")
        self.assertEqual(root.find("a:link[@rel='self']", ns).get("href"), self.SITE_URL + "news.atom")
        self.assertEqual(root.find("a:link[@rel='alternate']", ns).get("href"), self.SITE_URL + "news.html")
        items = root.findall("a:entry", ns)
        self.assertEqual(len(items), 2)
        first = items[0]
        self.assertEqual(first.find("a:title", ns).text, "Rookparcel 1.1.0 & <more>")
        self.assertEqual(first.find("a:id", ns).text, "tag:balls0fsteel.github.io,2026:Rookparcel/news/v1.1.0")
        self.assertEqual(first.find("a:link", ns).get("href"), self.SITE_URL + "news.html#v1.1.0")
        for tag in ("id", "title", "updated", "published", "summary", "content"):
            self.assertIsNotNone(first.find(f"a:{tag}", ns), tag)
        content = first.find("a:content", ns)
        self.assertEqual(content.get("type"), "html")
        self.assertIn(f'href="{self.SITE_URL}faq.html#search"', content.text)
        self.assertIn(f'href="{self.SITE_URL}news.html#v1.0.1"', content.text)
        self.assertIn('href="https://example.com/x"', content.text)
        self.assertIn(f'src="{self.SITE_URL}img/a.png"', content.text)
        self.assertEqual(first.find("a:summary", ns).text, "Short.")
        # ids do not depend on anything but the site and the entry
        again = b.atom_feed(entries[1:], self.SITE_URL)
        self.assertIn("<id>tag:balls0fsteel.github.io,2026:Rookparcel/news/v1.0.1</id>", again)

    def test_site_url(self):
        self.assertEqual(b.site_url_for("Balls0fSteel/Rookparcel"), self.SITE_URL)
        root_feed = b.atom_feed(b.parse_news(article("v1.0.0", "2026-10-26")), "https://example.org/")
        self.assertIn("<id>tag:example.org,2026:news</id>", root_feed)

    def test_latest_news(self):
        entries = b.parse_news(article("v1.1.17", "2026-10-30", lede="Search <code>x</code>.")
                               + article("v1.1.7", "2026-10-30"))
        line = b.latest_news_block(entries)
        self.assertIn('href="news.html#v1.1.17"', line)
        self.assertIn("Rookparcel 1.1.17", line)
        self.assertIn('<time datetime="2026-10-30">30 October 2026</time>', line)
        self.assertIn("Search <code>x</code>.", line)
        self.assertNotIn("1.1.7<", line)


class InstallGuide(unittest.TestCase):
    PAGE = (Path(__file__).parent / "install.html").read_text(encoding="utf-8")

    def test_linked_anchors_exist(self):
        for anchor in b.GUIDE_ANCHORS:
            self.assertIn(f'id="{anchor}"', self.PAGE, anchor)
            self.assertIn(f"#{anchor}", b.guide(anchor))

    def test_chooser_matches_the_paths(self):
        # every chooser button names a path of its own system, and every path has a button
        paths = {}
        for system in re.split(r'<section class="guide-sys', self.PAGE)[1:]:
            name = re.search(r'data-sys="([a-z]+)"', system).group(1)
            for path in re.findall(r'<section class="guide-path" id="([a-z0-9-]+)"', system):
                paths[path] = name
        self.assertEqual(len(paths), 7)  # macOS: 26 and the Terminal (D95 dropped 11-14)
        picked = {}
        for row in re.split(r'<div class="pick-row" data-for="', self.PAGE)[1:]:
            name = row.split('"', 1)[0]
            for path in re.findall(r'data-pick-path="([a-z0-9-]+)"', row.split("</div>\n      </div>")[0]):
                picked[path] = name
        self.assertEqual(picked, paths)

    def test_steps_are_numbered_in_order(self):
        for path in re.split(r'<section class="guide-path"', self.PAGE)[1:]:
            numbers = re.findall(r'<span class="num">(\d+)</span>', path.split("</section>")[0])
            self.assertEqual(numbers, [str(i + 1) for i in range(len(numbers))])
            self.assertGreaterEqual(len(numbers), 3)

    def test_dmg_guide_has_the_same_command(self):
        # the file in the disk image and the page give the same way past Gatekeeper
        dmg = (Path(__file__).parent.parent / "packaging" / "macos"
               / "How to open Rookparcel.html").read_text(encoding="utf-8")
        command = "xattr -dr com.apple.quarantine /Applications/Rookparcel.app"
        for text in (dmg, self.PAGE):
            self.assertIn(command, text)
            self.assertIn("Open Anyway", text)
        self.assertNotIn("<script", dmg)
        self.assertNotRegex(dmg, r'(src|href)="(?!https://balls0fsteel\.github\.io/Rookparcel/)')


class Languages(unittest.TestCase):
    def test_each_table_has_every_string_and_no_other(self):
        keys = set(b.all_strings())
        for code in b.LANGS:
            if code == "en":
                continue
            table = b.load_strings(code)
            self.assertEqual(sorted(keys - set(table)), [], f"site/i18n/{code}.json lacks these")
            self.assertEqual(sorted(set(table) - keys), [], f"site/i18n/{code}.json: not used")

    def test_translations_keep_the_marks(self):
        for code in b.LANGS:
            if code == "en":
                continue
            for key, text in b.load_strings(code).items():
                self.assertEqual(sorted(re.findall(r"\{\w+\}", key)), sorted(re.findall(r"\{\w+\}", text)),
                                 f"{code}: {key!r}")
                self.assertEqual(key.count("<code>"), text.count("<code>"), f"{code}: {key!r}")

    def test_t_formats_and_falls_back(self):
        b.set_lang("en")
        self.assertEqual(b.t("Published {date}", date="today"), "Published today")
        b._lang.update(code="xx", table={"Name": "Nom"}, missing=set())
        self.assertEqual(b.t("Name"), "Nom")
        self.assertEqual(b.t("Size"), "Size")
        self.assertEqual(b._lang["missing"], {"Size"})
        b.set_lang("en")

    def test_lang_of(self):
        self.assertEqual(b.lang_of(Path("index.html")), "en")
        self.assertEqual(b.lang_of(Path("fr/index.html")), "fr")
        self.assertEqual(b.lang_of(Path("img/x.html")), "en")


class WholeBuild(unittest.TestCase):
    def test_toolbar_icons_in_every_language(self):
        sprite = ET.parse(HERE / "img" / "icons.svg")
        symbols = {element.get("id") for element in sprite.findall("{*}symbol")}
        for page in HERE.rglob("*.html"):
            text = page.read_text(encoding="utf-8")
            toolbar = text.split('<ul class="toolbar">')[1].split("</ul>")[0]
            self.assertIn('icons.svg#i-help"', toolbar, page)
            self.assertIn('icons.svg#i-guide"', toolbar, page)
            for icon in re.findall(r'icons\.svg#([^"]+)', text):
                self.assertIn(icon, symbols, page)

    def test_home_and_donate_offer_both_providers_in_all_languages(self):
        links = ["https://www.paypal.com/ncp/payment/2UDQNM8TGRUA4",
                 "https://github.com/sponsors/Balls0fSteel"]
        for code in b.LANGS:
            folder = HERE if code == "en" else HERE / code
            home = (folder / "index.html").read_text(encoding="utf-8")
            donate = (folder / "donate.html").read_text(encoding="utf-8")
            self.assertIn('href="donate.html"', home.split("</header>")[0], code)
            for page, group in [(home, "hero-support"), (donate, "cta-buttons")]:
                row = page.split(f'<p class="{group}">', 1)[1].split("</p>", 1)[0]
                self.assertCountEqual(re.findall(r'href="([^"]+)"', row), links, code)

    def test_search_console_verification_only_on_root_homepage(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "_site"
            with patch.dict(b.os.environ, GOOGLE_SITE_VERIFICATION="test_example-123"):
                b.build(out, SAMPLE, REPO, "/Rookparcel/")
            tag = '<meta name="google-site-verification" content="test_example-123">'
            for path in out.rglob("*.html"):
                text = path.read_text(encoding="utf-8")
                if path == out / "index.html":
                    self.assertEqual(text.split("</head>")[0].count(tag), 1)
                else:
                    self.assertNotIn("google-site-verification", text, path)
            with patch.dict(b.os.environ, GOOGLE_SITE_VERIFICATION=""):
                b.build(out, SAMPLE, REPO, "/Rookparcel/")
                self.assertNotIn("google-site-verification", (out / "index.html").read_text(encoding="utf-8"))
            with patch.dict(b.os.environ, GOOGLE_SITE_VERIFICATION='<meta name="bad">'):
                with self.assertRaises(b.BuildError):
                    b.build(out, SAMPLE, REPO, "/Rookparcel/")

    def test_sitemap_and_translated_pages(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "_site"
            b.build(out, SAMPLE, "Example/Client", "/Client/")
            base = "https://example.github.io/Client/"
            public = {p.relative_to(out): base + p.relative_to(out).as_posix().removesuffix("index.html")
                      for p in out.rglob("*.html") if p.name != "404.html"}
            root = ET.parse(out / "sitemap.xml").getroot()
            ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9"}
            self.assertEqual(root.tag, "{" + ns["s"] + "}urlset")
            locations = [node.text for node in root.findall("s:url/s:loc", ns)]
            self.assertCountEqual(locations, public.values())
            self.assertEqual(len(locations), len(set(locations)))
            self.assertNotIn('rel="canonical"', (out / "404.html").read_text(encoding="utf-8"))
            for path, url in public.items():
                with self.subTest(page=path):
                    head = (out / path).read_text(encoding="utf-8").split("</head>")[0]
                    self.assertEqual(re.findall(r'<link rel="canonical" href="([^"]+)"', head), [url])
                    links = re.findall(r'<link rel="alternate" hreflang="([^"]+)" href="([^"]+)"', head)
                    expected = [(p.parent.name or "en", dest) for p, dest in public.items()
                                if p.name == path.name]
                    if len(expected) > 1:
                        expected.append(("x-default", public[Path(path.name)]))
                    self.assertCountEqual(links, expected)

    def test_guides_in_every_language(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "_site"
            self.assertEqual(b.build(out, SAMPLE, REPO, "/Rookparcel/"), [])
            self.assertFalse((out / "guides").exists())
            titles, descriptions = set(), set()
            self.assertCountEqual([slug for group in b.GUIDE_GROUPS.values() for slug in group],
                                  b.GUIDES.keys())
            readme = (b.ROOT / "README.md").read_text(encoding="utf-8")
            for slug in ["guides", *b.GUIDES]:
                self.assertIn(f"https://balls0fsteel.github.io/Rookparcel/{slug}.html", readme)
            for code in b.LANGS:
                sub = "" if code == "en" else code
                folder = out / sub
                up = "" if code == "en" else "../"
                data = json.loads((HERE / "guides" / f"{code}.json").read_text(encoding="utf-8"))
                for name in data["wiki"].values():
                    self.assertTrue((b.ROOT / "docs/wiki" / sub / f"{name}.md").is_file(), name)
                home = (folder / "index.html").read_text(encoding="utf-8")
                index = (folder / "guides.html").read_text(encoding="utf-8")
                self.assertIn('href="guides.html"', home)
                self.assertIn('href="guides.html"', (folder / "docs.html").read_text(encoding="utf-8"))
                self.assertIn(f'<h1>{b.esc(data["index"]["title"])}</h1>', index)
                titles.add(re.search(r"<title>(.*?)</title>", index).group(1))
                descriptions.add(re.search(r'<meta name="description" content="([^"]+)"', index).group(1))
                for slug in b.GUIDES:
                    with self.subTest(code=code, guide=slug):
                        self.assertIn(f'href="{slug}.html"', home)
                        self.assertEqual(index.count(f'href="{slug}.html"'), 1)
                        self.assertIn(b.esc(data["pages"][slug]["summary"]), index)
                        text = (folder / f"{slug}.html").read_text(encoding="utf-8")
                        self.assertIn('href="guides.html"', text)
                        self.assertNotIn("<!-- build:", text)
                        self.assertIn(f'<html lang="{code}">', text)
                        self.assertEqual(text.count("<h1>"), 1)
                        self.assertEqual(text.count("<section>"), 3)
                        self.assertIn(f'<h1>{b.esc(data["pages"][slug]["title"])}</h1>', text)
                        self.assertIn(f'>{b.esc(data["download"])}</a>', text)
                        for lang in b.LANGS:
                            prefix = "" if lang == "en" else lang + "/"
                            self.assertIn(f'href="{up}{prefix}{slug}.html" hreflang="{lang}"', text)
                        titles.add(re.search(r"<title>(.*?)</title>", text).group(1))
                        descriptions.add(re.search(r'<meta name="description" content="([^"]+)"', text).group(1))
            self.assertEqual(len(titles), 45)
            self.assertEqual(len(descriptions), 45)

    def test_comparisons_match_verified_runs(self):
        path = b.ROOT / "docs/benchmarks" / b.BENCH_FILE
        rows = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
        self.assertEqual(len(rows), 40)
        readme = (b.ROOT / "README.md").read_text(encoding="utf-8")
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "_site"
            self.assertEqual(b.build(out, SAMPLE, REPO, "/Rookparcel/"), [])
            for client, label in b.CLIENTS.items():
                samples = [r for r in rows if r["client"] == client]
                self.assertTrue(all(label.split()[1] in r["version"] for r in samples))
                many = [r for r in samples if r.get("count") == 10000]
                transfer = [r for r in samples if r.get("mib") == 1024]
                self.assertEqual(sorted(r["run"] for r in many), [1, 2, 3])
                self.assertEqual(sorted(r["run"] for r in transfer), [1, 2, 3, 4, 5])
                self.assertTrue(all(r["count_seen"] == 10000 for r in many))
                self.assertTrue(all(r["verified"] for r in transfer))
                rss = statistics.median(r["restarted_rss_mb"] for r in many)
                values = [f'{statistics.median(r[k] for r in many):.2f}' for k in ("add_s", "restart_s")]
                total = statistics.median(r["seconds"] for r in transfer)
                cpu = statistics.median(r["cpu_s_per_gib_total"] for r in transfer)
                rate = statistics.median(8589.934592 / (r["seconds"] - r["first_byte_s"]) for r in transfer)
                line = next(line for line in readme.splitlines() if line.startswith("| ") and label in line)
                for value in [*values, f"{rss:,.1f} MiB", f"{total:.2f}", f"{cpu:.2f}"]:
                    self.assertIn(value, line)
                for code in b.LANGS:
                    folder = out if code == "en" else out / code
                    page = (folder / "benchmarks.html").read_text(encoding="utf-8")
                    self.assertIn(path.name, page)
                    self.assertIn('href="benchmarks.html" aria-current="page"', page)
                    self.assertEqual(page.count("<h1"), 1)
                    self.assertNotIn("<!-- build:", page)
                    self.assertIn(f"/Rookparcel/{'' if code == 'en' else code + '/'}benchmarks.html", readme)
                    def local(s):
                        return s if code == "en" else s.replace(".", ",")
                    name, version = label.split()
                    parts = page.split(f'<th scope="row">{name} <small>{version}</small></th>')
                    self.assertEqual(len(parts), 3)
                    for part, expected in zip(parts[1:], [values + [f"{rss:.1f}"],
                                                          [f"{total:.2f}", f"{rate:.0f}", f"{cpu:.2f}"]]):
                        self.assertEqual(re.findall(r'<td class="num">([^<]+)</td>', part.split("</tr>")[0]),
                                         [local(s) for s in expected])
                    pages = {"rookparcel": ["index", "large-torrent-libraries", "rookparcel-vs-qbittorrent",
                                             "rookparcel-vs-transmission"],
                             "qbittorrent": ["index", "large-torrent-libraries", "rookparcel-vs-qbittorrent"],
                             "transmission": ["rookparcel-vs-transmission"]}
                    for slug in pages.get(client, []):
                        text = (folder / f"{slug}.html").read_text(encoding="utf-8")
                        self.assertIn('href="benchmarks.html#current"', text)
                        unit = "Mio" if code == "fr" else "MiB"
                        memory = f"{local(f'{rss:.1f}')} {unit}"
                        self.assertIn(f"<strong>{memory}</strong>", text)
                        if slug.startswith("rookparcel-vs-"):
                            prose = text.split('<div class="guide-side">')[0]
                            for val in [memory, local(f"{cpu:.2f}"), local(f"{total:.2f}")]:
                                self.assertIn(val, prose, (code, slug))

    def test_store_profile_warning_in_every_language(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "_site"
            b.build(out, SAMPLE, REPO, "/Rookparcel/")
            for code in b.LANGS:
                folder = out if code == "en" else out / code
                page = (folder / "download.html").read_text(encoding="utf-8")
                card = page.split('data-for="windows" hidden>')[1].split("</div>")[0]
                warning = "Uninstalling the Store app deletes its private profile."
                self.assertIn(f'<strong>{b.load_strings(code).get(warning, warning)}</strong>', card, code)
                self.assertIn('href="#store"', card, code)
                details = page.split('id="store">')[1].split('class="cta-buttons"')[0]
                self.assertIn('class="note store-profile"', details, code)
                self.assertIn('href="faq.html#settings"', details, code)

    def test_build_from_sample(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "_site"
            warnings = b.build(out, SAMPLE, REPO, "/Rookparcel/")
            self.assertEqual((out / "update.txt").read_bytes(), (
                Manifest.HEAD + "stable=1.0.0\nprerelease=1.1.0-rc.10\n").encode("utf-8"))
            self.assertTrue((out / ".nojekyll").is_file())
            for page in ("index.html", "download.html", "faq.html", "docs.html", "404.html",
                         "news.html", "benchmarks.html", "donate.html", "install.html"):
                text = (out / page).read_text(encoding="utf-8")
                self.assertNotIn("<!-- build:", text, page)
                nav = text.split('<ul class="toolbar">')[1].split("</ul>")[0]
                self.assertIn(f'href="https://github.com/{REPO}/discussions">Forum</a>', nav, page)
                self.assertIn('href="news.html"', nav, page)  # every page links the news

            # the feed: well-formed Atom, an entry per news entry, newest first
            news = b.parse_news((out / "news.html").read_text(encoding="utf-8"))
            feed = ET.fromstring((out / "news.atom").read_bytes())
            ns = {"a": "http://www.w3.org/2005/Atom"}
            self.assertEqual(feed.tag, "{http://www.w3.org/2005/Atom}feed")
            ids = [e.find("a:id", ns).text for e in feed.findall("a:entry", ns)]
            self.assertEqual(ids, [f"tag:balls0fsteel.github.io,2026:Rookparcel/news/{e.id}" for e in news])
            index = (out / "index.html").read_text(encoding="utf-8")
            self.assertIn(f'<a href="news.html#{news[0].id}">{news[0].title}</a>', index)
            self.assertIn('type="application/atom+xml"', (out / "news.html").read_text(encoding="utf-8"))
            for size in b.ICON_SIZES:
                self.assertEqual(b.png_size(out / "img" / f"icon-{size}.png"), (size, size))
            # every page's favicon links carry the icon's hash, so browsers drop an old icon
            stamp = b.icon_version(out / "img")
            for page in out.glob("*.html"):
                text = page.read_text(encoding="utf-8")
                self.assertIn(f'href="img/icon-32.png?v={stamp}"', text, page.name)
                self.assertNotIn('href="img/icon-32.png"', text, page.name)
            self.assertFalse((out / "build.py").exists())
            self.assertFalse((out / "testdata").exists())
            self.assertFalse(any(out.glob("test_*.py")))
            self.assertIn('<base href="/Rookparcel/">', (out / "404.html").read_text(encoding="utf-8"))

            # the languages: each folder's pages, the menu and the translated blocks
            self.assertIn('href="fr/download.html" hreflang="fr"',
                          (out / "download.html").read_text(encoding="utf-8"))
            self.assertIn('href="fr/index.html" hreflang="fr"',  # no French news page
                          (out / "news.html").read_text(encoding="utf-8"))
            for code in b.LANGS:
                if code == "en":
                    continue
                for page in ("index.html", "download.html", "install.html", "faq.html",
                             "docs.html", "donate.html"):
                    text = (out / code / page).read_text(encoding="utf-8")
                    self.assertIn(f'<html lang="{code}"', text, f"{code}/{page}")
                    self.assertIn(f'href="../{page}" hreflang="en"', text, f"{code}/{page}")
                    self.assertIn(f'href="../img/icon-32.png?v={stamp}"', text, f"{code}/{page}")
                    self.assertIn(b.wiki_url(code), text, f"{code}/{page}")
                index = (out / code / "index.html").read_text(encoding="utf-8")
                self.assertIn(f'href="../news.html#{news[0].id}"', index, code)
                b.set_lang(code)
                self.assertIn(b.t("Which file do I need?"), index, code)
                self.assertIn(b.t("Starting it"), (out / code / "download.html").read_text(encoding="utf-8"))
                b.set_lang("en")
            # the main screenshot is added to site/img separately; nothing else may be missing
            self.assertEqual([w for w in warnings if "screenshot-windows.png" not in w], [])

            # a second build replaces the first
            b.build(out, None, REPO, "/Rookparcel/")
            self.assertEqual((out / "update.txt").read_text(encoding="utf-8"), Manifest.HEAD)

    def test_refuses_foreign_folder(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "precious.txt").write_text("keep me", encoding="utf-8")
            with self.assertRaises(b.BuildError):
                b.prepare_out(Path(tmp))
            self.assertTrue((Path(tmp) / "precious.txt").exists())
        with self.assertRaises(b.BuildError):
            b.prepare_out(HERE)
        with self.assertRaises(b.BuildError):
            b.prepare_out(HERE.parent)

    def test_link_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            (out / "a.html").write_text(
                '<a href="b.html#there">ok</a><a href="b.html#gone">bad anchor</a>'
                '<img src="missing.png" alt=""><a href="/rooted.html">rooted</a>'
                '<a href="https://example.com/x">external</a><a href="#self">self</a>'
                '<p id="self"></p>', encoding="utf-8")
            (out / "b.html").write_text('<h2 id="there">x</h2>', encoding="utf-8")
            problems = b.check_links(out, "/Rookparcel/")
            self.assertEqual(len(problems), 3, problems)
            self.assertTrue(any("#gone" in p for p in problems))
            self.assertTrue(any("missing.png" in p for p in problems))
            self.assertTrue(any("rooted" in p for p in problems))


if __name__ == "__main__":
    unittest.main()

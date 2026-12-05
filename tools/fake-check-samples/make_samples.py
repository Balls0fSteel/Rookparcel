"""Writes the fake download check's sample torrents (metadata only: no peer has their data).

Each torrent's piece hashes are random, no tracker is listed, so nothing can ever download.
"""
import hashlib
import os
import random
import sys

MB = 1_000_000
KB = 1_000


def be(x):
    if isinstance(x, int):
        return b"i%de" % x
    if isinstance(x, str):
        x = x.encode("utf-8")
    if isinstance(x, bytes):
        return b"%d:%s" % (len(x), x)
    if isinstance(x, list):
        return b"l" + b"".join(be(i) for i in x) + b"e"
    if isinstance(x, dict):
        return b"d" + b"".join(be(k) + be(x[k]) for k in sorted(x)) + b"e"
    raise TypeError(x)


# (file name, torrent name, [(path, size)])
SAMPLES = [
    # held: strong signs
    ("01 Held - a film that is a program", "New.Movie.2025.1080p.WEB-DL.x264",
     [("New.Movie.2025.1080p.WEB-DL.x264.mp4.exe", 3 * MB), ("readme.txt", 2 * KB)]),
    ("02 Held - a hidden character before .exe", "Holiday Video 2024",
     [("Holiday Video 2024.mkv​.exe", 2 * MB), ("cover.jpg", 80 * KB)]),
    ("03 Held - a film locked in an archive", "Big New Film 2026 1080p WEB-DL x264",
     [("Big.New.Film.rar", 1_200 * MB), ("Password.txt", 100), ("Get the password here.url", 50)]),
    ("04 Held - a codec in a film (Skip offered)", "Old.Movie.2020.1080p.BluRay.x264",
     [("Old.Movie.2020.1080p.BluRay.x264.mkv", 2_000 * MB), ("Codec Installer.exe", 1 * MB),
      ("Old.Movie.nfo", 3 * KB)]),
    ("05 Held - a program in an album", "Some Artist - Some Album (2019) [FLAC]",
     [("01 - First Song.flac", 30 * MB), ("02 - Second Song.flac", 32 * MB),
      ("03 - Third Song.flac", 28 * MB), ("Player.exe", 2 * MB)]),
    ("06 Held - a script in a book", "Some Author - Some Book [EPUB]",
     [("Some Book.epub", 3 * MB), ("Read me first.vbs", 1 * KB)]),
    ("07 Held - several reasons at once", "Blockbuster 2029 1080p WEB-DL",
     [("Blockbuster.2029.mkv", 200 * MB), ("Codec.exe", 1 * MB), ("Watch Full Movie HD.url", 100)]),
    # marked: weak signs
    ("08 Marked - too small for 1080p", "Small.Film.2019.1080p.BluRay.x264",
     [("Small.Film.2019.1080p.BluRay.x264.mkv", 250 * MB)]),
    ("09 Marked - a year still to come", "Sequel 2028 1080p WEB-DL",
     [("Sequel.2028.1080p.WEB-DL.mkv", 2_000 * MB)]),
    ("10 Marked - only WMV video", "Some Film 2024 1080p WEB-DL",
     [("Some.Film.2024.1080p.wmv", 1_500 * MB)]),
    ("11 Marked - a link to watch elsewhere", "Other Film 2024 1080p WEB-DL",
     [("Other.Film.2024.1080p.mkv", 1_500 * MB), ("Watch Full Movie HD.url", 100)]),
    ("12 Marked - a film without video", "Third Film 2024 1080p WEB-DL",
     [("Third.Film.2024.iso", 1_500 * MB), ("cover.jpg", 50 * KB)]),
    ("13 Marked - the video only in an archive", "Fourth.Film.2016.1080p.BluRay.x264-GRP",
     [("fourth.film.rar", 1_000 * MB), ("fourth.film.r00", 1_000 * MB), ("fourth.film.nfo", 5 * KB)]),
    ("14 Marked - a program in a course", "Udemy - Python Bootcamp",
     [("01 Intro.mp4", 200 * MB), ("02 Setup.mp4", 300 * MB), ("python-installer.exe", 25 * MB)]),
    # clean: no false alarm
    ("15 Clean - an ordinary film", "Fine.Movie.2020.1080p.BluRay.x264-GRP",
     [("Fine.Movie.2020.1080p.BluRay.x264-GRP.mkv", 8_000 * MB), ("Fine.Movie.nfo", 3 * KB),
      ("Sample/sample.mkv", 50 * MB)]),
    ("16 Clean - software with an installer", "Editor 4.2.1 x64",
     [("setup.exe", 50 * MB), ("readme.txt", 1 * KB)]),
    ("17 Clean - a film with RARBG's small exe", "Movie.2018.1080p.BluRay.x264-RARBG",
     [("Movie.2018.1080p.BluRay.x264-RARBG.mp4", 2_000 * MB), ("RARBG_DO_NOT_MIRROR.exe", 99),
      ("RARBG.txt", 30)]),
    ("18 Clean - an album", "Some Artist - Other Album (2020) [MP3 320]",
     [("01 - Song.mp3", 9 * MB), ("02 - Song.mp3", 8 * MB), ("cover.jpg", 1 * MB)]),
]


def torrent(name, files, rng):
    total = sum(s for _, s in files)
    piece = 1 << 22  # 4 MiB
    while total // piece > 2000:
        piece <<= 1
    n = (total + piece - 1) // piece
    pieces = bytes(rng.getrandbits(8) for _ in range(20 * n))
    info = {
        "name": name,
        "piece length": piece,
        "pieces": pieces,
        "files": [{"length": s, "path": p.split("/")} for p, s in files],
    }
    meta = {
        "info": info,
        "comment": "Rookparcel fake download check sample: metadata only, nothing can download",
        "created by": "Rookparcel sample generator",
    }
    return be(meta), hashlib.sha1(be(info)).hexdigest()


def main():
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    rng = random.Random(93)
    for fname, name, files in SAMPLES:
        data, h = torrent(name, files, rng)
        with open(os.path.join(out, fname + ".torrent"), "wb") as f:
            f.write(data)
        print(h, fname)


main()

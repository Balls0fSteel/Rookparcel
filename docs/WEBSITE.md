# The website

<https://balls0fsteel.github.io/Rookparcel/> is Rookparcel's project site: what it is, the
downloads of the newest release, a short changelog (News, with an Atom feed), questions and answers, and pointers to the documentation and the
user guide (the [GitHub wiki](https://github.com/Balls0fSteel/Rookparcel/wiki), source in `docs/wiki`), in English, French, Spanish, German and Hungarian. It also serves `update.txt`, the
file Rookparcel's update check reads.

The site uses static HTML and CSS, local scripts and no external fonts, analytics, trackers or
cookies. `site/build.py` uses the Python 3 standard library to build the guides and fill in the
latest release from the GitHub releases API. The Pages workflow deploys the output in `_site/`.

## Files

| Path | What |
|---|---|
| `site/index.html` | Home page with downloads, a Windows preview, support links, guides, memory comparison and an expandable feature list. Keep the list complete when a feature ships. |
| `site/guides/<code>.json` | Text for the guide index and eight topic pages in each language. The build reuses each home page’s header and footer and copies the Gaming screenshot from the wiki. |
| `guides.html` (built) | Comparison, migration and setup guides. Linked from the home page, documentation and every topic page in the same language. |
| `sitemap.xml` (built) | All public HTML pages in all five languages, excluding the noindex error page. |
| `site/news.html` | News: a short entry per release, newest first (below) |
| `news.atom` (built) | The Atom feed of the news entries, written by the build from `news.html`; linked from `news.html` and the home page |
| `site/download.html` | Every file of the release on offer, how to start each, SmartScreen and Gatekeeper, the daemon, checksums, updating |
| `site/install.html` | The install guide: numbered steps per system and kind of file (installer, zip, AppImage, Flatpak, plain binaries, the Mac app by macOS version), with drawings of the SmartScreen, UAC and Gatekeeper dialogs (`.mock` in the stylesheet, no screenshots). Reached from the Download page (which stays the marked toolbar item), the home page and the FAQ; `build.py` links each file's "Starting it" text to its path (`GUIDE_ANCHORS`). The macOS steps are also in `packaging/macos/How to open Rookparcel.html`, which ships in the disk image: change the two together |
| `site/js/install.js` | The guide's chooser, on that page only: picks the visitor's system, shows one path and one step at a time (Back, Next, Show all steps), and follows the address's `#fragment`. Without it the page lists every path in full; nothing is stored |
| `site/faq.html` | The license in plain words, settings and portable mode, languages, the Web UI and remote mode, torrent search, Sonarr and Radarr, privacy and the update check, private trackers |
| `site/benchmarks.html` | Measurements beside other clients ([BENCHMARKS.md](BENCHMARKS.md)); its charts and tables between `<!-- bench:NAME -->` markers are written by `tools/bench/summarize.py RESULTS --fill site/benchmarks.html` |
| `site/docs.html` | The user guide (the wiki, in five languages), links to the documents in the repository, a command-line summary |
| `site/donate.html` | Every page's Donate link leads here. PayPal and GitHub Sponsors each have a button and a copyable address. Keep both links in sync with the home pages, README and `frontend::update::DONATION_METHODS`. The app's Open Donation Page button uses `frontend::update::DONATE_URL`. |
| `site/404.html` | Served by Pages for any missing path; its `<base>` makes its links start at the site's root |
| `site/css/style.css` | All styles: colour tokens for light and dark (`prefers-color-scheme`), layout down to 360 px |
| `site/js/site.js` | The script of the home and Download pages (about 20 lines): shows the visitor's own system's download line and marks its section; the pages work without it |
| `site/img/icons.svg` | The toolbar symbols are drawn for 18–20 px. FAQ uses `i-help` and Guide uses `i-guide` (an open book). The other symbols come from the app's bold family. CSS sets their colour. |
| `site/img/add-new-torrent.png` | A copy of `docs/screenshots/add-new-torrent.png` |
| `site/img/screenshot-windows.png` | The main window on Windows, shown on the home page (added separately; the build warns while it is missing) |
| `site/build.py` | The build (below) |
| `site/test_build.py` | Its tests; `site/testdata/releases.json` is a made-up releases answer they use (a stable release, newer pre-releases, a draft, a tag that is no version, an unknown file) |

The app icon is not copied into `site/`: the build takes 16, 32, 64, 128 and 256 px from
`assets/patina-icons/exports/app/<family>/`, the family `assets/patina-icons/app-icon.txt`
names, so the site follows the app when the brand changes. The header uses the 64 and 128 px
stamps so the same bird appears at both pixel densities. The build adds `?v=<hash of the
icon PNGs>` to every page's favicon and `apple-touch-icon` links: browsers keep a favicon per
page and ignore a changed file at the same URL, so only a new URL makes them show a new icon. Screenshots should stay small (a PNG
of the window at 100 % scaling, run through an optimiser); the build gives every local PNG
`<img>` without a size its `width` and `height`, so the page does not jump while it loads.

## Languages

English pages are at the root of `site/`; `site/fr/`, `es/`, `de/` and `hu/` hold translated
copies of `index`, `download`, `install`, `faq`, `docs` and `donate` (News, Privacy and the
404 page are English only, and the translated pages link them with `hreflang="en"`). A
translated page is the English one with `lang="<code>"`, `../` in front of `css/`, `img/`, `js/`,
`news.html` and `news.atom`, the toolbar's Guide pointing at that language's
wiki home, and the same ids, classes, `data-*` attributes and build blocks. **When an English
page changes, change its four copies too.**

- `<!-- build:langs -->` (in the top bar) becomes the language list: the same page in each
  language where it exists, else that language's home page. `<!-- build:alternates -->` (in
  `<head>`) becomes a self-referencing canonical URL and absolute, reciprocal `hreflang` links
  for the languages that have the page. English is the fallback (`x-default`) for translated pages.
  `build.py`'s `LANGS` and `WIKI_HOME` list the languages.
- The texts the build writes (download buttons, file tables, "Starting it", dates) go through
  `t()`; `site/i18n/<code>.json` maps each English text to its translation, keeping `{name}`
  marks and `<code>` parts. The build warns about a missing translation; `test_build.py`
  checks that each table has exactly the texts `all_strings()` finds. A new `t("...")` in the
  build needs a line in all four tables.
- `install.js` takes its button texts from `data-back`, `data-next`, `data-all`, `data-one`,
  `data-step` and `data-done` on `#guide` (English when absent).
- UI names on the translated pages come from the app's `crates/frontend/lang/<code>.lng`.

### Updating benchmarks

The current tables and charts share `benchmark_results()` in `site/build.py`.
The build computes medians from the verified JSON lines in `docs/benchmarks/`.
Update `BENCH_FILE`, `CLIENTS`, the README and all five `site/guides/*.json`
files together. The `results` section holds the localized benchmark page.
The English page keeps historical tests under `#previous`. Only its historical
charts use the older `--fill` command. Run the website tests before deploying.

### Adding a guide

Give each distinct question one stable slug in `GUIDES`, place it once in `GUIDE_GROUPS`,
then add the topic, summary, title and description to each language file. Link it from the
README. Keep versions and dates next to measurements. Use the same run for both clients
in a comparison and link to that run’s section on the benchmarks page.

The build lists pages after generating all translations. It uses directory URLs for home
pages and keeps the project path in every [canonical URL](https://developers.google.com/search/docs/crawling-indexing/consolidate-duplicate-urls),
[language link](https://developers.google.com/search/docs/specialty/international/localized-versions)
and [sitemap entry](https://developers.google.com/search/docs/crawling-indexing/sitemaps/build-sitemap).
The public sitemap is [sitemap.xml](https://balls0fsteel.github.io/Rookparcel/sitemap.xml).
The user-facing language menu still works in offline previews.

## Previewing it

From the repository root, with Python 3 (on Windows, the venv's `python.exe`):

```bash
python3 site/build.py                     # the real releases, from the API (60 requests an hour without a token)
python3 -m http.server 8000 --directory _site
```

A token in `GITHUB_TOKEN` or `GH_TOKEN` is used when set. Then open <http://127.0.0.1:8000/>.
Without the network, or to see a stable release, newer
pre-releases and an unknown file at once, build from the saved answer instead:

```bash
python3 site/build.py --releases-json site/testdata/releases.json
gh api repos/Balls0fSteel/Rookparcel/releases > releases.json   # a current answer to save
```

`404.html` links from `/Rookparcel/`, as on Pages; add `--base-path /` to preview it at the root.
The build prints which release it chose, what `update.txt` says and any broken local link,
image or `#anchor`; `--strict` makes those fail the build. The tests:

```bash
python3 -m unittest discover -s site -v
```

`--out DIR` builds elsewhere. The build deletes the output folder first, so it refuses a folder
that is not an earlier build (one without `.nojekyll`), the repository and `site/`.

## What the build fills in

The pages carry `<!-- build:NAME -->...<!-- /build:NAME -->` blocks; the text between the
markers is what the raw file shows, and the build replaces it. An unknown name fails the build.

| Block | Where | Becomes |
|---|---|---|
| `hero-download` | home | Download button, release badge, date, notes and system-specific links. Windows shows the Store and the available installer and ZIP architectures. |
| `guide-links`, `memory-chart` | home | Links to all eight guides in this language and the January 2027 comparison with qBittorrent |
| `release` | download | the version on offer, its badge and links; a newer pre-release, if any |
| `files-windows`, `files-linux`, `files-macos` | download | that platform's files (name, kind, architecture, size) and how to start each kind, with the real file names |
| `files-other` | download | release files the build does not recognise, if any |
| `checksums` | download | the `SHA256SUMS` link and the SHA-256 GitHub recorded for each file |
| `latest-version` | every footer | the version on offer |
| `release-notes` | docs | a link to the release's notes |
| `latest-news` | home | a line with the newest `news.html` entry's date, title, first paragraph and links |
| `if-prerelease` | home, download | its own contents, kept only while the release on offer is a pre-release (or there is none) |
| `base` | 404 | `<base href="/Rookparcel/">` (`--base-path`) |

**Which release.** The published (non-draft) releases whose tag is a version (below), ordered by
semantic-versioning precedence: the highest stable release, or if there is none, the highest
pre-release, labelled "Release candidate" (an `rc` suffix) or "Pre-release". With a stable
release on offer, a higher pre-release gets a one-line pointer. Whether a release is a
pre-release is GitHub's flag, which the Release workflow sets from a `-` suffix.

**Which files.** By file name, from the release's actual asset list (`docs/RELEASING.md`), so a
release without a file simply has no link to it:

| Pattern (`<v>` the version) | Section, kind |
|---|---|
| `rookparcel-<v>-windows-{x64,arm64}-setup.exe` | Windows, installer |
| `rookparcel-<v>-windows-{x64,arm64}.zip` | Windows, portable zip |
| `Rookparcel-<v>-{x86_64,aarch64}.AppImage` | Linux, AppImage |
| `Rookparcel-<v>-{x86_64,aarch64}.flatpak` | Linux, Flatpak bundle |
| `rookparcel-<v>-linux-{x86_64,aarch64}.tar.gz` | Linux, plain binaries |
| `rookparcel-nox-<v>-{x86_64,aarch64}.AppImage` | Linux, headless AppImage |
| `Rookparcel-<v>-macos.dmg` | macOS, disk image (universal) |
| `Rookparcel-<v>-{arm64,x86_64}.dmg` | macOS, disk image of earlier releases (the GTK app) |
| `rookparcel-nox-<v>-macos-{arm64,x86_64}.tar.gz` | macOS, headless |
| `SHA256SUMS` | checksums |

A new kind of file needs a `Kind` in `KINDS` in `site/build.py` (pattern, section, title,
description, and its start steps in `how_to_start`) and a line in `Classification` in the tests.
If the releases cannot be read, every block links to the releases page on GitHub instead.

## News

`site/news.html` is the short changelog: one entry per published release, newest first, for
people who want to follow Rookparcel without reading the commit history or the full release
notes. The build reads its entries, writes `news.atom` (Atom, RFC 4287) and fills the home page's
`latest-news` line, so both follow the page. Each entry is:

```html
<article class="news-entry" id="v1.2.3" data-date="2026-11-20" aria-labelledby="v1.2.3-h">
  <h2 id="v1.2.3-h"><a href="#v1.2.3"><time datetime="2026-11-20">Fri 20 Nov 2026</time> — <span class="news-title">Rookparcel 1.2.3</span></a></h2>
  <p class="news-lede">One or two plain sentences: what the release is about.</p>
  <ul class="changes">
    <li><span class="tag tag-new">New</span><span class="vh">:</span> <span>One short, user-facing line.</span></li>
  </ul>
  <p class="news-note">Optional: what to know before updating.</p>
  <p class="news-links"><a href="https://github.com/Balls0fSteel/Rookparcel/releases/tag/v1.2.3">Download 1.2.3 on GitHub</a> · <a href="https://github.com/Balls0fSteel/Rookparcel/blob/main/docs/releases/1.2.3.md">Full release notes</a></p>
</article>
```

- `id` is `v` and the version, and never changes: it is the page's anchor and part of the feed
  entry's id (`tag:balls0fsteel.github.io,2026:Rookparcel/news/v1.2.3`), so a changed id shows up
  in feed readers as a new entry. `data-date` is the release's publication date, `YYYY-MM-DD`;
  the heading shows it as `Fri 20 Nov 2026`.
- 5 to 12 bullets, taken from the release notes' "New since" section and nothing beyond them.
  The tags are words, so they read without colour: `tag-new` (New), `tag-fix` (Fix),
  `tag-sec` (Security), `tag-plat` (Windows, GTK, Linux, macOS) and `tag-area` (Search, Web UI,
  RSS, \*arr, Daemon, Updates). The hidden colon keeps the line readable in feed readers.
- A release that was prepared but never published gets no entry; the next entry's note says it
  covers it.
- An announcement that is not a release (Rookparcel in the Microsoft Store, 2026-12-17) gets an
  entry of its own with a lower-case word id (`microsoft-store`), a plain title and links to
  where the news leads; it is never `v` and a number. The tests check versions only on release
  entries.

The build fails if an entry has no usable `id`, a bad `data-date`, no `news-title` or
`news-lede`, a repeated id, or entries out of date order. The tests check that the entries are
newest first by version too.

**When releasing:** write the entry at the top of `site/news.html` together with the release
notes, dated the day the release will be published. A push to `main` that changes `site/`
deploys at once, so push the entry when the release is published, not before (or the site
announces a release whose files are not there yet). Check it with
`python3 site/build.py --releases-json site/testdata/releases.json --strict` and the tests.

## Deploying

The Pages build reads the optional GitHub Actions repository variable
`GOOGLE_SITE_VERIFICATION`. Set it to the public content value from Search Console’s
HTML tag for the project URL prefix. Only the root homepage receives the tag.
Keep it in place across releases so Google can recheck ownership.

`.github/workflows/pages.yml` builds and deploys on:

- a push to `main` that changes `site/`, the workflow or `assets/patina-icons/app-icon.txt`;
- release events (`published`, `edited`, `deleted`, `unpublished`, `released`, `prereleased`),
  which the owner's actions on a release send. Events caused by a workflow's `GITHUB_TOKEN`
  start no workflow, so a release published by a workflow would wait for the next run below.
  A release event's run checks out `main`, not the release's tag;
- every Monday at 05:37 UTC, as a safety net;
- by hand: Actions > Pages > Run workflow, or `gh workflow run pages.yml`.

The build job (`contents: read`) runs the tests, then `site/build.py --require-releases` with
the workflow's `GITHUB_TOKEN`, and uploads `_site/` with `actions/upload-pages-artifact`
(`include-hidden-files` for `.nojekyll`). If the API cannot be read, the run fails and the
deployed site stays as it was, rather than being replaced by one whose `update.txt` names no
version. The deploy job (`pages: write`, `id-token: write`) runs `actions/configure-pages` and
`actions/deploy-pages`. Runs share the `pages` concurrency group: one deploys at a time, and a
newer run waiting replaces an older one waiting. GitHub Pages caches files for a few minutes, so
a new release reaches `update.txt` a little after its run.

## update.txt

The update check of Rookparcel (from 1.0.1 on) reads
<https://balls0fsteel.github.io/Rookparcel/update.txt> when it starts and every 12 hours, sending
only the User-Agent `Rookparcel/<version>`; Preferences > General > Privacy turns it off. The
app's parser follows this contract; change both together.

- UTF-8, LF line endings. Lines are `key=value`; a line starting with `#` is a comment. Unknown
  keys are ignored.
- `stable=<version>`: the highest published (non-draft) release that is not a pre-release.
- `prerelease=<version>`: the highest published pre-release, even when it is lower than `stable`.
- A key is left out when there is no such release. The file always exists: at worst it holds
  only the comments.
- A version is the release's tag without its leading `v`, and matches
  `^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$`; releases whose tags do not are skipped.
- "Highest" is semantic-versioning precedence: `1.0.0-rc.1` < `1.0.0-rc.2` < `1.0.0-rc.10` <
  `1.0.0` < `1.0.1`. Pre-release identifiers made of digits compare as numbers, others in ASCII
  order, digits sort before letters, and when every identifier of the shorter list equals the
  other's, the longer list is higher (`1.0.0-rc` < `1.0.0-rc.1`).
- `stable-<program>-below-<floor>=<version>` (D98, read from 1.2.153 and 1.3.0 on): the newest
  release of a line kept for systems the main line dropped. `site/build.py`'s `HELD` table
  lists them (program, floor, line `MAJOR.MINOR`); a line is written once the highest release is
  past it, naming that line's highest release. A program that says it runs below `floor`
  (`update::set_platform`) is offered this release instead of `stable=`, and no pre-release; of
  several lines for it, the lowest floor's. `floor` is dot-separated numbers compared part by
  part (`26` for macOS, a Windows build such as `10.0.22000`). Programs: `macos-app`
  (`Rookparcel.app`, the system's version from `NSProcessInfo`).

For example:

```
# Rookparcel update information: the newest releases at https://github.com/Balls0fSteel/Rookparcel/releases
# Read by Rookparcel's update check; written by .github/workflows/pages.yml.
stable=1.0.0
prerelease=1.0.0-rc.2
```

and after 1.3.0 dropped macOS 11 to 15 for `Rookparcel.app`:

```
stable=1.3.0
stable-macos-app-below-26=1.2.153
```

## One-time setup (the owner)

As of 2026-10-27 the repository's Pages site is set to "Deploy from a branch" (`main`, `/`),
which publishes the repository root through Jekyll, and the `github-pages` environment lets only
`main` deploy. Before the workflow can deploy:

1. **Settings > Pages > Build and deployment > Source: GitHub Actions.** The same with the CLI
   (an administrator's token):

   ```bash
   gh api -X PUT repos/Balls0fSteel/Rookparcel/pages -f build_type=workflow
   ```

   From then on, pushes to `main` no longer publish the repository root; the site is what this
   workflow deploys.
2. **Settings > Environments > github-pages > Deployment branches and tags: add a tag rule
   `v*`** beside the `main` branch rule. A release event's run is on the release's tag, and
   without this rule the deploy job is refused ("Tag ... is not allowed to deploy to
   github-pages due to environment protection rules"). With the CLI:

   ```bash
   gh api -X POST repos/Balls0fSteel/Rookparcel/environments/github-pages/deployment-branch-policies -f name='v*' -f type=tag
   ```

3. Once the workflow is on `main`, run it once by hand (Actions > Pages > Run workflow, or
   `gh workflow run pages.yml`) and check the site and
   <https://balls0fsteel.github.io/Rookparcel/update.txt>.

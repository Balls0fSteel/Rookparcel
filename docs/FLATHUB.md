# Help wanted: Rookparcel on Flathub

Rookparcel already ships a Flatpak: every release has `Rookparcel-<version>-x86_64.flatpak` and
`-aarch64.flatpak` on the [releases page](https://github.com/Balls0fSteel/Rookparcel/releases),
built on the GNOME 51 runtime. It is not on [Flathub](https://flathub.org), and **the maintainer
will not submit it**. If you would like Rookparcel on Flathub and are willing to submit it and
look after it there, you are welcome to. This page says what you would be taking on.

Before starting, open an issue titled "Flathub", so two people do not do the same work and the
maintainer can answer the open questions below.

## Read Flathub's AI policy first

Rookparcel is written largely with AI agents: the code, the documentation and the packaging in
this repository, including `packaging/flatpak/`. Flathub's
[requirements](https://docs.flathub.org/docs/for-app-authors/requirements) (section "Generative
AI policy") say, in short:

- the submitter must disclose AI-generated code, documentation and packaging in the app, naming
  which parts and roughly how much; reviewers decide at their discretion and may reject it;
- the Flathub manifest must contain **no** AI-generated or AI-assisted content, disclosed or not;
- AI tools must not open, write or answer in the submission pull request;
- the linter's exception requests must not involve an LLM in any way
  ([linter docs](https://docs.flathub.org/docs/for-app-authors/linter)).

So the honest disclosure is "most of the application", and the submission may be refused for
that alone. Please go in knowing that, and do not hide it: undisclosed AI material can get a
submitter banned.

## What you would write yourself

- **The manifest**, by hand, for the `flathub/io.github.balls0fsteel.Rookparcel` repository.
  Do not copy `packaging/flatpak/io.github.balls0fsteel.Rookparcel.yml`: it was written with
  agents, which Flathub does not accept for manifests. What the build needs: the GNOME 51
  runtime and SDK, the `org.freedesktop.Sdk.Extension.rust-stable` extension, a `git` source
  pinned to a release tag and its commit, an offline `cargo build --release --locked -p
  rookparcel-gtk` with the crates vendored by
  [flatpak-cargo-generator](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo)
  from `Cargo.lock`, then the binary, the desktop entry (`contrib/linux/`), the metainfo, the
  icons and the licence files installed under `/app`. The command the GUI runs is
  `rookparcel-gtk`.
- **The sandbox permissions and the reasons for them.** The current Flatpak uses the network,
  Wayland with X11 fallback, the GPU, the tray (`org.kde.StatusNotifierWatcher`),
  notifications, `--filesystem=home` and `xdg-download` (a torrent keeps writing to the folders
  the user chose, for days, and moves finished files to other folders), and
  `--system-talk-name=org.freedesktop.login1` (Auto Shutdown's suspend, hibernate and power
  off). The last two need exceptions from Flathub. [RELEASING.md](RELEASING.md), section
  "Flatpak", has the facts behind each; the reasons you give Flathub must be your own words.
  You may also decide to ask for less: without `home`, downloads only work in Downloads;
  without `login1`, Auto Shutdown can only quit the program.
- **The pull requests**: the submission to
  [flathub/flathub](https://github.com/flathub/flathub) (the `new-pr` branch, see Flathub's
  [submission guide](https://docs.flathub.org/docs/for-app-authors/submission)), and the
  exceptions to [flatpak-builder-lint](https://github.com/flathub/flatpak-builder-lint)
  (`flatpak_builder_lint/staticfiles/exceptions.json`), including the AI disclosure and your
  replies to reviewers.

## What the repository gives you

- **Release tags** (`v<version>`) with their commits, for the manifest's `git` source.
- **The metainfo**, `packaging/flatpak/io.github.balls0fsteel.Rookparcel.metainfo.xml`
  (AppStream; `appstreamcli validate` passes). It is part of the application, written with
  agents like the rest, so it belongs in the disclosure. Its first `<release>` always matches the
  version.
- **Screenshots**, `packaging/flatpak/screenshots/`: four window shots of the 1.2.96 Flatpak on
  GNOME 50, linked from the metainfo at the `v1.2.102` tag. They are captures of the program; the
  captions were written by an agent. `tools/flathub-shots/` retakes them.
- **The icons** at 16 to 512 px in `assets/patina-icons/exports/app/` (the folder that
  `assets/patina-icons/app-icon.txt` names).

## Open questions for the maintainer

Ask these in your issue before submitting:

- **The licence.** Rookparcel is under the
  [PolyForm Noncommercial License 1.0.0](../LICENSE.md), which Flathub shows as proprietary.
  Flathub only hosts what may legally be redistributed, so the maintainer should confirm in
  the issue that Flathub distributing the build is allowed.
- **Upstream's own Flatpak.** Flathub's submission FAQ says third-party submissions of an app
  whose developers already provide a Flatpak outside Flathub are rejected. The releases do ship
  one, so the maintainer's go-ahead in the issue (and a link to it in your pull request) shows
  the submission is wanted, or the GitHub bundle may have to stop.
- **Verification.** The `io.github.balls0fsteel` id is verified on Flathub by the
  `Balls0fSteel` GitHub account, which only the maintainer can do; without it the app is listed
  as unverified.

## After it is accepted

Flathub builds from `flathub/io.github.balls0fsteel.Rookparcel`. Each Rookparcel release then
needs a pull request there that moves the tag and commit and regenerates the cargo sources.
The release workflow already checks that `Cargo.lock` and the metainfo agree with the version.

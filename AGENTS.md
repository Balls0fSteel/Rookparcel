# Repository instructions

## Versioning

- Every change set that alters the programs bumps the patch version (D37): `[workspace.package]
  version` in `Cargo.toml` and `assemblyIdentity version` in
  `crates/win32/res/rookparcel.exe.manifest`, in the same commit. Documentation-only changes
  need no bump. `PEER_ID_PREFIX` (`crates/core/src/version.rs`) is a separate counter, bumped
  only for an engine change that alters wire behaviour.

## Before a release: new libtorrent versions

- Before tagging a release, check whether libtorrent has released a version newer than the last
  one triaged in `docs/PORTING.md` ("Upstream fixes after 2.0.11"; 2.0.16 and 2.1.3 as of
  2026-12-16): `gh release list -R arvidn/libtorrent --limit 5`. If there is one, tell the owner
  (the versions and the ChangeLog's headline fixes) and wait for their word before releasing:
  parts may need porting first. Record the triage in PORTING.md when it is done.

## Privacy before commits and pushes

- Never commit or push secrets or personal details. Keep local account names, locations, machine addresses, private paths, signing identifiers and unrelated projects out of tracked files and Git metadata. Use SSH aliases or environment variables for test hosts.
- Before committing, review the staged diff, filenames, commit message and Git identities. Check screenshots, archives, logs and benchmark results for identifying content and metadata.
- Before an authorized push, verify the destination and exact branches and tags. Review every outgoing commit and tag, including messages and intermediate file versions. A later deletion leaves earlier copies in history.
- Hold any commit or push that might expose sensitive data. Redact it first. If unsure, ask without quoting the sensitive value.

## Planning and history

- Read `PLAN.md` and `CHANGELOG.md` before substantial changes; keep updates concise and timestamped as `YYYY-MM-DD_HHMMSS_<unix epoch>` using the project clock. Use UTC for event times in prose.
- `PLAN.md` holds current status, next steps, release gates and open choices. Put detailed unresolved follow-ups in the relevant section of `docs/BACKLOG.md` and decision rationale in `docs/DECISIONS.md`. Preserve decision IDs and release-gate numbers when editing.
- `CHANGELOG.md` holds recent completed changes, issues, fixes and decisions. Record outcomes and meaningful validation; avoid repeating the plan or full command logs.
- Keep each root file around 16 KiB / 200 lines or less. Before it grows beyond that, move complete older changelog entries to a uniquely named dated Markdown archive under `docs/archive/` and update its index. Summarize completed plan work; preserve unfinished work in the active plan or backlog.
- `docs/archive/README.md` indexes historical snapshots. Do not load archived files during routine startup or implementation. Search for a specific date, timestamp or topic there only when history is needed, then read the relevant entry. Snapshot links and paths retain their original repository-root context.
- Do not rewrite dated snapshots. Keep historical records intact and correct superseded claims in the active documents instead.

## Disk space

- Build output piles up: cargo keeps a copy of every build per feature set, flag set,
  toolchain and target, and never deletes old ones. `target/` reached 233 GB in December
  2026 (mostly Windows `.pdb`/`.exe` files carried over from the old PC).
- After each release, and when a task ends that used its own worktree, look for junk:
  `du -sh target fuzz/target .claude/worktrees/*/`. Run `cargo clean` (and
  `cargo clean --manifest-path fuzz/Cargo.toml`) when `target/` is past ~30 GB. Remove
  finished agent worktrees with `git worktree remove`, after checking that their changes are
  committed, and `git worktree prune`. Note the space freed in `CHANGELOG.md`.

## Local Linux builds

- The owner's local Debian 13 ARM64 VM (all desktops) builds and tests the GTK and nox crates
  natively and for amd64: `cargo build --target x86_64-unknown-linux-gnu` cross-links against
  Debian's amd64 multiarch GTK 4.18 and OpenSSL, and tests for that target run under
  `qemu-user` (`xvfb-run cargo nextest run --target x86_64-unknown-linux-gnu -p rookparcel-gtk`).
  How to reach it is in the owner's machine notes, not here. Snaps and release checks for core24
  still need Ubuntu 24.04 (`packaging/snap/build.sh` rejects newer glibc).

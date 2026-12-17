# rookparcel-nox-static

`rookparcel-nox`, the headless daemon with its Web UI, as one executable for 64-bit Linux that
needs no library from the system: the C library (musl) and OpenSSL 3 are linked in. It runs on
any distribution of its architecture, old or new, and in an empty container, which the other
Linux files cannot promise (the plain binaries need the system's glibc and OpenSSL 3, the
AppImage FUSE or `--appimage-extract-and-run`).

| File | For |
|---|---|
| `rookparcel-nox-static-<version>-linux-x86_64.tar.gz` | Intel and AMD (amd64) |
| `rookparcel-nox-static-<version>-linux-aarch64.tar.gz` | 64-bit ARM (arm64): Raspberry Pi 4 and 5 on a 64-bit OS, ARM servers |

## Use

```sh
tar -xzf rookparcel-nox-static-*-linux-x86_64.tar.gz
cd rookparcel-nox-static-*/
./rookparcel-nox run --webui 8080 --webui-pass PASS
```

Then open `http://127.0.0.1:8080` and log in as `admin`. Copy `rookparcel-nox` wherever you
like (`/usr/local/bin` for the systemd units in `systemd/`, `~/.local/bin` for the user ones);
everything else in the archive is documentation. Settings and state are where the other Linux
builds keep them (`~/.config/rookparcel/nox`, `~/.local/share/rookparcel/nox`), so it can replace them.
Services, HTTPS and the options: [docs/DAEMON.md](https://github.com/Balls0fSteel/Rookparcel/blob/main/docs/DAEMON.md).

**Certificates.** HTTPS trackers, web seeds and the update check verify servers against the
system's certificate store, which every distribution keeps in one of a few places: the
OpenSSL inside looks in `/etc/ssl/certs` and `/etc/ssl/cert.pem`, and also loads the first of
`/etc/ssl/certs/ca-certificates.crt`, `/etc/pki/tls/certs/ca-bundle.crt`,
`/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem`, `/etc/ssl/ca-bundle.pem` that exists.
Elsewhere, point `SSL_CERT_FILE` at a PEM bundle. A minimal container needs its distribution's
`ca-certificates` package.

**Licences.** `LICENSE.md` is Rookparcel's; `THIRD-PARTY-NOTICES.md` lists what is in it, and
`licenses/` holds the texts for musl (MIT) and OpenSSL (Apache-2.0). `rookparcel-nox --license`
prints the first two.

## Building

`build.sh` here, on Linux with Docker or Podman, builds for the machine's own architecture in
an Alpine container (`rust:1-alpine`: musl, with OpenSSL's static libraries from
`openssl-libs-static`), checks that the result has no interpreter and no shared library, and
packs the archive; `test.sh` starts it in busybox, Alpine, Debian, Fedora, openSUSE and (on
x86_64) Arch, and checks an HTTPS request in each. The release workflow runs both on its
x86_64 and arm64 runners (job `nox-static`).

```sh
VERSION=1.3.43 packaging/nox-static/build.sh
packaging/nox-static/test.sh rookparcel-nox-static-1.3.43-linux-aarch64.tar.gz
```

`licenses/OpenSSL-LICENSE.txt` is OpenSSL 3's `LICENSE.txt` (Apache-2.0) and
`licenses/musl-COPYRIGHT` musl 1.2.5's `COPYRIGHT`; check the latter when Alpine moves to a
newer musl.

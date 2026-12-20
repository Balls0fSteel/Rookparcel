//! Deflates the translated string tables, `lang/<code>.lng` (all but English, whose texts are
//! `src/lang/en.rs`), into `OUT_DIR/<code>.lng.z`, where `lang::LANGUAGES` includes them (D26).
//! A shipped table is the texts alone, one line each (still `.lng`-escaped), in the key order
//! of `lang/en.lng`, which a test keeps equal to `en.rs`; an empty line is a text the table
//! lacks. Without the key names the tables deflate to two thirds. `OUT_DIR/keys.txt` is that
//! key order, for a test to compare with `en.rs`. The help texts (D55) are `en.lng`'s `help.<Key>`
//! lines after the strings: a translation ships them in the same way (most lines empty, since
//! translations need not have them), and the English ones are deflated alone into
//! `OUT_DIR/help-en.z`, the only form the binaries carry them in.
//!
//! Each table's SHA-256 goes beside it as `OUT_DIR/<code>.lng.sha256` (32 bytes), taken over
//! that same shipped form ([`shipped`]), so it does not change with line endings, comments or
//! key order: the languages that are downloaded rather than compiled in (D111) carry it to
//! check what they fetch. `ROOKPARCEL_LANG_REF` is where in the repository they fetch it: the
//! release tag `v<version>`, or a test build's commit.
//!
//! The encoder and SHA-256 are core's, included by path: a build script cannot use a crate it
//! builds beside.
//!
//! It also reads which Rookparcel application icon is in use from
//! `assets/patina-icons/app-icon.txt` (one name, such as `01-verdigris`) and passes it to
//! `icons::app_png` as `PATINA_APP_ICON` (`assets/patina-icons/INTEGRATION.md`), and works out
//! the version the programs show ([`build_version`], `ROOKPARCEL_BUILD_VERSION`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, thread};

#[path = "../core/src/util/deflate.rs"]
mod deflate;

// Core's SHA-256 with what it needs from around it (`super::` is this crate's root here).
#[path = "../core/src/crypto/block.rs"]
mod block;
#[path = "../core/src/crypto/sha256.rs"]
#[allow(dead_code)]
mod sha256;

#[allow(dead_code)]
fn sha_ni_available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("sha")
            && std::arch::is_x86_feature_detected!("sse4.1")
            && std::arch::is_x86_feature_detected!("ssse3")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

mod types {
    pub struct Sha256Hash(pub [u8; 32]);
}

fn main() {
    let (version, reference) = build_version();
    println!("cargo:rustc-env=ROOKPARCEL_BUILD_VERSION={version}");
    println!("cargo:rustc-env=ROOKPARCEL_LANG_REF={reference}");
    println!("cargo:rerun-if-changed=lang");
    println!("cargo:rerun-if-changed=../core/src/util/deflate.rs");
    println!("cargo:rerun-if-changed=../../assets/patina-icons/app-icon.txt");
    let app_icon = fs::read_to_string("../../assets/patina-icons/app-icon.txt")
        .expect("assets/patina-icons/app-icon.txt");
    let app_icon = app_icon.trim();
    assert!(
        Path::new("../../assets/patina-icons/exports/app").join(app_icon).is_dir(),
        "assets/patina-icons/app-icon.txt names {app_icon:?}, not a folder of exports/app"
    );
    println!("cargo:rustc-env=PATINA_APP_ICON={app_icon}");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let english = fs::read_to_string("lang/en.lng").expect("crates/frontend/lang/en.lng");
    let keys: Vec<&str> = entries(&english).map(|(k, _)| k).collect();
    fs::write(out.join("keys.txt"), keys.join("\n")).expect("OUT_DIR/keys.txt");
    // the English help texts (D55), which en.rs keeps out of the binaries' literals
    let help: Vec<&str> = entries(&english).filter(|(k, _)| k.starts_with("help.")).map(|(_, v)| v).collect();
    fs::write(out.join("help-en.z"), deflate::deflate(help.join("\n").as_bytes()))
        .expect("OUT_DIR/help-en.z");
    let mut tables: Vec<PathBuf> = fs::read_dir("lang")
        .expect("crates/frontend/lang")
        .map(|e| e.expect("crates/frontend/lang").path())
        .filter(|p| p.extension().is_some_and(|x| x == "lng") && p.file_stem().is_some_and(|s| s != "en"))
        .collect();
    tables.sort();
    // One thread per table: build scripts are compiled without optimisation.
    thread::scope(|s| {
        for path in &tables {
            let (out, keys) = (&out, &keys);
            s.spawn(move || compress(path, keys, out));
        }
    });
}

/// The version the programs show in their title bars, About boxes and `--version` (D37): the
/// crate version, with a suffix for a build that is not a release, so two test builds can be
/// told apart. `ROOKPARCEL_BUILD` names the suffix when set (`1_build.bat` sets `-dev.<commit>`
/// and `.dirty`; an empty value means none). Otherwise git decides: a tag `v<version>` at HEAD
/// is a release and gets no suffix, anything else gets `-dev.<short commit>`, as the release
/// workflow names its dry-run artifacts. Without git, the crate version alone. Second, the
/// repository reference the downloaded languages come from (D111): the tag `v<version>` for a
/// release (or a packager's build), else the full commit.
fn build_version() -> (String, String) {
    println!("cargo:rerun-if-env-changed=ROOKPARCEL_BUILD");
    println!("cargo:rerun-if-env-changed=PATORRENT_BUILD");
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION");
    // PaTorrent's name for it still works for packagers (D59)
    let tag = format!("v{version}");
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git").args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    // again when HEAD moves: the file itself, and the branch it names
    if let Some(dir) = git(&["rev-parse", "--git-dir"]) {
        println!("cargo:rerun-if-changed={}", Path::new(&dir).join("HEAD").display());
        if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={}", Path::new(&dir).join(branch).display());
        }
    }
    // where the downloaded languages are fetched from (D111): the release's tag when HEAD has
    // it, else HEAD's commit (a test build, `ROOKPARCEL_BUILD=-dev.<commit>` included); the tag
    // without git (a packager's tarball of the release)
    let commit = git(&["rev-parse", "HEAD"]);
    let tagged = commit.is_some()
        && git(&["tag", "--points-at", "HEAD"]).unwrap_or_default().lines().any(|t| t == tag);
    let reference = match &commit {
        Some(c) if !tagged => c.clone(),
        _ => tag,
    };
    // PaTorrent's name for it still works for packagers (D59)
    if let Ok(suffix) = env::var("ROOKPARCEL_BUILD").or_else(|_| env::var("PATORRENT_BUILD")) {
        return (format!("{version}{}", suffix.trim()), reference);
    }
    match commit {
        Some(c) if !tagged => (format!("{version}-dev.{}", &c[..c.len().min(7)]), reference),
        _ => (version, reference),
    }
}

/// A `.lng` file's `(key, text)` lines, comments and blank lines left out.
fn entries(lng: &str) -> impl Iterator<Item = (&str, &str)> {
    lng.lines()
        .map(|l| l.strip_prefix('\u{feff}').unwrap_or(l))
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim(), v)))
}

/// A table's texts alone, one line per key of `keys` (empty where it has none): what a binary
/// carries, and what its SHA-256 is taken over. `lang::shipped` reads a downloaded file the
/// same way.
fn shipped(text: &str, keys: &[&str]) -> String {
    let texts: HashMap<&str, &str> = entries(text).collect();
    let lines: Vec<&str> = keys.iter().map(|k| texts.get(k).copied().unwrap_or_default()).collect();
    lines.join("\n")
}

fn compress(path: &Path, keys: &[&str], out: &Path) {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let shipped = shipped(&text, keys);
    let name = path.file_stem().and_then(|s| s.to_str()).expect("a UTF-8 file name");
    let dest = out.join(format!("{name}.lng.z"));
    let packed = deflate::deflate(shipped.as_bytes());
    fs::write(&dest, packed).unwrap_or_else(|e| panic!("{}: {e}", dest.display()));
    let sum = sha256::Sha256::digest(shipped.as_bytes()).0;
    let dest = out.join(format!("{name}.lng.sha256"));
    fs::write(&dest, sum).unwrap_or_else(|e| panic!("{}: {e}", dest.display()));
}

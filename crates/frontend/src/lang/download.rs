//! Downloaded languages (D111): the tables that are not compiled in are fetched when they are
//! the language chosen, or the system's for "System default", and kept in the settings folder's
//! `lang/` ([`super::set_tables_dir`]), where [`super::init`] finds them at the next start.
//!
//! Shaped like [`crate::geoip`]: an owner (the Windows program, GTK, the Mac's `Core`, nox)
//! keeps one [`Downloads`], [`Downloads::configure`]s it from `ui.language` at start and after
//! Preferences, and calls [`Downloads::tick`] about once a second; the fetch runs on a worker
//! thread, through the session's proxy, not while the transfers are held.
//!
//! The address is fixed in the program: the table at this build's place in the GitHub
//! repository ([`url`]: the release tag, or a test build's commit). What comes back must be
//! the table this build was made with: its texts alone, in the English table's key order
//! ([`shipped`]), hash to the SHA-256 the binary carries ([`super::Language::sha256`]). Only
//! then is it written (as `<code>.lng.part`, renamed when complete). A table kept from an older
//! version stays in use until the new one is in. For a hand test, `ROOKPARCEL_LANG_FILES`
//! names a folder URL holding the `.lng` files (an `https://` URL or `http://` to this
//! machine, as the update check's test variables).

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rookparcel_core::crypto::Sha256;
use rookparcel_core::fetch::{FetchOptions, FetchProxy, http_get};
use rookparcel_core::util::private_file;

use super::{LANGUAGES, Language, MAX_TABLE, en, help_en};
use crate::tr;

/// How long after a failed fetch the next one is tried.
pub const RETRY: Duration = Duration::from_secs(3600);
/// How long one fetch may take.
pub const TIMEOUT: Duration = Duration::from_secs(60);

/// The repository's raw files at this build's reference (`ROOKPARCEL_LANG_REF`, `build.rs`).
fn raw_base() -> String {
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/');
    let raw = repo.replacen("https://github.com/", "https://raw.githubusercontent.com/", 1);
    format!("{raw}/{}", env!("ROOKPARCEL_LANG_REF"))
}

/// Where language `code`'s table is fetched from.
pub fn url(code: &str) -> String {
    match std::env::var("ROOKPARCEL_LANG_FILES").ok().filter(|u| crate::update::override_allowed(u)) {
        Some(base) => format!("{}/{code}.lng", base.trim_end_matches('/')),
        None => format!("{}/crates/frontend/lang/{code}.lng", raw_base()),
    }
}

/// A `.lng` file's texts alone, one line per key in the English table's order (the strings,
/// then the help texts), empty where it has none: the form `build.rs` deflates and hashes.
pub fn shipped(lng: &str) -> String {
    let mut texts = std::collections::HashMap::new();
    for line in lng.lines() {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            texts.insert(k.trim(), v);
        }
    }
    let help: Vec<String> = help_en::HELP_KEYS.iter().map(|k| format!("{}{k}", super::HELP_PREFIX)).collect();
    let keys = en::KEYS.iter().copied().chain(help.iter().map(String::as_str));
    keys.map(|k| texts.get(k).copied().unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

/// The SHA-256 of a `.lng` file's [`shipped`] form.
pub fn sha256_of_table(lng: &str) -> [u8; 32] {
    Sha256::digest(shipped(lng).as_bytes()).0
}

/// What went wrong with a fetch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reject {
    /// The fetch itself: no answer, an HTTP error, too big.
    Fetch(String),
    /// An answer that is not this build's table.
    Mismatch,
    /// The table could not be written.
    Write(String),
}

impl Reject {
    pub fn text(&self) -> String {
        match self {
            Reject::Fetch(e) | Reject::Write(e) => e.clone(),
            Reject::Mismatch => tr!(LangDownloadMismatch).to_owned(),
        }
    }
}

/// The worker's fetch: the body at `url`.
type Fetcher = fn(&str, Option<FetchProxy>) -> Result<Vec<u8>, String>;

fn fetch(url: &str, proxy: Option<FetchProxy>) -> Result<Vec<u8>, String> {
    let opts = FetchOptions {
        proxy,
        max_size: MAX_TABLE,
        timeout: TIMEOUT,
        no_downgrade: true,
        ..FetchOptions::default()
    };
    let resp = http_get(url, &opts).map_err(|e| e.to_string())?;
    if let Some(to) = resp.redirect() {
        return Err(format!("HTTP {} -> {to}", resp.status));
    }
    Ok(resp.body)
}

/// The worker's part: fetches `lang`'s table, checks it and writes it to `path`.
fn get(
    lang: &'static Language,
    path: PathBuf,
    fetcher: Fetcher,
    proxy: Option<FetchProxy>,
) -> Result<usize, Reject> {
    let body = fetcher(&url(lang.code), proxy).map_err(Reject::Fetch)?;
    let text = String::from_utf8(body).map_err(|_| Reject::Mismatch)?;
    if lang.sha256() != Some(&sha256_of_table(&text)) {
        return Err(Reject::Mismatch);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| Reject::Write(format!("{}: {e}", dir.display())))?;
    }
    let part = path.with_extension("lng.part");
    let _ = std::fs::remove_file(&part);
    let written = private_file::write(&part, text.as_bytes())
        .and_then(|_| std::fs::rename(&part, &path))
        .map_err(|e| Reject::Write(format!("{}: {e}", path.display())));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written.map(|_| text.len())
}

/// A finished fetch: the language, its result, and whether the transfers were held when it
/// failed.
type Done = (&'static Language, Result<usize, Reject>, bool);

/// The download of the language wanted, when it is not here as this build's table.
pub struct Downloads {
    /// The language wanted and not here (or here only from an older version).
    want: Option<&'static Language>,
    /// When the next fetch is due.
    next: Option<Instant>,
    running: Option<mpsc::Receiver<Done>>,
    /// The last fetch's error, for the wanted language.
    error: Option<Reject>,
    /// A table came in since [`Downloads::take_arrived`] last asked.
    arrived: bool,
    fetcher: Fetcher,
    held: fn() -> bool,
}

impl Default for Downloads {
    fn default() -> Downloads {
        Downloads::new()
    }
}

impl Downloads {
    pub fn new() -> Downloads {
        Downloads {
            want: None,
            next: None,
            running: None,
            error: None,
            arrived: false,
            fetcher: fetch,
            held: rookparcel_core::fetch::held,
        }
    }

    /// From `ui.language` (`choice`; empty is the system's language, `system`): a downloaded
    /// language whose table is not here as this build's is fetched at the next [`tick`].
    ///
    /// [`tick`]: Downloads::tick
    pub fn configure(&mut self, choice: &str, system: &[String]) {
        let code = match choice.trim() {
            "" => super::best_match_any(system),
            c => c,
        };
        let want = LANGUAGES
            .iter()
            .find(|l| l.code.eq_ignore_ascii_case(code))
            .filter(|l| l.is_download() && l.kept_path().is_some() && !l.current_here());
        // a new language, or the same one after a failure (OK in Preferences tries again)
        if want.map(|l| l.code) != self.want.map(|l| l.code)
            || (self.error.is_some() && self.running.is_none())
        {
            self.want = want;
            self.error = None;
            self.next = want.map(|_| Instant::now());
        }
    }

    /// The language being fetched or waiting for its next try.
    pub fn wanted(&self) -> Option<&'static Language> {
        self.want
    }

    /// The last fetch's error, while that language is still wanted.
    pub fn error(&self) -> Option<&Reject> {
        self.error.as_ref()
    }

    /// Whether a table came in since the last call (nox switches to it at once).
    pub fn take_arrived(&mut self) -> bool {
        std::mem::take(&mut self.arrived)
    }

    /// Takes a finished fetch and starts one that is due, on a worker thread, unless the
    /// transfers are held. `proxy` is asked only when a fetch starts. Returns lines for the
    /// Logger.
    pub fn tick(&mut self, proxy: impl FnOnce() -> Option<FetchProxy>) -> Vec<String> {
        let mut log = Vec::new();
        if let Some(rx) = &self.running {
            match rx.try_recv() {
                Ok((lang, result, held)) => {
                    self.running = None;
                    self.done(lang, result, held, &mut log);
                }
                Err(mpsc::TryRecvError::Empty) => return log,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.running = None;
                    self.next = self.want.map(|_| Instant::now() + RETRY);
                }
            }
        }
        let Some(lang) = self.want else { return log };
        if self.next.is_none_or(|t| Instant::now() < t) || (self.held)() {
            return log;
        }
        let Some(path) = lang.kept_path() else {
            self.want = None;
            return log;
        };
        self.next = None;
        let (tx, rx) = mpsc::channel();
        let (proxy, fetcher, held) = (proxy(), self.fetcher, self.held);
        let spawned = std::thread::Builder::new().name("language".into()).spawn(move || {
            let result = get(lang, path, fetcher, proxy);
            let held = result.is_err() && held();
            let _ = tx.send((lang, result, held));
        });
        match spawned {
            Ok(_) => self.running = Some(rx),
            Err(_) => self.next = Some(Instant::now() + RETRY),
        }
        log
    }

    fn done(
        &mut self,
        lang: &'static Language,
        result: Result<usize, Reject>,
        held: bool,
        log: &mut Vec<String>,
    ) {
        let wanted = self.want.is_some_and(|w| w.code == lang.code);
        match result {
            Ok(bytes) => {
                log.push(tr!(LogLangDownloaded, language = lang.name, size = crate::fmt::size(bytes as u64)));
                self.arrived = true;
                if wanted {
                    self.want = None;
                    self.error = None;
                }
            }
            // the hold came meanwhile: tried again once it is lifted
            Err(_) if held && wanted => self.next = Some(Instant::now()),
            Err(e) => {
                log.push(tr!(LogLangDownloadFailed, language = lang.name, error = e.text()));
                if wanted {
                    self.error = Some(e);
                    self.next = Some(Instant::now() + RETRY);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lang(code: &str) -> &'static Language {
        LANGUAGES.iter().find(|l| l.code == code).unwrap()
    }

    fn file(code: &str) -> String {
        let path = format!("{}/lang/{code}.lng", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(path).unwrap()
    }

    /// What the binaries carry for a downloaded language is the hash of the file in the
    /// repository, taken the way a download is checked, whatever its line endings.
    #[test]
    fn the_built_hashes_are_the_files() {
        for l in LANGUAGES.iter().filter(|l| l.is_download()) {
            // A Windows checkout may already have CRLF. Expanding it again creates CRCRLF.
            let lf = file(l.code).replace("\r\n", "\n");
            let crlf = lf.replace('\n', "\r\n");
            assert_eq!(l.sha256(), Some(&sha256_of_table(&lf)), "{} LF", l.code);
            assert_eq!(l.sha256(), Some(&sha256_of_table(&crlf)), "{} CRLF", l.code);
        }
        // the core set: English and the 34 from before D110
        assert_eq!(LANGUAGES.iter().filter(|l| !l.is_download()).count(), 35);
        assert!(!lang("de").is_download() && lang("hi").is_download());
        assert!(url("hi").ends_with("/crates/frontend/lang/hi.lng"), "{}", url("hi"));
        assert!(url("hi").starts_with("https://raw.githubusercontent.com/"), "{}", url("hi"));
    }

    #[test]
    fn a_comment_or_a_key_order_changes_nothing_a_text_does() {
        let text = file("hi");
        let moved = format!("# a note\n{}", text.lines().rev().collect::<Vec<_>>().join("\n"));
        assert_eq!(sha256_of_table(&moved), sha256_of_table(&text));
        let changed = text.replacen("MenuFile=", "MenuFile=x", 1);
        assert_ne!(sha256_of_table(&changed), sha256_of_table(&text));
    }

    fn served(url: &str, _: Option<FetchProxy>) -> Result<Vec<u8>, String> {
        let code = url.rsplit('/').next().unwrap().trim_end_matches(".lng");
        Ok(file(code).into_bytes())
    }

    fn tampered(url: &str, p: Option<FetchProxy>) -> Result<Vec<u8>, String> {
        let text = String::from_utf8(served(url, p)?).unwrap();
        Ok(text.replacen("MenuFile=", "MenuFile=Open your bank", 1).into_bytes())
    }

    fn not_held() -> bool {
        false
    }

    fn wait(d: &mut Downloads) -> Vec<String> {
        let mut log = Vec::new();
        for _ in 0..500 {
            log.extend(d.tick(|| None));
            if d.running.is_none() && (d.want.is_none() || d.error.is_some()) {
                return log;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no answer");
    }

    #[test]
    fn a_downloaded_table_is_checked_kept_and_loaded() {
        let dir = std::env::temp_dir().join(format!("rp-lang-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        super::super::set_tables_dir(Some(&dir));
        let hi = lang("hi");
        // compiled in for the tests, so the kept file is what `current_here` reads: check
        // through the hash of what was written
        let kept = || std::fs::read_to_string(dir.join("lang/hi.lng")).ok();

        // a table that is not this build's is refused and nothing is kept
        let mut d = Downloads { fetcher: tampered, held: not_held, ..Downloads::new() };
        d.want = Some(hi);
        d.next = Some(Instant::now());
        let log = wait(&mut d);
        assert_eq!(d.error(), Some(&Reject::Mismatch));
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(kept().is_none() && !dir.join("lang/hi.lng.part").exists());
        assert!(
            d.next.is_some_and(|t| t > Instant::now() + RETRY - Duration::from_secs(60)),
            "an hour later"
        );
        // OK in Preferences tries again at once
        d.configure("hi", &[]);
        assert!(d.error().is_none() && d.next.is_some_and(|t| t <= Instant::now()));

        // the real one is kept, and says so
        let mut d = Downloads { fetcher: served, held: not_held, ..Downloads::new() };
        d.want = Some(hi);
        d.next = Some(Instant::now());
        let log = wait(&mut d);
        assert!(d.error().is_none() && d.wanted().is_none());
        assert!(d.take_arrived() && !d.take_arrived());
        assert_eq!(log.len(), 1, "{log:?}");
        assert_eq!(sha256_of_table(&kept().unwrap()), *hi.sha256().unwrap());
        super::super::set_tables_dir(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_downloaded_language_not_here_is_wanted() {
        let dir = std::env::temp_dir().join(format!("rp-lang-want-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sys = |s: &str| vec![s.to_owned()];
        let wanted = |d: &Downloads| d.wanted().map(|l| l.code);
        let mut d = Downloads::new();
        // nowhere to keep it: nothing is fetched
        super::super::set_tables_dir(None);
        d.configure("hi", &[]);
        assert_eq!(wanted(&d), None);
        super::super::set_tables_dir(Some(&dir));
        d.configure("de", &[]);
        assert_eq!(wanted(&d), None, "compiled in");
        d.configure("", &sys("de-DE"));
        assert_eq!(wanted(&d), None);
        d.configure("en", &sys("hi-IN"));
        assert_eq!(wanted(&d), None, "English chosen");
        d.configure("hi", &[]);
        assert_eq!(wanted(&d), Some("hi"));
        assert!(d.next.is_some(), "due now");
        d.configure("", &sys("es-MX"));
        assert_eq!(wanted(&d), Some("es-419"), "the system's");
        assert!(!lang("es-419").available() && lang("es").available());
        assert_eq!(crate::lang::best_match(&sys("es-MX")), "es", "Spanish until it is here");
        // here as this build's table: nothing more to fetch, and it counts as here
        std::fs::create_dir_all(dir.join("lang")).unwrap();
        std::fs::write(dir.join("lang/es-419.lng"), file("es-419")).unwrap();
        d.configure("", &sys("es-MX"));
        assert_eq!(wanted(&d), None);
        assert_eq!(crate::lang::best_match(&sys("es-MX")), "es-419");
        // an older version's table is used, and the new one fetched
        std::fs::write(dir.join("lang/es-419.lng"), file("es-419").replacen("MenuFile=", "MenuFile=x", 1))
            .unwrap();
        assert!(lang("es-419").available() && !lang("es-419").current_here());
        d.configure("hi", &[]);
        d.configure("", &sys("es-MX"));
        assert_eq!(wanted(&d), Some("es-419"));
        super::super::set_tables_dir(None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

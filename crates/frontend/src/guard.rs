//! Settings the program does not take on trust (D70). A torrent client that quietly falls back to
//! a direct connection where the user had a proxy shows the user's address to every peer and
//! tracker, so:
//!
//! * a preferences file that is there but cannot be read ([`LoadProblem::Unreadable`]), and a
//!   proxy type this build cannot read ([`HOLD_ROWS`]), start the engine with the transfers
//!   held (`SessionParams::hold_transfers`) until the user confirms the settings: Preferences'
//!   OK or Apply in a GUI, a save in the Web UI. The Logger says why, the status bar says
//!   "Transfers held" (`NetworkStatus::Held`);
//! * the lines this build cannot read stay in the file until then ([`settings::store`]), so a
//!   newer build that wrote them finds them again;
//! * every save stamps the file with `check.version`, the version that wrote it, and
//!   `check.guard`, how that version read the settings that decide where traffic goes
//!   ([`summary`]). A start compares the stamp with its own reading of the same file: every
//!   difference goes to the Logger, and one that loses a proxy, a network rule or the listen
//!   interfaces holds the transfers. Both readings come from the builds themselves, so a newer
//!   build that reads an old key differently is caught without knowing the old code. After a
//!   version change the file is first copied to `<name>.<old version>.bak` (the last
//!   [`BACKUPS`] are kept), without its secrets ([`without_secrets`]: a password changed since
//!   must not live on in a copy; a restore asks for them again).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rookparcel_core::util::private_file;
use rookparcel_core::{EncLevel, EncPolicy, ProxyType};

use crate::prefs::{LoadProblem, Prefs, Stamp};
use crate::search::helper::json::{self, Json};
use crate::settings;
use crate::tr;

/// The settings rows that hold the transfers while this build cannot read their line: read as
/// its default, the proxy type is "none", a direct connection.
pub const HOLD_ROWS: &[&str] = &["proxy_type"];

/// The stamp's keys: the version that wrote the file, and its [`summary`].
pub const VERSION_KEY: &str = "check.version";
pub const GUARD_KEY: &str = "check.guard";

/// The [`summary`] fields whose change holds the transfers (when they had a value before):
/// the ones that decide which network torrent traffic leaves through.
const HOLD_FIELDS: &[&str] = &["proxy", "rule", "listen"];

/// The [`summary`] fields, the only ones compared (a stamp's other text is ignored).
const FIELDS: &[&str] = &["proxy", "rule", "listen", "enc", "ipfilter"];

/// How many `.bak` copies of the file a version change keeps.
pub const BACKUPS: usize = 3;

/// What freshly loaded preferences ask for at start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StartCheck {
    /// Start the engine with the transfers held.
    pub hold: bool,
    /// Logger lines saying what was found, in order.
    pub log: Vec<String>,
}

impl StartCheck {
    /// Holds or lets go this process's own web fetches along with the engine (an RSS feed, a
    /// `.torrent` link, a tracker list, the update check: `rookparcel_core::fetch::set_held`),
    /// which would otherwise leave without the proxy. The program that starts the engine calls
    /// it with the check; [`confirm`] lets them go.
    pub fn hold_fetches(&self) {
        rookparcel_core::fetch::set_held(self.hold);
    }
}

fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Looks at `prefs` as loaded from their file, before anything is written to them or the engine
/// starts, and turns on their stamp ([`stamp_lines`]). `library` is the engine's state folder:
/// a file without settings beside saved torrents is no first start but lost settings
/// ([`LoadProblem::NoSettings`]).
pub fn on_start(prefs: &mut Prefs, library: Option<&Path>) -> StartCheck {
    if prefs.entries().next().is_none() && prefs.problem().is_none() && library.is_some_and(has_torrents) {
        prefs.set_problem(LoadProblem::NoSettings);
    }
    let file = prefs.path().map(Path::to_path_buf);
    on_start_for(prefs, file.as_deref())
}

/// Whether the engine's state folder `dir` holds saved torrents: a record in `resume.db`,
/// `resume.log` or `metadata.pack` (an empty library's files stay smaller than one).
fn has_torrents(dir: &Path) -> bool {
    ["resume.db", "resume.log", "metadata.pack"]
        .iter()
        .any(|f| std::fs::metadata(dir.join(f)).is_ok_and(|m| m.len() > 64))
}

/// `s` for a log line: control characters (a terminal's escapes, from a hand-edited file)
/// become `?`.
fn printable(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

/// Whether damage to the file's text (replaced bytes) may have touched where traffic goes: a key
/// that is no longer whole, or a proxy, network rule or listen line.
fn damage_touches_traffic(prefs: &Prefs) -> bool {
    prefs.entries().any(|(k, _)| {
        let v = prefs.get(k).unwrap_or_default();
        k.contains('\u{fffd}')
            || (v.contains('\u{fffd}')
                && (k.starts_with("lt.proxy") || k == settings::NETWORK_RULE || k == "lt.listen_interfaces"))
    })
}

/// [`on_start`] for preferences kept in another file (nox's `webui.json`): `file` is what a
/// version change copies to a `.bak`, `None` for no copy.
pub fn on_start_for(prefs: &mut Prefs, file: Option<&Path>) -> StartCheck {
    let mut c = StartCheck::default();
    let name = prefs.path().map(|p| p.display().to_string()).unwrap_or_default();
    match prefs.problem() {
        Some(LoadProblem::Unreadable(error)) => {
            // whatever the file says about a proxy is unknown
            c.hold = true;
            c.log.push(tr!(LogSettingsUnreadable, file = name, error));
        }
        Some(LoadProblem::Damaged { copy: Some(copy) }) => {
            c.hold |= damage_touches_traffic(prefs);
            c.log.push(tr!(LogSettingsDamaged, file = name, copy = copy.display()));
        }
        Some(LoadProblem::Damaged { copy: None }) => {
            // nothing of this run is saved, and what the damage hit is not known
            c.hold = true;
            c.log.push(tr!(LogSettingsNoCopy, file = name));
        }
        Some(LoadProblem::NoSettings) => {
            c.hold = true;
            c.log.push(tr!(LogSettingsMissing, file = name));
        }
        None => {}
    }
    for (e, value) in settings::unreadable(prefs) {
        c.log.push(tr!(LogSettingUnreadable, name = settings::pref_key(e.name), value));
        c.hold |= HOLD_ROWS.contains(&e.name);
    }
    // What's New (D105): the version seen, before a save stamps this one
    crate::whats_new::pin(prefs);
    prefs.set_stamp(Stamp::On);
    let old = prefs.get(VERSION_KEY).map(str::to_owned);
    if let (Some(old), Some(file)) = (&old, file) {
        if old != version() && prefs.problem().is_none() {
            if let Some(copy) = backup(file, old) {
                c.log.push(tr!(LogSettingsBackup, old = printable(old), copy = copy.display()));
            }
        }
    }
    if let Some(file) = file {
        scrub_copies(file);
    }
    let stamped = prefs.get(GUARD_KEY).map(str::to_owned);
    if let (Some(old), Some(before)) = (old, stamped.as_deref().and_then(fields)) {
        let now_text = summary(prefs);
        let now = fields(&now_text).unwrap_or_default();
        // the known fields only: a hand-made stamp with a thousand others is no thousand lines
        let changed: Vec<(&str, &str, &str)> = FIELDS
            .iter()
            .filter_map(|&k| {
                let (b, n) = (before.get(k).copied()?, now.get(k).copied().unwrap_or(""));
                (b != n).then_some((k, b, n))
            })
            .collect();
        if !changed.is_empty() {
            c.log.push(tr!(LogSettingsChanged, old = printable(&old)));
            let mut hold = false;
            for (field, before, now) in changed {
                c.log.push(tr!(LogSettingChanged, field, before = printable(before), now));
                hold |= HOLD_FIELDS.contains(&field) && before != "none";
            }
            if hold {
                // the next start compares again until the user confirms
                c.hold = true;
                prefs.set_stamp(Stamp::Kept);
            }
        }
    }
    if c.hold {
        c.log.push(tr!(LogSettingsHeld).to_owned());
    }
    c
}

/// The user confirmed the settings as Preferences showed them, after they were stored and
/// handed to the engine (Preferences' OK or Apply, the Web UI's Preferences page; never the
/// scheduler, the Setup Guide or an API call): the lines this build cannot read go, the next
/// save stamps this version's reading, and the web fetches go on. The caller saves and then
/// lifts the engine's hold (`SessionHandle::hold_transfers(false)`), in that order.
pub fn confirm(prefs: &mut Prefs) {
    settings::forget_unreadable(prefs);
    if prefs.stamp() == Stamp::Kept {
        prefs.set_stamp(Stamp::On);
    }
    if prefs.problem() == Some(&LoadProblem::NoSettings) {
        prefs.clear_problem();
    }
    rookparcel_core::fetch::set_held(false);
}

/// The stamp a save writes over the file's own (`Prefs::save`, nox's state file): this
/// version and its [`summary`] once [`on_start`] turned it on; nothing before that, nor while
/// a difference awaits the user's confirmation (the file's stamp stays).
pub fn stamp_lines(prefs: &Prefs) -> Vec<(&'static str, String)> {
    match prefs.stamp() {
        Stamp::On => vec![(VERSION_KEY, version().to_owned()), (GUARD_KEY, summary(prefs))],
        Stamp::Off | Stamp::Kept => Vec::new(),
    }
}

/// The settings that decide where traffic goes, as this build reads `prefs`, in the frozen `v1`
/// form every version writes and reads:
///
/// ```text
/// v1; proxy=socks5 10.8.0.1:1080 peers trackers names; rule=vpn wait; listen=0.0.0.0:6881,[::]:6881; enc=enabled both; ipfilter=off
/// ```
///
/// `proxy` is `none` or the type (`socks4`, `socks5`, `socks5_pw`, `http`, `http_pw`), the host
/// and port and the three scopes (`no-peers`... when off); `rule` is `none` or the network rule
/// with `wait` or `idle`; `enc` is the outgoing policy (`forced`, `enabled`, `disabled`) and the
/// allowed level (`plaintext`, `rc4`, `both`). Never change this form: a new field means a `v2`
/// written beside it. It holds no secret: no user name, no password.
pub fn summary(prefs: &Prefs) -> String {
    let s = settings::load(prefs);
    let clean = |v: &str| v.trim().replace(';', ",");
    let scope = |on: bool, name: &str| if on { name.to_owned() } else { format!("no-{name}") };
    let proxy = match proxy_name(s.proxy_type) {
        None => "none".to_owned(),
        Some(kind) => format!(
            "{kind} {}:{} {} {} {}",
            clean(&s.proxy_hostname),
            s.proxy_port,
            scope(s.proxy_peer_connections, "peers"),
            scope(s.proxy_tracker_connections, "trackers"),
            scope(s.proxy_hostnames, "names")
        ),
    };
    let rule = match clean(&s.network_rule) {
        r if r.is_empty() => "none".to_owned(),
        r => format!("{r} {}", if s.network_pause_when_missing { "wait" } else { "idle" }),
    };
    let policy = match s.out_enc_policy {
        EncPolicy::Forced => "forced",
        EncPolicy::Enabled => "enabled",
        EncPolicy::Disabled => "disabled",
    };
    let level = match s.allowed_enc_level {
        EncLevel::Plaintext => "plaintext",
        EncLevel::Rc4 => "rc4",
        EncLevel::Both => "both",
    };
    let ipfilter = if prefs.get_bool("ipfilter.enable", false) { "on" } else { "off" };
    format!(
        "v1; proxy={proxy}; rule={rule}; listen={}; enc={policy} {level}; ipfilter={ipfilter}",
        clean(&s.listen_interfaces)
    )
}

fn proxy_name(t: ProxyType) -> Option<&'static str> {
    match t {
        ProxyType::None => None,
        ProxyType::Socks4 => Some("socks4"),
        ProxyType::Socks5 => Some("socks5"),
        ProxyType::Socks5Pw => Some("socks5_pw"),
        ProxyType::Http => Some("http"),
        ProxyType::HttpPw => Some("http_pw"),
    }
}

/// A `v1` [`summary`]'s fields by name; `None` for anything else.
fn fields(summary: &str) -> Option<BTreeMap<&str, &str>> {
    let mut parts = summary.split("; ");
    (parts.next()? == "v1").then(|| parts.filter_map(|p| p.split_once('=')).collect())
}

/// Copies `file` to `<name>.<old>.bak` beside it, unless that copy is there already, and keeps
/// the newest [`BACKUPS`] such copies. The copy's path, when one was made. The copy leaves the
/// secrets out ([`without_secrets`]).
fn backup(file: &Path, old: &str) -> Option<PathBuf> {
    let name = file.file_name()?.to_string_lossy().into_owned();
    // the version comes from the file: nothing in it may reach outside the folder
    let old: String = old
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    let copy = file.with_file_name(format!("{name}.{old}.bak"));
    if copy.exists() {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    private_file::write(&copy, &without_secrets(&bytes)).ok()?;
    prune(file, &name);
    Some(copy)
}

/// The settings file's `bytes` without its secrets ([`crate::prefs::is_secret_key`]), for the
/// copies kept beside it: the lines of a `key=value` file ([`crate::prefs::without_secret_lines`],
/// every other byte kept), or in nox's `webui.json` (a JSON object) its login hash
/// (`password`) and the secret keys of its `options`. The keys are left out, not emptied: an
/// empty value could mean "no password". The lists' addresses ([`crate::prefs::is_address_key`])
/// stay, without their user name, password and query. A JSON object that does not parse loses
/// every line that names a secret key (all of it when it is one line), and every line that names
/// a list's address and may hold its credentials.
pub fn without_secrets(bytes: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(bytes).ok().map(|t| t.trim_start_matches('\u{feff}').trim_start());
    let Some(text) = text.filter(|t| t.starts_with('{')) else {
        return crate::prefs::without_secret_lines(bytes);
    };
    let Ok(mut doc) = json::parse(text) else {
        return bytes
            .split_inclusive(|&b| b == b'\n')
            .filter(|l| !names_a_secret(l))
            .flatten()
            .copied()
            .collect();
    };
    if let Json::Object(fields) = &mut doc {
        fields.retain(|(k, _)| k != "password");
        for (k, v) in fields.iter_mut() {
            if k != "options" {
                continue;
            }
            if let Json::Object(options) = v {
                options.retain(|(k, _)| !crate::prefs::is_secret_key(k));
                for (k, v) in options.iter_mut() {
                    let clean = match v {
                        Json::String(url) if crate::prefs::is_address_key(k) => {
                            crate::prefs::address_without_secrets(url)
                        }
                        _ => None,
                    };
                    if let Some(clean) = clean {
                        *v = Json::String(clean);
                    }
                }
            }
        }
    }
    doc.to_text().into_bytes()
}

/// Whether a line of a JSON text that does not parse holds a quoted `"password"` or secret key
/// ([`crate::prefs::is_secret_key`]) anywhere in it, or a list's address key
/// ([`crate::prefs::is_address_key`]) with an `@`, `?` or `#` (which its user name, password or
/// query would bring); every piece between quotes is looked at, so a stray quote cannot hide one.
fn names_a_secret(line: &[u8]) -> bool {
    let line = String::from_utf8_lossy(line);
    let mut pieces = line.split('"').map(str::trim);
    pieces.clone().any(|s| s == "password" || crate::prefs::is_secret_key(s))
        || (pieces.any(crate::prefs::is_address_key) && line.contains(['@', '?', '#']))
}

/// The copies kept beside `file` (its version-named `.bak` copies, its `.damaged-` copies) that
/// still hold a secret, as earlier versions wrote them: rewritten without it, with their time
/// kept (the newest `.bak` copies are kept by it). At every start; a clean copy is only read.
fn scrub_copies(file: &Path) {
    let Some(name) = file.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
    let copies = backups(file, &name).into_iter().map(|(_, p)| p).chain(crate::prefs::damaged_copies(file));
    for copy in copies {
        let Ok(bytes) = std::fs::read(&copy) else { continue };
        let clean = without_secrets(&bytes);
        if clean == bytes {
            continue;
        }
        let modified = std::fs::metadata(&copy).and_then(|m| m.modified());
        if private_file::write(&copy, &clean).is_ok() {
            if let Ok(t) = modified {
                let _ = std::fs::File::options().write(true).open(&copy).and_then(|f| f.set_modified(t));
            }
        }
    }
}

/// The `<name>.<version>.bak` copies beside `file`, with their time: only names whose middle part
/// looks like a version (a digit first), never a `.bak` of the user's.
fn backups(file: &Path, name: &str) -> Vec<(std::time::SystemTime, PathBuf)> {
    let Some(dir) = file.parent() else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let prefix = format!("{name}.");
    entries
        .filter_map(Result::ok)
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.strip_prefix(&prefix).and_then(|rest| rest.strip_suffix(".bak")).is_some_and(|v| {
                v.starts_with(|c: char| c.is_ascii_digit())
                    && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            })
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect()
}

/// Removes all but the newest [`BACKUPS`] `<name>.<version>.bak` copies beside `file`
/// ([`backups`]).
fn prune(file: &Path, name: &str) {
    let mut copies = backups(file, name);
    copies.sort_by_key(|c| std::cmp::Reverse(c.0));
    for (_, path) in copies.into_iter().skip(BACKUPS) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rp-guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_unreadable_proxy_type_holds_the_transfers() {
        assert_eq!(on_start(&mut Prefs::from_text("lt.proxy_hostname=h\n"), None), StartCheck::default());

        let mut prefs = Prefs::from_text("lt.connections_limit=lots\n");
        let c = on_start(&mut prefs, None);
        assert!(!c.hold, "only the rows that decide where traffic goes hold it");
        assert_eq!(c.log.len(), 1);
        assert!(c.log[0].contains("lt.connections_limit=lots"), "{:?}", c.log);

        prefs.set("lt.proxy_type", "6");
        let c = on_start(&mut prefs, None);
        assert!(c.hold);
        assert_eq!(c.log.len(), 3, "{:?}", c.log);
        assert!(c.log[1].contains("lt.proxy_type=6"), "{:?}", c.log);

        confirm(&mut prefs);
        assert_eq!(on_start(&mut prefs, None), StartCheck::default());
    }

    #[test]
    fn a_file_that_cannot_be_read_holds_the_transfers() {
        let dir = temp("unreadable");
        // a folder where the file should be cannot be read
        std::fs::create_dir_all(dir.join("rookparcel.ini")).unwrap();
        let c = on_start(&mut Prefs::load(dir.join("rookparcel.ini")), None);
        assert!(c.hold);
        assert_eq!(c.log.len(), 2, "{:?}", c.log);
        // not valid UTF-8: read, a copy kept, no hold
        std::fs::write(dir.join("other.ini"), b"ui.toolbar=0\nx=\xff\n").unwrap();
        let c = on_start(&mut Prefs::load(dir.join("other.ini")), None);
        assert!(!c.hold);
        assert!(c.log[0].contains("other.ini.damaged-"), "{:?}", c.log);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_summary_names_where_traffic_goes_and_no_secret() {
        let prefs = Prefs::from_text(
            "lt.proxy_type=3\nlt.proxy_hostname=10.8.0.1\nlt.proxy_port=1080\nlt.proxy_username=me\n\
             lt.proxy_password=s3cret\nlt.proxy_tracker_connections=false\nnet.network_rule=vpn\n\
             lt.out_enc_policy=0\nipfilter.enable=1\n",
        );
        let s = summary(&prefs);
        assert_eq!(
            s,
            "v1; proxy=socks5_pw 10.8.0.1:1080 peers no-trackers names; rule=vpn wait; \
             listen=0.0.0.0:6881,[::]:6881; enc=forced both; ipfilter=on"
        );
        assert!(!s.contains("me ") && !s.contains("s3cret"));
        assert_eq!(
            summary(&Prefs::default()),
            "v1; proxy=none; rule=none; listen=0.0.0.0:6881,[::]:6881; enc=enabled both; ipfilter=off"
        );
        assert_eq!(fields(&s).unwrap().get("rule"), Some(&"vpn wait"));
        assert_eq!(fields("v2; proxy=none"), None);
    }

    /// The stamp a save writes, read back by the next start: the same reading is quiet; a newer
    /// build's reading that loses the proxy holds the transfers until the user confirms, and the
    /// file keeps the old stamp meanwhile; a version change keeps a backup.
    #[test]
    fn a_different_reading_of_the_stamped_settings_holds_until_confirmed() {
        let dir = temp("stamp");
        let path = dir.join("rookparcel.ini");
        std::fs::write(&path, "lt.proxy_type=2\nlt.proxy_hostname=10.8.0.1\nlt.proxy_port=1080\n").unwrap();
        let mut prefs = Prefs::load(&path);
        assert_eq!(on_start(&mut prefs, None), StartCheck::default(), "no stamp yet: nothing to compare");
        prefs.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("check.version={}\n", version())), "{text}");
        assert!(text.contains("check.guard=v1; proxy=socks5 10.8.0.1:1080 peers trackers names;"), "{text}");
        assert_eq!(on_start(&mut Prefs::load(&path), None), StartCheck::default(), "the same reading");

        // an older version wrote the stamp, and this one reads the proxy differently (as
        // qBittorrent's update did): the stamp says SOCKS5, the line now reads as none
        let edited = text
            .replace(&format!("check.version={}", version()), "check.version=1.0.0")
            .replace("lt.proxy_type=2", "lt.proxy_type=0");
        std::fs::write(&path, &edited).unwrap();
        let mut prefs = Prefs::load(&path);
        let c = on_start(&mut prefs, None);
        assert!(c.hold, "{:?}", c.log);
        assert!(c.log[0].contains("1.0.0") && c.log[0].contains("rookparcel.ini.1.0.0.bak"), "{:?}", c.log);
        assert!(
            c.log.iter().any(|l| l.contains("proxy: socks5 10.8.0.1:1080 peers trackers names → none")),
            "{:?}",
            c.log
        );
        assert_eq!(std::fs::read_to_string(dir.join("rookparcel.ini.1.0.0.bak")).unwrap(), edited);
        // saved before the user confirms: the old stamp stays, so the next start asks again
        prefs.set("ui.toolbar", "0");
        prefs.save().unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("check.version=1.0.0"));
        let again = on_start(&mut Prefs::load(&path), None);
        assert!(again.hold && !again.log.iter().any(|l| l.contains(".bak")), "one backup per version");
        // confirmed: this version's reading is stamped, and the next start is quiet
        confirm(&mut prefs);
        prefs.save().unwrap();
        assert_eq!(on_start(&mut Prefs::load(&path), None), StartCheck::default());

        // a difference that changes no network (the IP filter) is logged, not held
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("{text}ipfilter.enable=1\n")).unwrap();
        let c = on_start(&mut Prefs::load(&path), None);
        assert!(!c.hold && c.log.len() == 2, "{:?}", c.log);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// No settings beside saved torrents: lost settings, not a first start; the guide stays shut,
    /// the transfers are held, and a confirmation saves.
    #[test]
    fn no_settings_beside_saved_torrents_hold_the_transfers() {
        let dir = temp("library");
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let path = dir.join("rookparcel.ini");
        // an empty library: a first start
        std::fs::write(state.join("resume.log"), b"LTR1").unwrap();
        let mut prefs = Prefs::load(&path);
        assert_eq!(on_start(&mut prefs, Some(&state)), StartCheck::default());
        assert!(crate::setup_guide::should_show(&prefs));
        // a library with a torrent in it
        std::fs::write(state.join("resume.log"), [b'x'; 200]).unwrap();
        let mut prefs = Prefs::load(&path);
        let c = on_start(&mut prefs, Some(&state));
        assert!(c.hold && c.log[0].contains("rookparcel.ini"), "{:?}", c.log);
        assert!(!crate::setup_guide::should_show(&prefs));
        assert_eq!(prefs.problem(), Some(&LoadProblem::NoSettings));
        confirm(&mut prefs);
        assert_eq!(prefs.problem(), None);
        prefs.save().unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("check.version="));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A damaged file holds when the damage may touch where traffic goes: a key cut by a bad
    /// byte, or a bad byte in a proxy line; a file that was never saved over holds too.
    #[test]
    fn damage_near_the_proxy_holds_the_transfers() {
        let dir = temp("damage");
        let path = dir.join("rookparcel.ini");
        std::fs::write(&path, b"lt.proxy_t\xffpe=2\nlt.proxy_hostname=10.8.0.1\n").unwrap();
        assert!(on_start(&mut Prefs::load(&path), None).hold, "a cut key");
        std::fs::write(&path, b"lt.proxy_type=2\nlt.proxy_hostname=10.8.\xff.1\n").unwrap();
        assert!(on_start(&mut Prefs::load(&path), None).hold, "a bad byte in the proxy");
        std::fs::write(&path, b"lt.proxy_type=2\ndir.download=C:\\T\xe9l\n").unwrap();
        assert!(!on_start(&mut Prefs::load(&path), None).hold, "a bad byte in a folder");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A hand-made stamp: only the known fields are compared, and the text from the file goes to
    /// the log without control characters.
    #[test]
    fn a_stamp_is_compared_by_its_known_fields_only() {
        let mut prefs = Prefs::from_text(&format!(
            "check.version=1.0.0\u{1b}[2J\ncheck.guard={}; a=1; b=2; c=3\n",
            summary(&Prefs::default())
        ));
        assert_eq!(on_start(&mut prefs, None), StartCheck::default());
        let mut prefs = Prefs::from_text("check.version=1.0.0\u{1b}[2J\ncheck.guard=v1; ipfilter=on; x=1\n");
        let c = on_start(&mut prefs, None);
        assert_eq!(c.log.len(), 2, "{:?}", c.log);
        assert!(!c.log.iter().any(|l| l.contains('\u{1b}')), "{:?}", c.log);
    }

    #[test]
    fn backups_keep_the_newest_three_and_stay_in_the_folder() {
        let dir = temp("backups");
        let file = dir.join("rookparcel.ini");
        std::fs::write(&file, "a=1\n").unwrap();
        for v in ["1.0.0", "1.1.0", "1.2.0", "1.3.0"] {
            assert!(backup(&file, v).is_some());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(backup(&file, "1.3.0").is_none(), "one copy per version");
        // the user's own copies are never counted or removed
        std::fs::write(dir.join("rookparcel.ini.bak"), "mine").unwrap();
        std::fs::write(dir.join("rookparcel.ini.before-vpn.bak"), "mine").unwrap();
        prune(&file, "rookparcel.ini");
        assert!(
            dir.join("rookparcel.ini.bak").exists() && dir.join("rookparcel.ini.before-vpn.bak").exists()
        );
        std::fs::remove_file(dir.join("rookparcel.ini.bak")).unwrap();
        std::fs::remove_file(dir.join("rookparcel.ini.before-vpn.bak")).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "rookparcel.ini",
                "rookparcel.ini.1.1.0.bak",
                "rookparcel.ini.1.2.0.bak",
                "rookparcel.ini.1.3.0.bak"
            ]
        );
        // a version from the file never names a path
        assert_eq!(backup(&file, "../../x").unwrap(), dir.join("rookparcel.ini..._.._x.bak"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A version change's copy leaves the secrets out, keys and all (an empty value could mean
    /// "no password"), every other line as it was; restored, nothing stands in for them: no
    /// proxy password, no PIN (so no lock), no Web UI login (a GUI's Web UI does not start).
    #[test]
    fn a_backup_keeps_no_secret() {
        let dir = temp("backup-secrets");
        let file = dir.join("rookparcel.ini");
        let mut prefs = Prefs::load(&file);
        prefs.set("lt.proxy_type", "5");
        prefs.set("lt.proxy_hostname", "10.8.0.1");
        prefs.set("lt.proxy_password", "s3cret");
        prefs.set("helper.password", "helper-pass");
        prefs.set("search.source.1.key", "source-key");
        prefs.set("webui.password", "pbkdf2-hash-of-the-login");
        prefs.set("webui.api_key", "pbkdf2-hash-of-the-key");
        prefs.set("webui.username", "me");
        crate::ui_lock::set_pin_with(&mut prefs, "1234", 1);
        crate::ui_lock::set_locked(&mut prefs, true);
        prefs.set(VERSION_KEY, "1.0.0");
        prefs.save().unwrap();
        let original = std::fs::read_to_string(&file).unwrap();
        assert!(original.contains("lt.proxy_password=") && original.contains("ui.lock_pin="));

        let c = on_start(&mut Prefs::load(&file), None);
        assert!(c.log.iter().any(|l| l.contains("rookparcel.ini.1.0.0.bak")), "{:?}", c.log);
        let copy = std::fs::read_to_string(dir.join("rookparcel.ini.1.0.0.bak")).unwrap();
        for secret in
            ["lt.proxy_password", "helper.password", "search.source.1.key", "webui.password", "webui.api_key"]
        {
            assert!(!copy.contains(&format!("{secret}=")), "{secret}: {copy}");
        }
        assert!(!copy.contains("ui.lock_pin") && !copy.contains("pbkdf2"), "{copy}");
        let kept: Vec<&str> = original.lines().filter(|l| copy.lines().any(|c| c == *l)).collect();
        assert_eq!(copy.lines().collect::<Vec<_>>(), kept, "the other lines, in order");
        assert!(copy.contains("lt.proxy_hostname=10.8.0.1\n") && copy.contains("webui.username=me\n"));

        // copied back over the file: the secrets are asked for again, none reads as "no
        // password" where that would open something
        let restored = Prefs::from_text(&copy);
        assert_eq!(restored.get("lt.proxy_password"), None);
        assert!(restored.get("webui.password").is_none() && restored.get("webui.api_key").is_none());
        assert!(!crate::ui_lock::has_pin(&restored) && !crate::ui_lock::is_locked(&restored));
        assert_eq!(restored.get("lt.proxy_type"), Some("5"), "the proxy stays, without a password");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// nox's `webui.json`: its copy loses the login hash and the options' secrets, the rest
    /// (the user name, the labels, the other options) is kept as JSON nox reads.
    #[test]
    fn a_web_ui_state_files_backup_keeps_no_secret() {
        let dir = temp("backup-json");
        let file = dir.join("webui.json");
        std::fs::write(
            &file,
            r#"{"username":"admin","password":"pbkdf2$1$c2FsdA$aGFzaA","options":{"lt.proxy_password":"s3cret","webui.api_key":"pbkdf2$1$a$b","check.version":"1.0.0","lt.proxy_hostname":"h","trackers.url":"https://me:pin@lists.example/t.txt?key=k3y","ipfilter.url":"https://lists.example/l.gz"},"categories":{"tv":"/tv"},"paused":["ab"]}"#,
        )
        .unwrap();
        let mut options = Prefs::from_text("check.version=1.0.0\n");
        on_start_for(&mut options, Some(&file));
        let copy = std::fs::read_to_string(dir.join("webui.json.1.0.0.bak")).unwrap();
        let doc = json::parse(&copy).unwrap();
        assert_eq!(doc.str("username"), Some("admin"));
        assert!(doc.get("password").is_none(), "{copy}");
        let o = doc.get("options").unwrap();
        assert!(o.get("lt.proxy_password").is_none() && o.get("webui.api_key").is_none(), "{copy}");
        assert_eq!((o.str("lt.proxy_hostname"), o.str("check.version")), (Some("h"), Some("1.0.0")));
        assert_eq!(doc.get("categories").and_then(|c| c.str("tv")), Some("/tv"));
        assert_eq!(doc.get("paused").map(Json::as_array).map(<[Json]>::len), Some(1));
        assert!(!copy.contains("s3cret") && !copy.contains("pbkdf2"));
        // the lists' addresses stay, without their credentials
        assert_eq!(o.str("trackers.url"), Some("https://lists.example/t.txt"));
        assert_eq!(o.str("ipfilter.url"), Some("https://lists.example/l.gz"));
        assert!(!copy.contains("pin") && !copy.contains("k3y"), "{copy}");

        // a damaged one (cut short): every line naming a secret goes, and a list's address that
        // may hold credentials; the rest is kept
        let cut = "{\n  \"username\": \"admin\",\n  \"password\": \"pbkdf2$1$a$b\",\n  \"options\": {\n    \"helper.api_key\": \"k\",\n    \"search.source.2.key\": \"k2\",\n    \"trackers.url\": \"https://me:pin@lists.example/t\",\n    \"ipfilter.url\": \"https://lists.example/l.gz\",\n    \"lt.proxy_hostname\": \"h\",\n";
        assert_eq!(
            String::from_utf8(without_secrets(cut.as_bytes())).unwrap(),
            "{\n  \"username\": \"admin\",\n  \"options\": {\n    \"ipfilter.url\": \"https://lists.example/l.gz\",\n    \"lt.proxy_hostname\": \"h\",\n"
        );
        // on one line, all of it
        assert!(without_secrets(br#"{"password":"pbkdf2$1$a$b","x":"#).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Copies an earlier version kept with the secrets in them (`.bak`, `.damaged-`) lose them at
    /// the next start, keeping their time; a `.bak` of the user's is never touched.
    #[test]
    fn older_copies_lose_their_secrets_at_start() {
        let dir = temp("scrub");
        let file = dir.join("rookparcel.ini");
        std::fs::write(&file, "a=1\n").unwrap();
        let old = "a=1\nlt.proxy_password=s3cret\nb=2\ntrackers.url=https://me:pin@l.example/t?k=1\n\
                   ipfilter.url=https://l.example/c.gz\n";
        let (bak, damaged, mine) = (
            dir.join("rookparcel.ini.1.0.0.bak"),
            dir.join("rookparcel.ini.damaged-123"),
            dir.join("rookparcel.ini.bak"),
        );
        for f in [&bak, &damaged, &mine] {
            std::fs::write(f, old).unwrap();
        }
        let day_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400);
        std::fs::File::options().write(true).open(&bak).unwrap().set_modified(day_ago).unwrap();
        let c = on_start(&mut Prefs::load(&file), None);
        assert!(!c.hold, "{:?}", c.log);
        // (the lists' addresses without their credentials, a clean one as it was)
        for f in [&bak, &damaged] {
            assert_eq!(
                std::fs::read_to_string(f).unwrap(),
                "a=1\nb=2\ntrackers.url=https://l.example/t\nipfilter.url=https://l.example/c.gz\n",
                "{f:?}"
            );
        }
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), old, "the user's own copy");
        let t = std::fs::metadata(&bak).unwrap().modified().unwrap();
        let off = t.duration_since(day_ago).unwrap_or_else(|e| e.duration());
        assert!(off < std::time::Duration::from_secs(2), "its time kept: {off:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

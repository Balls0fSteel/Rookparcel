//! Peer countries (D82): each peer's address looked up in DB-IP's free "IP to Country Lite"
//! database (CC BY 4.0), downloaded while Preferences > UI Settings "Show peer countries"
//! (`peers.resolve_country`, [`GuiOptions::resolve_country`]) is on, off by default. Addresses
//! are looked up on this computer and sent nowhere; there is no reverse DNS.
//!
//! Shaped like [`crate::ip_filter_list`] (D75): an owner (the Windows program, GTK, the Mac's
//! `Core`, nox) keeps one [`GeoIp`], [`GeoIp::configure`]s it from the preferences and calls
//! [`GeoIp::tick`] about once a second. The download and the reading of the list (a few
//! hundred thousand ranges) run on a worker thread. A table in use is published process-wide
//! ([`current`]), where [`crate::detail::Detail`] and the Web UI find it; switched off, it is
//! dropped.
//!
//! The addresses are fixed in the program, so no setting can point the download elsewhere: DB-IP's
//! ([`url_for`]), and when that fails or does not answer with a list, our copy of the same file
//! on GitHub ([`mirror_url_for`], D89; `.github/workflows/geoip-mirror.yml` puts it there each
//! month). The month's file, the month before when it is not out yet. What comes back is data
//! only: gzip at most [`MAX_BYTES`], inflating to at most [`MAX_INFLATED`], lines of
//! `first,last,CC` with both addresses of one family, in order and not overlapping, and a
//! two-letter code; an answer with more other lines than such ranges is refused whole, and the
//! table in use stays. The list is kept packed ([`CACHE_FILE`]: a header with the data's month,
//! then the range starts and their countries), read back through the same checks, so a start
//! needs no download until the next month's list is out.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, mpsc};
use std::time::{Duration, Instant};

use rookparcel_core::fetch::{FetchError, FetchOptions, FetchProxy, http_get};
use rookparcel_core::util::gzip::{inflate_gzip, is_gzip};
use rookparcel_core::util::private_file;

use crate::options::GuiOptions;
use crate::tr;

/// The largest answer fetched (the gzipped list is about 7 MB).
pub const MAX_BYTES: usize = 32 << 20;
/// The largest list a gzipped answer may inflate to (about 30 MB as of 2026-11).
pub const MAX_INFLATED: usize = 256 << 20;
/// How long one fetch may take, redirects included.
pub const TIMEOUT: Duration = Duration::from_secs(180);
/// How long after a fetch that brought last month's list (this month's not out yet) the next
/// is tried.
pub const REFRESH: Duration = Duration::from_secs(24 * 3600);
/// How long after a failed fetch the next one is tried.
pub const RETRY: Duration = Duration::from_secs(3600);
/// The packed list in the settings folder.
pub const CACHE_FILE: &str = "geoip.bin";
/// The most ranges of one family a list may have (DB-IP has about 650,000 IPv4 rows).
const MAX_RANGES: usize = 4 << 20;
const MAGIC: &[u8; 8] = b"RPGEOIP1";

/// DB-IP's file of the month `ym` (`yyyymm`).
pub fn url_for(ym: u32) -> String {
    format!("https://download.db-ip.com/free/{}", file_name(ym))
}

/// The release of this repository that holds the mirror (D89).
pub const MIRROR_TAG: &str = "geoip";

/// Our copy of DB-IP's file of the month `ym`, a file of the release [`MIRROR_TAG`]: tried when
/// DB-IP's own fails (D89).
pub fn mirror_url_for(ym: u32) -> String {
    format!("{}/releases/download/{MIRROR_TAG}/{}", env!("CARGO_PKG_REPOSITORY"), file_name(ym))
}

/// The file name of month `ym`'s list, on DB-IP's site and in the mirror alike.
pub fn file_name(ym: u32) -> String {
    format!("dbip-country-lite-{}-{:02}.csv.gz", ym / 100, ym % 100)
}

/// Where a list comes from, in the order tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    DbIp,
    Mirror,
}

impl Source {
    pub const ALL: [Source; 2] = [Source::DbIp, Source::Mirror];

    pub fn url(self, ym: u32) -> String {
        match self {
            Source::DbIp => url_for(ym),
            Source::Mirror => mirror_url_for(ym),
        }
    }
}

/// The month (`yyyymm`, UTC) of Unix time `unix`.
pub fn month_of(unix: i64) -> u32 {
    let (y, m, _) = crate::fmt::civil_from_days(unix.div_euclid(86_400));
    (y.clamp(1970, 9999) as u32) * 100 + m
}

/// The month before `ym`.
pub fn month_before(ym: u32) -> u32 {
    if ym % 100 <= 1 { (ym / 100 - 1) * 100 + 12 } else { ym - 1 }
}

/// A country: an index into [`COUNTRIES`] (and the flag atlas, `icons::flag_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Country(u8);

impl Country {
    /// The country of an ISO 3166-1 alpha-2 code, either case; `None` for one not in the table
    /// (`ZZ`, DB-IP's "unknown", among them).
    pub fn from_code(code: &str) -> Option<Country> {
        let up = code.trim().to_ascii_uppercase();
        COUNTRIES.binary_search_by(|(c, _)| (*c).cmp(up.as_str())).ok().map(|i| Country(i as u8))
    }

    /// Its index in [`COUNTRIES`] and in the flag atlas.
    pub fn index(self) -> usize {
        usize::from(self.0)
    }

    /// The upper-case ISO code (`DE`).
    pub fn code(self) -> &'static str {
        COUNTRIES[self.index()].0
    }

    /// The English short name (`Germany`), as the qBittorrent API gives it and for tooltips.
    pub fn name(self) -> &'static str {
        COUNTRIES[self.index()].1
    }
}

/// Why a fetched list was not used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reject {
    /// Not a list of address ranges and countries (or a broken gzip file).
    NotAList,
    /// The fetch failed.
    Fetch(String),
    /// The month's file is not there (yet).
    NotFound,
}

impl Reject {
    pub fn text(&self) -> String {
        match self {
            Reject::NotAList => tr!(GeoipErrNotList).to_owned(),
            Reject::Fetch(e) => e.clone(),
            Reject::NotFound => FetchError::Status(404, "Not Found".into()).to_string(),
        }
    }
}

/// The address ranges and their countries, packed: each family's range starts in order, with
/// the country from that start up to the next one (0 = none, else index + 1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CountryTable {
    /// The data's month (`yyyymm`).
    pub month: u32,
    v4: Vec<u32>,
    v4c: Vec<u8>,
    /// IPv6 by its first 64 bits: DB-IP's ranges are no smaller than a /64.
    v6: Vec<u64>,
    v6c: Vec<u8>,
    /// The demo's table ([`CountryTable::demo`]): the documentation ranges the mock engine's
    /// peers come from have countries.
    demo: bool,
}

impl CountryTable {
    /// A table for `--demo` and the mock engine (whose peers come from the RFC 5737
    /// documentation ranges): 192.0.2.0/24 Germany, 198.51.100.0/24 Japan, 203.0.113.0/24 Brazil.
    pub fn demo() -> CountryTable {
        let csv = "192.0.2.0,192.0.2.255,DE\n198.51.100.0,198.51.100.255,JP\n203.0.113.0,203.0.113.255,BR\n";
        let mut t = parse_csv(csv.as_bytes(), 197_001).expect("the demo table");
        t.demo = true;
        t
    }

    /// The number of ranges with a country.
    pub fn ranges(&self) -> usize {
        self.v4c.iter().chain(&self.v6c).filter(|&&c| c != 0).count()
    }

    /// The country of `ip`; `None` for an address of no country: private, loopback, link-local,
    /// multicast, unspecified, documentation, or not in the list.
    pub fn lookup(&self, ip: IpAddr) -> Option<Country> {
        match ip {
            IpAddr::V4(a) => self.lookup4(a),
            IpAddr::V6(a) => match a.to_ipv4_mapped() {
                Some(v4) => self.lookup4(v4),
                None => self.lookup6(a),
            },
        }
    }

    fn lookup4(&self, a: Ipv4Addr) -> Option<Country> {
        if self.demo && a.is_documentation() {
            return find(&self.v4, &self.v4c, u32::from(a));
        }
        if a.is_private()
            || a.is_loopback()
            || a.is_link_local()
            || a.is_multicast()
            || a.is_unspecified()
            || a.is_broadcast()
            || a.is_documentation()
            || a.octets()[0] == 100 && (a.octets()[1] & 0xc0) == 64
        {
            return None;
        }
        find(&self.v4, &self.v4c, u32::from(a))
    }

    fn lookup6(&self, a: Ipv6Addr) -> Option<Country> {
        let s = a.segments();
        // loopback, unspecified, unique local (fc00::/7), link-local (fe80::/10), multicast
        if a.is_loopback()
            || a.is_unspecified()
            || (s[0] & 0xfe00) == 0xfc00
            || (s[0] & 0xffc0) == 0xfe80
            || s[0] >> 8 == 0xff
        {
            return None;
        }
        find(&self.v6, &self.v6c, (u128::from(a) >> 64) as u64)
    }

    /// The packed form ([`CACHE_FILE`]).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(20 + self.v4.len() * 5 + self.v6.len() * 9);
        out.extend_from_slice(MAGIC);
        out.extend(self.month.to_le_bytes());
        out.extend((self.v4.len() as u32).to_le_bytes());
        out.extend((self.v6.len() as u32).to_le_bytes());
        self.v4.iter().for_each(|s| out.extend(s.to_le_bytes()));
        out.extend(&self.v4c);
        self.v6.iter().for_each(|s| out.extend(s.to_le_bytes()));
        out.extend(&self.v6c);
        out
    }

    /// Reads [`CountryTable::to_bytes`]' form, with the same checks as a fetched list: the sizes
    /// add up, the starts are in order and every country is in the table.
    pub fn from_bytes(b: &[u8]) -> Option<CountryTable> {
        let rest = b.strip_prefix(MAGIC.as_slice())?;
        let u32_at = |b: &[u8], i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
        let month = u32_at(rest, 0)?;
        let (n4, n6) = (u32_at(rest, 4)? as usize, u32_at(rest, 8)? as usize);
        if n4 > MAX_RANGES || n6 > MAX_RANGES || !(197_001..=999_912).contains(&month) || month % 100 > 12 {
            return None;
        }
        let body = &rest[12..];
        if body.len() != n4 * 5 + n6 * 9 {
            return None;
        }
        let (s4, body) = body.split_at(n4 * 4);
        let (c4, body) = body.split_at(n4);
        let (s6, c6) = body.split_at(n6 * 8);
        let v4: Vec<u32> = s4.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let v6: Vec<u64> = s6.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
        let ok_countries = |c: &[u8]| c.iter().all(|&x| usize::from(x) <= COUNTRIES.len());
        let ok_starts4 = v4.windows(2).all(|w| w[0] < w[1]);
        let ok_starts6 = v6.windows(2).all(|w| w[0] < w[1]);
        (ok_countries(c4) && ok_countries(c6) && ok_starts4 && ok_starts6).then(|| CountryTable {
            month,
            v4,
            v4c: c4.to_vec(),
            v6,
            v6c: c6.to_vec(),
            demo: false,
        })
    }
}

fn find<K: Ord + Copy>(starts: &[K], countries: &[u8], key: K) -> Option<Country> {
    let i = starts.partition_point(|&s| s <= key).checked_sub(1)?;
    match countries[i] {
        0 => None,
        c => Some(Country(c - 1)),
    }
}

/// Builds one family's starts: ranges in order, gaps between them marked as no country, equal
/// neighbours merged.
struct Builder<K> {
    starts: Vec<K>,
    countries: Vec<u8>,
    /// The end of the last range, if any.
    end: Option<K>,
}

impl<K: Copy + Ord + std::ops::Add<Output = K> + From<u8>> Builder<K> {
    fn new() -> Self {
        Builder { starts: Vec::new(), countries: Vec::new(), end: None }
    }

    fn push_start(&mut self, start: K, country: u8) {
        if self.countries.last() == Some(&country) {
            return;
        }
        match self.starts.last() {
            Some(&s) if s == start => *self.countries.last_mut().unwrap() = country,
            _ => {
                self.starts.push(start);
                self.countries.push(country);
            }
        }
        // a no-country entry replaced by the same country as the one before it
        let n = self.countries.len();
        if n >= 2 && self.countries[n - 1] == self.countries[n - 2] {
            self.starts.pop();
            self.countries.pop();
        }
    }

    /// False for a range out of order or overlapping the last one.
    fn add(&mut self, first: K, last: K, country: u8, max: K) -> bool {
        if last < first || self.end.is_some_and(|e| first <= e) {
            return false;
        }
        if self.starts.len() >= MAX_RANGES {
            return false;
        }
        if self.starts.is_empty() && first > K::from(0) {
            self.push_start(K::from(0), 0);
        }
        self.push_start(first, country);
        if last < max {
            self.push_start(last + K::from(1), 0);
        }
        self.end = Some(last);
        true
    }
}

/// Reads DB-IP's CSV (`first,last,CC` per line; gzip or not): refused when no line is a range or
/// more lines are something else than ranges. Codes not in [`COUNTRIES`] (`ZZ`) are ranges of
/// no country.
pub fn parse_csv(body: &[u8], month: u32) -> Result<CountryTable, Reject> {
    let inflated;
    let text = if is_gzip(body) {
        inflated = inflate_gzip(body, MAX_INFLATED).map_err(|_| Reject::NotAList)?;
        &inflated[..]
    } else {
        body
    };
    let text = std::str::from_utf8(text).map_err(|_| Reject::NotAList)?;
    let (mut b4, mut b6) = (Builder::<u32>::new(), Builder::<u64>::new());
    let (mut good, mut bad) = (0usize, 0usize);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let ok = (|| {
            let mut parts = line.split(',').map(|p| p.trim().trim_matches('"'));
            let (first, last, code) = (parts.next()?, parts.next()?, parts.next()?);
            if parts.next().is_some() || code.len() != 2 || !code.bytes().all(|c| c.is_ascii_alphabetic()) {
                return None;
            }
            let country = Country::from_code(code).map_or(0, |c| c.0 + 1);
            match (first.parse::<IpAddr>().ok()?, last.parse::<IpAddr>().ok()?) {
                (IpAddr::V4(a), IpAddr::V4(z)) => {
                    b4.add(u32::from(a), u32::from(z), country, u32::MAX).then_some(())
                }
                (IpAddr::V6(a), IpAddr::V6(z)) => {
                    let (mut a, z) = ((u128::from(a) >> 64) as u64, (u128::from(z) >> 64) as u64);
                    // a range starting in the /64 another one ended in: that /64 keeps the
                    // first, and the rest of this range starts after it
                    if b6.end == Some(a) {
                        if z == a {
                            return Some(());
                        }
                        a += 1;
                    }
                    b6.add(a, z, country, u64::MAX).then_some(())
                }
                _ => None,
            }
        })();
        match ok {
            Some(()) => good += 1,
            None => bad += 1,
        }
    }
    if good == 0 || bad > good {
        return Err(Reject::NotAList);
    }
    Ok(CountryTable {
        month,
        v4: b4.starts,
        v4c: b4.countries,
        v6: b6.starts,
        v6c: b6.countries,
        demo: false,
    })
}

// ---- the table in use, process-wide -----------------------------------------------------------

static CURRENT: RwLock<Option<Arc<CountryTable>>> = RwLock::new(None);

/// The table in use, `None` while peer countries are off or no list is there yet.
pub fn current() -> Option<Arc<CountryTable>> {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The country of `ip` in the table in use.
pub fn lookup(ip: IpAddr) -> Option<Country> {
    current()?.lookup(ip)
}

fn publish(table: Option<Arc<CountryTable>>) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = table;
}

// ---- the download and its schedule --------------------------------------------------------------

/// Fetches month `ym`'s list from `source` (blocking: call it on a worker thread).
pub fn fetch(source: Source, ym: u32, proxy: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
    let opts = FetchOptions {
        proxy,
        max_size: MAX_BYTES,
        timeout: TIMEOUT,
        no_downgrade: true,
        ..FetchOptions::default()
    };
    match http_get(&source.url(ym), &opts) {
        Ok(resp) => Ok(resp.body),
        Err(FetchError::Status(404, _)) => Err(Reject::NotFound),
        Err(e) => Err(Reject::Fetch(e.to_string())),
    }
}

type Fetcher = fn(Source, u32, Option<FetchProxy>) -> Result<Vec<u8>, Reject>;
/// A finished fetch: the table, and whether the transfers were held when it failed.
type Fetched = (Result<CountryTable, Reject>, bool);

/// The worker's part: this month's list, or last month's while this month's is not out, unless
/// `kept` (the month of the list in use) is last month already: then [`Reject::NotFound`].
fn fetch_latest(
    now_month: u32,
    kept: Option<u32>,
    fetcher: Fetcher,
    proxy: Option<FetchProxy>,
) -> Result<CountryTable, Reject> {
    match fetch_month(now_month, fetcher, proxy.clone()) {
        Err(Reject::NotFound) => {
            let before = month_before(now_month);
            if kept.is_some_and(|k| k >= before) {
                return Err(Reject::NotFound);
            }
            fetch_month(before, fetcher, proxy)
        }
        other => other,
    }
}

/// Month `ym`'s list from the first [`Source`] that answers with one (D89). [`Reject::NotFound`]
/// when a source said the month is not there, so that the month before is tried; else the first
/// source's error.
fn fetch_month(ym: u32, fetcher: Fetcher, proxy: Option<FetchProxy>) -> Result<CountryTable, Reject> {
    let mut not_found = false;
    let mut first = None;
    for source in Source::ALL {
        match fetcher(source, ym, proxy.clone()).and_then(|body| parse_csv(&body, ym)) {
            Ok(t) => return Ok(t),
            Err(Reject::NotFound) => not_found = true,
            Err(e) => {
                first.get_or_insert(e);
            }
        }
    }
    Err(if not_found { Reject::NotFound } else { first.unwrap_or(Reject::NotFound) })
}

/// The database and its download schedule, for one program.
pub struct GeoIp {
    /// The settings folder, where [`CACHE_FILE`] is kept; `None` keeps nothing between runs.
    dir: Option<PathBuf>,
    enabled: bool,
    /// The table in use (also published), or `None`.
    table: Option<Arc<CountryTable>>,
    /// Its [`CountryTable::ranges`], counted once.
    ranges: usize,
    /// A line for the Logger from [`GeoIp::configure`] (the kept copy loaded), which the next
    /// [`GeoIp::tick`] gives.
    pending: Option<String>,
    error: Option<Reject>,
    next: Option<Instant>,
    running: Option<mpsc::Receiver<Fetched>>,
    fetcher: Fetcher,
    held: fn() -> bool,
    now: fn() -> i64,
    /// `--demo` and the mock engine: [`CountryTable::demo`] while on, never a download.
    demo: bool,
}

impl GeoIp {
    /// For `--demo` and the mock engine: while on, [`CountryTable::demo`] is the table, and
    /// nothing is downloaded or kept.
    pub fn demo(enabled: bool) -> GeoIp {
        let mut g = GeoIp::new(None, false);
        g.demo = true;
        g.configure(enabled);
        g
    }

    /// `settings_dir` keeps [`CACHE_FILE`]; `None` keeps nothing between runs.
    /// With `ROOKPARCEL_GEOIP_DEMO` set (a test aid: a GUI in remote mode against a mock
    /// engine, which has no `--demo`), this is [`GeoIp::demo`].
    pub fn new(settings_dir: Option<PathBuf>, enabled: bool) -> GeoIp {
        let demo = std::env::var_os("ROOKPARCEL_GEOIP_DEMO").is_some();
        let mut g = GeoIp {
            dir: settings_dir.filter(|_| !demo),
            enabled: false,
            table: None,
            ranges: 0,
            pending: None,
            error: None,
            next: None,
            running: None,
            fetcher: fetch,
            held: rookparcel_core::fetch::held,
            now: rookparcel_core::util::time::unix_now,
            demo,
        };
        g.configure(enabled);
        g
    }

    /// From the preferences ([`GuiOptions::resolve_country`]).
    pub fn of(settings_dir: Option<PathBuf>, gui: &GuiOptions) -> GeoIp {
        GeoIp::new(settings_dir, gui.resolve_country)
    }

    fn cache(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(CACHE_FILE))
    }

    /// On: the kept list is loaded and published, and a fetch is due unless it is this month's.
    /// Off: the table is dropped (the kept file stays) and nothing is fetched.
    pub fn configure(&mut self, enabled: bool) {
        if enabled == self.enabled {
            return;
        }
        self.enabled = enabled;
        if !enabled {
            self.table = None;
            self.pending = None;
            self.error = None;
            self.next = None;
            // a fetch under way runs out (`tick` drops its list): one turned on again waits for
            // it instead of starting a second
            publish(None);
            return;
        }
        if self.demo {
            self.set_table(CountryTable::demo());
            return;
        }
        if let Some(t) = self.cache().and_then(|p| load_cache(&p)) {
            let month = month_text(t.month);
            self.set_table(t);
            self.pending = Some(tr!(LogGeoipKept, count = self.ranges, month = month));
        }
        let fresh = self.table.as_ref().is_some_and(|t| t.month >= month_of((self.now)()));
        self.next = (!fresh).then(Instant::now);
    }

    fn set_table(&mut self, t: CountryTable) {
        self.ranges = t.ranges();
        let t = Arc::new(t);
        self.table = Some(t.clone());
        publish(Some(t));
    }

    /// The Preferences' status line under the box: empty while it is off; the list in use (its
    /// ranges and month), after the last download's error when that failed.
    pub fn status(&self) -> String {
        if !self.enabled {
            return String::new();
        }
        let have =
            self.table.as_ref().map(|t| tr!(GeoipStatusOk, count = self.ranges, month = month_text(t.month)));
        match (&self.error, have) {
            (Some(e), Some(have)) => format!("{} {have}", tr!(TrackersStatusFailed, error = e.text())),
            (Some(e), None) => tr!(TrackersStatusFailed, error = e.text()),
            (None, Some(have)) => have,
            (None, None) => tr!(TrackersStatusNone).to_owned(),
        }
    }

    /// Whether peer countries are on.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The table in use.
    pub fn table(&self) -> Option<&Arc<CountryTable>> {
        self.table.as_ref()
    }

    /// Takes a finished fetch and starts one that is due, on a worker thread, unless the
    /// transfers are held. `proxy` is asked only when a fetch starts. Returns lines for the
    /// Logger.
    pub fn tick(&mut self, proxy: impl FnOnce() -> Option<FetchProxy>) -> Vec<String> {
        let mut log: Vec<String> = self.pending.take().into_iter().collect();
        if let Some(rx) = &self.running {
            match rx.try_recv() {
                Ok((result, held)) => {
                    self.running = None;
                    if self.enabled {
                        self.fetch_done(result, held, &mut log);
                    } else if let Some(part) = self.cache().map(part_of) {
                        // turned off meanwhile: nobody wants this list
                        let _ = std::fs::remove_file(part);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return log,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.running = None;
                    self.next = self.enabled.then(|| Instant::now() + RETRY);
                }
            }
        }
        // this month's list in use since a month ago: the next month's is due now
        if self.enabled && !self.demo && self.next.is_none() && self.running.is_none() {
            let current = month_of((self.now)());
            if self.table.as_ref().is_some_and(|t| t.month < current) {
                self.next = Some(Instant::now());
            }
        }
        if !self.enabled || self.running.is_some() || self.next.is_none_or(|t| Instant::now() < t) {
            return log;
        }
        if (self.held)() {
            return log;
        }
        self.next = None;
        let (tx, rx) = mpsc::channel();
        let kept = self.table.as_ref().map(|t| t.month);
        let (proxy, fetcher, held, month, part) =
            (proxy(), self.fetcher, self.held, month_of((self.now)()), self.cache().map(part_of));
        let spawned = std::thread::Builder::new().name("geoip".into()).spawn(move || {
            let result = fetch_latest(month, kept, fetcher, proxy).inspect(|t| {
                // a `.part` this table could not be written to must not stand in for it
                if let Some(p) = part.filter(|p| private_file::write(p, &t.to_bytes()).is_err()) {
                    let _ = std::fs::remove_file(p);
                }
            });
            let held = result.is_err() && held();
            let _ = tx.send((result, held));
        });
        match spawned {
            Ok(_) => self.running = Some(rx),
            Err(_) => self.next = Some(Instant::now() + RETRY),
        }
        log
    }

    fn fetch_done(&mut self, result: Result<CountryTable, Reject>, held: bool, log: &mut Vec<String>) {
        let current = month_of((self.now)());
        match result {
            Ok(t) => {
                log.push(tr!(LogGeoipLoaded, count = t.ranges(), month = month_text(t.month)));
                // last month's list: this month's is tried again tomorrow
                self.next = (t.month < current).then(|| Instant::now() + REFRESH);
                self.error = None;
                if let Some(cache) = self.cache() {
                    let part = part_of(cache.clone());
                    if std::fs::rename(&part, &cache).is_err() {
                        let _ = std::fs::remove_file(part);
                    }
                }
                self.set_table(t);
            }
            // the hold came meanwhile: tried again once it is lifted
            Err(_) if held => self.next = Some(Instant::now()),
            // this month's is not out yet and last month's is in use: tried again tomorrow
            Err(Reject::NotFound)
                if self.table.as_ref().is_some_and(|t| t.month >= month_before(current)) =>
            {
                self.next = Some(Instant::now() + REFRESH);
            }
            Err(e) => {
                log.push(tr!(LogGeoipError, error = e.text()));
                self.error = Some(e);
                self.next = Some(Instant::now() + RETRY);
            }
        }
    }

    /// The last download's error, while it is the newest news.
    pub fn error(&self) -> Option<&Reject> {
        self.error.as_ref()
    }
}

impl Drop for GeoIp {
    fn drop(&mut self) {
        if self.enabled {
            publish(None);
        }
    }
}

/// A list's month (`yyyymm`) as the Logger and the status line name it: `2026-11`.
fn month_text(ym: u32) -> String {
    format!("{}-{:02}", ym / 100, ym % 100)
}

fn part_of(cache: PathBuf) -> PathBuf {
    let mut s = cache.into_os_string();
    s.push(".part");
    PathBuf::from(s)
}

fn load_cache(path: &Path) -> Option<CountryTable> {
    let b = std::fs::read(path).ok()?;
    CountryTable::from_bytes(&b)
}

/// ISO 3166-1 alpha-2 codes in order, with Kosovo's user-assigned `XK`, and their English short
/// names. A country's place here is its index in the flag atlas (`assets/flags`), so codes are
/// only ever added in order with the atlas rebuilt.
pub const COUNTRIES: &[(&str, &str)] = &[
    ("AD", "Andorra"),
    ("AE", "United Arab Emirates"),
    ("AF", "Afghanistan"),
    ("AG", "Antigua and Barbuda"),
    ("AI", "Anguilla"),
    ("AL", "Albania"),
    ("AM", "Armenia"),
    ("AO", "Angola"),
    ("AQ", "Antarctica"),
    ("AR", "Argentina"),
    ("AS", "American Samoa"),
    ("AT", "Austria"),
    ("AU", "Australia"),
    ("AW", "Aruba"),
    ("AX", "Åland Islands"),
    ("AZ", "Azerbaijan"),
    ("BA", "Bosnia and Herzegovina"),
    ("BB", "Barbados"),
    ("BD", "Bangladesh"),
    ("BE", "Belgium"),
    ("BF", "Burkina Faso"),
    ("BG", "Bulgaria"),
    ("BH", "Bahrain"),
    ("BI", "Burundi"),
    ("BJ", "Benin"),
    ("BL", "Saint Barthélemy"),
    ("BM", "Bermuda"),
    ("BN", "Brunei"),
    ("BO", "Bolivia"),
    ("BQ", "Caribbean Netherlands"),
    ("BR", "Brazil"),
    ("BS", "Bahamas"),
    ("BT", "Bhutan"),
    ("BV", "Bouvet Island"),
    ("BW", "Botswana"),
    ("BY", "Belarus"),
    ("BZ", "Belize"),
    ("CA", "Canada"),
    ("CC", "Cocos (Keeling) Islands"),
    ("CD", "DR Congo"),
    ("CF", "Central African Republic"),
    ("CG", "Republic of the Congo"),
    ("CH", "Switzerland"),
    ("CI", "Côte d'Ivoire"),
    ("CK", "Cook Islands"),
    ("CL", "Chile"),
    ("CM", "Cameroon"),
    ("CN", "China"),
    ("CO", "Colombia"),
    ("CR", "Costa Rica"),
    ("CU", "Cuba"),
    ("CV", "Cape Verde"),
    ("CW", "Curaçao"),
    ("CX", "Christmas Island"),
    ("CY", "Cyprus"),
    ("CZ", "Czechia"),
    ("DE", "Germany"),
    ("DJ", "Djibouti"),
    ("DK", "Denmark"),
    ("DM", "Dominica"),
    ("DO", "Dominican Republic"),
    ("DZ", "Algeria"),
    ("EC", "Ecuador"),
    ("EE", "Estonia"),
    ("EG", "Egypt"),
    ("EH", "Western Sahara"),
    ("ER", "Eritrea"),
    ("ES", "Spain"),
    ("ET", "Ethiopia"),
    ("FI", "Finland"),
    ("FJ", "Fiji"),
    ("FK", "Falkland Islands"),
    ("FM", "Micronesia"),
    ("FO", "Faroe Islands"),
    ("FR", "France"),
    ("GA", "Gabon"),
    ("GB", "United Kingdom"),
    ("GD", "Grenada"),
    ("GE", "Georgia"),
    ("GF", "French Guiana"),
    ("GG", "Guernsey"),
    ("GH", "Ghana"),
    ("GI", "Gibraltar"),
    ("GL", "Greenland"),
    ("GM", "Gambia"),
    ("GN", "Guinea"),
    ("GP", "Guadeloupe"),
    ("GQ", "Equatorial Guinea"),
    ("GR", "Greece"),
    ("GS", "South Georgia and the South Sandwich Islands"),
    ("GT", "Guatemala"),
    ("GU", "Guam"),
    ("GW", "Guinea-Bissau"),
    ("GY", "Guyana"),
    ("HK", "Hong Kong"),
    ("HM", "Heard Island and McDonald Islands"),
    ("HN", "Honduras"),
    ("HR", "Croatia"),
    ("HT", "Haiti"),
    ("HU", "Hungary"),
    ("ID", "Indonesia"),
    ("IE", "Ireland"),
    ("IL", "Israel"),
    ("IM", "Isle of Man"),
    ("IN", "India"),
    ("IO", "British Indian Ocean Territory"),
    ("IQ", "Iraq"),
    ("IR", "Iran"),
    ("IS", "Iceland"),
    ("IT", "Italy"),
    ("JE", "Jersey"),
    ("JM", "Jamaica"),
    ("JO", "Jordan"),
    ("JP", "Japan"),
    ("KE", "Kenya"),
    ("KG", "Kyrgyzstan"),
    ("KH", "Cambodia"),
    ("KI", "Kiribati"),
    ("KM", "Comoros"),
    ("KN", "Saint Kitts and Nevis"),
    ("KP", "North Korea"),
    ("KR", "South Korea"),
    ("KW", "Kuwait"),
    ("KY", "Cayman Islands"),
    ("KZ", "Kazakhstan"),
    ("LA", "Laos"),
    ("LB", "Lebanon"),
    ("LC", "Saint Lucia"),
    ("LI", "Liechtenstein"),
    ("LK", "Sri Lanka"),
    ("LR", "Liberia"),
    ("LS", "Lesotho"),
    ("LT", "Lithuania"),
    ("LU", "Luxembourg"),
    ("LV", "Latvia"),
    ("LY", "Libya"),
    ("MA", "Morocco"),
    ("MC", "Monaco"),
    ("MD", "Moldova"),
    ("ME", "Montenegro"),
    ("MF", "Saint Martin"),
    ("MG", "Madagascar"),
    ("MH", "Marshall Islands"),
    ("MK", "North Macedonia"),
    ("ML", "Mali"),
    ("MM", "Myanmar"),
    ("MN", "Mongolia"),
    ("MO", "Macao"),
    ("MP", "Northern Mariana Islands"),
    ("MQ", "Martinique"),
    ("MR", "Mauritania"),
    ("MS", "Montserrat"),
    ("MT", "Malta"),
    ("MU", "Mauritius"),
    ("MV", "Maldives"),
    ("MW", "Malawi"),
    ("MX", "Mexico"),
    ("MY", "Malaysia"),
    ("MZ", "Mozambique"),
    ("NA", "Namibia"),
    ("NC", "New Caledonia"),
    ("NE", "Niger"),
    ("NF", "Norfolk Island"),
    ("NG", "Nigeria"),
    ("NI", "Nicaragua"),
    ("NL", "Netherlands"),
    ("NO", "Norway"),
    ("NP", "Nepal"),
    ("NR", "Nauru"),
    ("NU", "Niue"),
    ("NZ", "New Zealand"),
    ("OM", "Oman"),
    ("PA", "Panama"),
    ("PE", "Peru"),
    ("PF", "French Polynesia"),
    ("PG", "Papua New Guinea"),
    ("PH", "Philippines"),
    ("PK", "Pakistan"),
    ("PL", "Poland"),
    ("PM", "Saint Pierre and Miquelon"),
    ("PN", "Pitcairn Islands"),
    ("PR", "Puerto Rico"),
    ("PS", "Palestine"),
    ("PT", "Portugal"),
    ("PW", "Palau"),
    ("PY", "Paraguay"),
    ("QA", "Qatar"),
    ("RE", "Réunion"),
    ("RO", "Romania"),
    ("RS", "Serbia"),
    ("RU", "Russia"),
    ("RW", "Rwanda"),
    ("SA", "Saudi Arabia"),
    ("SB", "Solomon Islands"),
    ("SC", "Seychelles"),
    ("SD", "Sudan"),
    ("SE", "Sweden"),
    ("SG", "Singapore"),
    ("SH", "Saint Helena, Ascension and Tristan da Cunha"),
    ("SI", "Slovenia"),
    ("SJ", "Svalbard and Jan Mayen"),
    ("SK", "Slovakia"),
    ("SL", "Sierra Leone"),
    ("SM", "San Marino"),
    ("SN", "Senegal"),
    ("SO", "Somalia"),
    ("SR", "Suriname"),
    ("SS", "South Sudan"),
    ("ST", "São Tomé and Príncipe"),
    ("SV", "El Salvador"),
    ("SX", "Sint Maarten"),
    ("SY", "Syria"),
    ("SZ", "Eswatini"),
    ("TC", "Turks and Caicos Islands"),
    ("TD", "Chad"),
    ("TF", "French Southern and Antarctic Lands"),
    ("TG", "Togo"),
    ("TH", "Thailand"),
    ("TJ", "Tajikistan"),
    ("TK", "Tokelau"),
    ("TL", "Timor-Leste"),
    ("TM", "Turkmenistan"),
    ("TN", "Tunisia"),
    ("TO", "Tonga"),
    ("TR", "Türkiye"),
    ("TT", "Trinidad and Tobago"),
    ("TV", "Tuvalu"),
    ("TW", "Taiwan"),
    ("TZ", "Tanzania"),
    ("UA", "Ukraine"),
    ("UG", "Uganda"),
    ("UM", "United States Minor Outlying Islands"),
    ("US", "United States"),
    ("UY", "Uruguay"),
    ("UZ", "Uzbekistan"),
    ("VA", "Vatican City"),
    ("VC", "Saint Vincent and the Grenadines"),
    ("VE", "Venezuela"),
    ("VG", "British Virgin Islands"),
    ("VI", "United States Virgin Islands"),
    ("VN", "Vietnam"),
    ("VU", "Vanuatu"),
    ("WF", "Wallis and Futuna"),
    ("WS", "Samoa"),
    ("XK", "Kosovo"),
    ("YE", "Yemen"),
    ("YT", "Mayotte"),
    ("ZA", "South Africa"),
    ("ZM", "Zambia"),
    ("ZW", "Zimbabwe"),
];

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "1.0.0.0,1.0.0.255,AU\n\
        1.0.1.0,1.0.3.255,CN\n\
        1.0.4.0,1.0.7.255,AU\n\
        2.16.0.0,2.16.255.255,ZZ\n\
        5.0.0.0,5.255.255.255,DE\n\
        2001:200::,2001:200:ffff:ffff:ffff:ffff:ffff:ffff,JP\n\
        2a00:1450::,2a00:1450:ffff:ffff:ffff:ffff:ffff:ffff,IE\n";

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn code(t: &CountryTable, s: &str) -> Option<&'static str> {
        t.lookup(ip(s)).map(Country::code)
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rp-geoip-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_country_table_is_sorted_and_fits_a_byte() {
        assert!(COUNTRIES.windows(2).all(|w| w[0].0 < w[1].0), "sorted by code, no duplicates");
        assert!(COUNTRIES.len() < 255);
        assert!(
            COUNTRIES
                .iter()
                .all(|(c, n)| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()) && !n.is_empty())
        );
        assert_eq!(Country::from_code("de").map(Country::name), Some("Germany"));
        assert_eq!(Country::from_code("ZZ"), None);
        assert_eq!(COUNTRIES.len(), 250);
    }

    #[test]
    fn months_and_addresses() {
        assert_eq!(month_of(0), 197_001);
        assert_eq!(month_of(1_796_043_872), 202_611);
        assert_eq!(month_before(202_601), 202_512);
        assert_eq!(month_before(202_611), 202_610);
        assert_eq!(url_for(202_611), "https://download.db-ip.com/free/dbip-country-lite-2026-11.csv.gz");
        assert_eq!(
            mirror_url_for(202_611),
            "https://github.com/Balls0fSteel/Rookparcel/releases/download/geoip/dbip-country-lite-2026-11.csv.gz"
        );
    }

    #[test]
    fn a_list_is_read_merged_and_looked_up() {
        let t = parse_csv(CSV.as_bytes(), 202_611).unwrap();
        assert_eq!(code(&t, "1.0.0.1"), Some("AU"));
        assert_eq!(code(&t, "1.0.2.9"), Some("CN"));
        assert_eq!(code(&t, "1.0.7.255"), Some("AU"));
        assert_eq!(code(&t, "1.0.8.0"), None, "after the last range of a block");
        assert_eq!(code(&t, "0.255.255.255"), None, "before the first");
        assert_eq!(code(&t, "2.16.1.1"), None, "ZZ is no country");
        assert_eq!(code(&t, "5.9.9.9"), Some("DE"));
        assert_eq!(code(&t, "::ffff:5.1.2.3"), Some("DE"), "an IPv4-mapped address");
        assert_eq!(code(&t, "2001:200:1::5"), Some("JP"));
        assert_eq!(code(&t, "2a00:1450:4001:80b::200e"), Some("IE"));
        assert_eq!(code(&t, "2a00:1451::1"), None);
        assert_eq!(t.ranges(), 6);
    }

    #[test]
    fn local_addresses_have_no_country() {
        let t = parse_csv(
            b"0.0.0.0,255.255.255.255,US\n::,ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff,US\n",
            202_611,
        )
        .unwrap();
        for a in [
            "10.1.2.3",
            "192.168.1.5",
            "172.16.0.1",
            "127.0.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "::1",
            "fe80::1",
            "fd00::5",
            "ff02::1",
            "::",
        ] {
            assert_eq!(code(&t, a), None, "{a}");
        }
        assert_eq!(code(&t, "8.8.8.8"), Some("US"));
        assert_eq!(code(&t, "2606:4700::1"), Some("US"));
    }

    #[test]
    fn the_demo_table_gives_the_mock_peers_countries() {
        let t = CountryTable::demo();
        assert_eq!(code(&t, "192.0.2.7"), Some("DE"));
        assert_eq!(code(&t, "198.51.100.200"), Some("JP"));
        assert_eq!(code(&t, "203.0.113.1"), Some("BR"));
        assert_eq!(code(&t, "10.0.0.1"), None);
        let real = parse_csv(b"192.0.2.0,192.0.2.255,DE\n", 1).unwrap();
        assert_eq!(code(&real, "192.0.2.7"), None, "only the demo's table");
    }

    #[test]
    fn a_v6_range_starting_in_the_last_ones_64_keeps_the_rest() {
        let csv = "2a01::,2a01::ffff,DE
2a01::1:0,2a01:0:0:5::,FR
2a01:0:0:6::,2a01:0:0:6::ff,IT
";
        let t = parse_csv(csv.as_bytes(), 1).unwrap();
        assert_eq!(code(&t, "2a01::5"), Some("DE"), "the /64 keeps the first");
        assert_eq!(code(&t, "2a01:0:0:3::1"), Some("FR"), "the rest of the second range");
        assert_eq!(code(&t, "2a01:0:0:6::1"), Some("IT"));
    }

    /// D89: DB-IP first; the mirror when DB-IP fails or answers with something else than a
    /// list; "not out" from either moves on to the month before.
    #[test]
    fn the_mirror_stands_in_for_db_ip() {
        fn blocked(s: Source, _: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
            match s {
                Source::DbIp => Err(Reject::Fetch("HTTP 403 Forbidden".into())),
                Source::Mirror => Ok(CSV.as_bytes().to_vec()),
            }
        }
        fn challenge(s: Source, _: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
            match s {
                Source::DbIp => Ok(b"<!DOCTYPE html><title>Just a moment</title>".to_vec()),
                Source::Mirror => Ok(CSV.as_bytes().to_vec()),
            }
        }
        fn db_ip_only(s: Source, _: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
            assert_eq!(s, Source::DbIp, "the mirror is not asked when DB-IP answers");
            Ok(CSV.as_bytes().to_vec())
        }
        fn mirror_behind(s: Source, ym: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
            // DB-IP unreachable, the mirror without this month's file yet
            match (s, ym) {
                (Source::DbIp, _) => Err(Reject::Fetch("timed out".into())),
                (Source::Mirror, 202_611) => Err(Reject::NotFound),
                (Source::Mirror, _) => Ok(CSV.as_bytes().to_vec()),
            }
        }
        fn both_down(s: Source, _: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
            Err(Reject::Fetch(format!("{s:?} down")))
        }
        for f in [blocked as Fetcher, challenge, db_ip_only] {
            assert_eq!(fetch_latest(202_611, None, f, None).unwrap().month, 202_611);
        }
        assert_eq!(fetch_latest(202_611, None, mirror_behind, None).unwrap().month, 202_610);
        assert_eq!(
            fetch_latest(202_611, None, both_down, None).unwrap_err(),
            Reject::Fetch("DbIp down".into())
        );
    }

    #[test]
    fn what_is_not_a_list_is_refused() {
        assert_eq!(parse_csv(b"<html><body>404 Not Found</body></html>\n", 1).unwrap_err(), Reject::NotAList);
        assert_eq!(parse_csv(b"", 1).unwrap_err(), Reject::NotAList);
        // out of order and overlapping lines are not ranges; more of them than ranges refuses all
        let bad = "5.0.0.0,5.0.0.255,DE\n1.0.0.0,1.0.0.255,AU\n5.0.0.10,5.0.1.0,FR\n";
        assert_eq!(parse_csv(bad.as_bytes(), 1).unwrap_err(), Reject::NotAList);
        // a few are skipped
        let some = format!("{CSV}junk line\n9.9.9.9,1.1.1.1,US\n");
        let t = parse_csv(some.as_bytes(), 1).unwrap();
        assert_eq!(code(&t, "9.9.9.9"), None);
        assert_eq!(code(&t, "5.1.1.1"), Some("DE"));
        // mixed families, a long code, a script
        assert!(parse_csv(b"1.0.0.0,::1,US\n1.0.0.0,1.0.0.1,USA\n1.0.0.0,1.0.0.1,<s\n", 1).is_err());
    }

    #[test]
    fn the_packed_form_round_trips_and_is_checked() {
        let t = parse_csv(CSV.as_bytes(), 202_611).unwrap();
        let b = t.to_bytes();
        assert_eq!(CountryTable::from_bytes(&b), Some(t.clone()));
        assert_eq!(CountryTable::from_bytes(&b[..b.len() - 1]), None, "cut short");
        let mut wrong = b.clone();
        wrong[0] = b'X';
        assert_eq!(CountryTable::from_bytes(&wrong), None, "not ours");
        let mut country = b.clone();
        let at = 20 + t.v4.len() * 4;
        country[at] = 255;
        assert_eq!(CountryTable::from_bytes(&country), None, "a country past the table");
        let mut order = b.clone();
        order[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(CountryTable::from_bytes(&order), None, "starts out of order");
    }

    fn csv_now(_: Source, ym: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
        assert_eq!(ym, 202_611);
        Ok(CSV.as_bytes().to_vec())
    }

    fn csv_last_month(_: Source, ym: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
        if ym == 202_611 { Err(Reject::NotFound) } else { Ok(CSV.as_bytes().to_vec()) }
    }

    static FETCHES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    use std::sync::atomic::Ordering;

    fn december_not_out(_: Source, ym: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
        assert_eq!(ym, 202_612, "November's is kept");
        FETCHES.fetch_add(1, Ordering::SeqCst);
        Err(Reject::NotFound)
    }

    fn slow_csv_now(_: Source, ym: u32, p: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
        FETCHES.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(200));
        csv_now(Source::DbIp, ym, p)
    }

    fn html(_: Source, _: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
        Ok(b"<!DOCTYPE html><html>maintenance</html>".to_vec())
    }

    fn never(_: Source, _: u32, _: Option<FetchProxy>) -> Result<Vec<u8>, Reject> {
        panic!("fetched");
    }

    fn not_held() -> bool {
        false
    }

    fn nov_2026() -> i64 {
        1_796_043_872
    }

    fn dec_2026() -> i64 {
        1_796_186_588
    }

    fn geo(dir: Option<PathBuf>, fetcher: Fetcher) -> GeoIp {
        let mut g = GeoIp::new(dir, false);
        g.fetcher = fetcher;
        g.held = not_held;
        g.now = nov_2026;
        g
    }

    fn run(g: &mut GeoIp) -> Vec<String> {
        let mut log = g.tick(|| None);
        for _ in 0..1000 {
            if g.running.is_none() {
                return log;
            }
            std::thread::sleep(Duration::from_millis(5));
            log.extend(g.tick(|| None));
        }
        panic!("the fetch never finished");
    }

    /// One test drives the process-wide table, so nothing else races it.
    #[test]
    fn the_schedule_the_cache_and_the_published_table() {
        // off: nothing is fetched or published
        let mut g = geo(None, never);
        assert!(run(&mut g).is_empty());
        assert!(current().is_none());

        // on: this month's list is fetched, kept and published
        let dir = temp("schedule");
        let mut g = geo(Some(dir.clone()), csv_now);
        g.configure(true);
        assert_eq!(g.status(), tr!(TrackersStatusNone));
        let log = run(&mut g);
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(log[0].contains("2026-11"), "{log:?}");
        assert_eq!(lookup(ip("5.6.7.8")).map(Country::code), Some("DE"));
        assert!(dir.join(CACHE_FILE).is_file() && !dir.join("geoip.bin.part").exists());
        assert!(g.next.is_none(), "this month's list waits for next month");
        let ranges = g.table().unwrap().ranges();
        let ok = tr!(GeoipStatusOk, count = ranges, month = "2026-11");
        assert_eq!(g.status(), ok);

        // a program left running into the next month asks for its list; not out yet, last
        // month's is the one in use: it is not fetched again, and nothing is logged
        g.now = dec_2026;
        g.fetcher = december_not_out;
        assert!(run(&mut g).is_empty());
        assert_eq!(FETCHES.load(Ordering::SeqCst), 2, "December's only, from DB-IP and the mirror");
        assert!(g.next.is_some_and(|t| t > Instant::now() + REFRESH / 2), "tried again tomorrow");
        assert_eq!(g.error(), None);
        assert_eq!(lookup(ip("5.6.7.8")).map(Country::code), Some("DE"));
        g.now = nov_2026;

        // off drops the table, the file stays; on again loads it without a fetch, and the Logger
        // says so at the next tick
        g.configure(false);
        assert!(current().is_none());
        assert_eq!(g.status(), "");
        assert!(dir.join(CACHE_FILE).is_file());
        g.fetcher = never;
        g.configure(true);
        assert_eq!(run(&mut g), [tr!(LogGeoipKept, count = ranges, month = "2026-11")]);
        assert!(run(&mut g).is_empty(), "once");
        assert_eq!(lookup(ip("1.0.2.1")).map(Country::code), Some("CN"));
        assert_eq!(g.status(), ok);
        // turned off before the tick: nothing is said
        g.configure(false);
        g.configure(true);
        g.configure(false);
        assert!(run(&mut g).is_empty());
        g.configure(true);
        drop(g);
        assert!(current().is_none(), "dropped with its owner");

        // a corrupt file is not used, and the list is fetched again
        std::fs::write(dir.join(CACHE_FILE), b"RPGEOIP1 not a table").unwrap();
        let mut g = geo(Some(dir.clone()), csv_last_month);
        g.configure(true);
        assert!(current().is_none());
        let log = run(&mut g);
        assert!(log[0].contains("2026-10"), "last month's while this month's is not out: {log:?}");
        assert!(g.next.is_some(), "this month's is tried again later");

        // a refused answer keeps the table in use and logs why
        g.fetcher = html;
        g.next = Some(Instant::now());
        let log = run(&mut g);
        assert_eq!(log.len(), 1);
        assert_eq!(g.error(), Some(&Reject::NotAList));
        assert_eq!(lookup(ip("5.6.7.8")).map(Country::code), Some("DE"));
        let failed = tr!(TrackersStatusFailed, error = tr!(GeoipErrNotList));
        assert_eq!(g.status(), format!("{failed} {}", tr!(GeoipStatusOk, count = ranges, month = "2026-10")));
        drop(g);
        let _ = std::fs::remove_dir_all(dir);

        // turned off and on during a fetch: no second fetch starts beside it, and its list is
        // used once it is in
        let dir = temp("offon");
        FETCHES.store(0, Ordering::SeqCst);
        let mut g = geo(Some(dir.clone()), slow_csv_now);
        g.configure(true);
        assert!(g.tick(|| None).is_empty() && g.running.is_some());
        g.configure(false);
        assert!(g.tick(|| None).is_empty());
        g.configure(true);
        let log = run(&mut g);
        assert_eq!(log.len(), 1, "{log:?}");
        assert_eq!(FETCHES.load(Ordering::SeqCst), 1);
        assert_eq!(lookup(ip("5.6.7.8")).map(Country::code), Some("DE"));
        drop(g);
        let _ = std::fs::remove_dir_all(dir);
    }
}

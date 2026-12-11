//! Web UI credentials and logins: session ids and the failed-login ban list. The password
//! hashes (PBKDF2-HMAC-SHA256) live in `rookparcel_core::crypto::password` and are re-exported
//! here.

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use rookparcel_core::crypto::Sha256;

pub use rookparcel_core::crypto::password::{
    DEFAULT_ITERATIONS, HASH_PREFIX, PasswordHash, constant_time_eq, hmac_sha256, pbkdf2_sha256, random_hex,
};

/// A new hash of `plain` (a new Web UI password or API key). PBKDF2 is slow on purpose, so a
/// request makes it without the State lock, which every client waits for (bug hunt 2026-11-21,
/// follow-up of 11).
pub(crate) fn new_hash(plain: &str, iterations: u32) -> PasswordHash {
    #[cfg(test)]
    tests::hashing();
    PasswordHash::new(plain, iterations)
}

/// `hash.verify(plain)` for a current password, without the State lock as [`new_hash`].
pub(crate) fn verify(hash: &PasswordHash, plain: &str) -> bool {
    #[cfg(test)]
    tests::hashing();
    hash.verify(plain)
}

/// Failed logins per client (qBittorrent `web_ui_max_auth_fail_count` /
/// `web_ui_ban_duration`). An IPv4 client is its address; an IPv6 client is its /64, since a
/// host given a /64 can pick any address in it (privacy addresses, or on purpose) and would
/// otherwise get a fresh count with each one. qBittorrent bans per address; the /64 is ours
/// (security review, 2026-10-22).
///
/// qBittorrent's count lasts until a ban or a good login; here a count also lapses when the
/// client's last failure is older than the ban duration (at least [`MIN_FAIL_WINDOW`]), so
/// sparse typos over days do not add up to a ban (bug hunt 2026-11-05, 37).
#[derive(Default)]
pub struct BanList {
    /// The failures, the last failure's time and the end of the ban, per client.
    entries: HashMap<IpAddr, Failures>,
}

struct Failures {
    count: u32,
    last: Instant,
    until: Option<Instant>,
}

/// The shortest time a failure is remembered, for a ban duration of zero or a few seconds.
pub const MIN_FAIL_WINDOW: Duration = Duration::from_secs(60);

/// What a client's failures are counted under: an IPv4 address (IPv4-mapped IPv6 included) as
/// is, an IPv6 address with its last 64 bits cleared.
pub(crate) fn ban_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6((u128::from(v6) & !u128::from(u64::MAX)).into()),
        v4 => v4,
    }
}

impl BanList {
    pub fn is_banned(&mut self, ip: IpAddr, now: Instant) -> bool {
        let ip = ban_key(ip);
        match self.entries.get(&ip).map(|f| f.until) {
            Some(Some(until)) if until > now => true,
            Some(Some(_)) => {
                self.entries.remove(&ip);
                false
            }
            _ => false,
        }
    }

    /// Counts a failure; true when this one got the client banned. A count whose last failure
    /// is older than `ban` (at least [`MIN_FAIL_WINDOW`]) starts again from this one.
    pub fn failed(&mut self, ip: IpAddr, max_fails: u32, ban: Duration, now: Instant) -> bool {
        let ip = ban_key(ip);
        let window = ban.max(MIN_FAIL_WINDOW);
        let lapsed = |f: &Failures| f.until.is_none() && now.saturating_duration_since(f.last) >= window;
        if self.entries.len() > 10_000 {
            // Bounded: forget addresses that are not banned.
            self.entries.retain(|_, f| f.until.is_some_and(|u| u > now));
        }
        let e = self.entries.entry(ip).or_insert(Failures { count: 0, last: now, until: None });
        if lapsed(e) {
            e.count = 0;
        }
        e.count += 1;
        e.last = now;
        if max_fails > 0 && e.count >= max_fails {
            e.until = Some(now + ban);
            return true;
        }
        false
    }

    pub fn succeeded(&mut self, ip: IpAddr) {
        self.entries.remove(&ban_key(ip));
    }
}

/// The shortest API key the Preferences take (`webui.api_key`).
pub const API_KEY_MIN_LEN: usize = 16;

/// The token of an `Authorization: Bearer <token>` header (the scheme in any case).
pub fn bearer_token(authorization: &str) -> Option<&str> {
    let (scheme, token) = authorization.trim().split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

/// The SHA-256 of an API key: what the last key that verified is remembered as, so the
/// PBKDF2 hash runs once per key rather than per request.
pub fn key_digest(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).0
}

/// One entry of the subnet whitelist (`webui.bypass_auth_subnets`): an address and the length
/// of its network prefix. An IPv4-mapped IPv6 subnet is kept as its IPv4 one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subnet {
    addr: IpAddr,
    prefix: u8,
}

impl Subnet {
    /// `a.b.c.d/n`, `x:y::z/n`, or a bare address (the whole prefix).
    pub fn parse(s: &str) -> Option<Subnet> {
        let s = s.trim();
        let (addr, prefix) = match s.split_once('/') {
            Some((a, p)) => {
                if p.is_empty() || !p.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                (a.trim().parse::<IpAddr>().ok()?, Some(p.parse::<u8>().ok()?))
            }
            None => (s.parse::<IpAddr>().ok()?, None),
        };
        let max = if addr.is_ipv4() { 32 } else { 128 };
        let prefix = prefix.unwrap_or(max);
        if prefix > max {
            return None;
        }
        Some(match addr {
            IpAddr::V6(v6) if prefix >= 96 && v6.to_ipv4_mapped().is_some() => {
                Subnet { addr: IpAddr::V4(v6.to_ipv4_mapped().expect("checked")), prefix: prefix - 96 }
            }
            _ => Subnet { addr, prefix },
        })
    }

    /// Whether `ip` (IPv4-mapped counting as IPv4) is in this subnet.
    pub fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip.to_canonical()) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                let mask = u32::MAX.checked_shl(32 - u32::from(self.prefix)).unwrap_or(0);
                u32::from(net) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                let mask = u128::MAX.checked_shl(128 - u32::from(self.prefix)).unwrap_or(0);
                u128::from(net) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

/// The entries of a `;`- or `,`-separated subnet list, blanks skipped; the first entry that is
/// not a subnet or an address is the error.
pub fn parse_subnets(list: &str) -> Result<Vec<Subnet>, String> {
    list.split([';', ',', '\n'])
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(|e| Subnet::parse(e).ok_or_else(|| e.to_owned()))
        .collect()
}

/// Whether `ip` is in one of the list's subnets (entries that do not parse match nothing).
pub fn subnets_contain(list: &str, ip: IpAddr) -> bool {
    list.split([';', ',', '\n']).filter_map(Subnet::parse).any(|s| s.contains(ip))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use std::cell::RefCell;

    thread_local! {
        /// Called on this thread before each [`new_hash`] and [`verify`] (a test's look at the
        /// State lock while a hash is made).
        static ON_HASH: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    }

    pub(crate) fn hashing() {
        ON_HASH.with(|h| {
            if let Some(f) = h.borrow().as_ref() {
                f()
            }
        });
    }

    /// Runs `f` before each hash this thread makes or verifies, until `None`.
    pub(crate) fn on_hash(f: Option<Box<dyn Fn()>>) {
        ON_HASH.with(|h| *h.borrow_mut() = f);
    }

    #[test]
    fn subnets_parse_and_match() {
        let ip = |s: &str| -> IpAddr { s.parse().unwrap() };
        let any4 = Subnet::parse("0.0.0.0/0").unwrap();
        assert!(any4.contains(ip("1.2.3.4")) && any4.contains(ip("255.255.255.255")));
        assert!(any4.contains(ip("::ffff:10.0.0.1")));
        assert!(!any4.contains(ip("::1")));
        let host = Subnet::parse("192.168.1.10/32").unwrap();
        assert!(host.contains(ip("192.168.1.10")) && !host.contains(ip("192.168.1.11")));
        assert_eq!(Subnet::parse(" 192.168.1.10 "), Some(host));
        let lan = Subnet::parse("192.168.1.0/24").unwrap();
        assert!(lan.contains(ip("192.168.1.0")) && lan.contains(ip("192.168.1.255")));
        assert!(!lan.contains(ip("192.168.0.255")) && !lan.contains(ip("192.168.2.0")));
        assert!(lan.contains(ip("::ffff:192.168.1.7")));
        // host bits in the entry are ignored, as qBittorrent's parser does
        assert!(Subnet::parse("10.1.2.3/8").unwrap().contains(ip("10.200.0.1")));
        let v6 = Subnet::parse("2001:db8::/32").unwrap();
        assert!(v6.contains(ip("2001:db8:ffff::1")) && !v6.contains(ip("2001:db9::1")));
        assert!(!v6.contains(ip("10.0.0.1")));
        assert!(Subnet::parse("::/0").unwrap().contains(ip("fe80::1")));
        assert!(Subnet::parse("::1").unwrap().contains(ip("::1")));
        // a mapped subnet is its IPv4 one
        assert_eq!(Subnet::parse("::ffff:10.0.0.0/104"), Subnet::parse("10.0.0.0/8"));
        for bad in [
            "",
            "10.0.0.0/33",
            "::/129",
            "10.0.0/8",
            "10.0.0.0/",
            "10.0.0.0/-1",
            "host",
            "1.2.3.4/8/8",
            "1.2.3.4/+8",
        ] {
            assert_eq!(Subnet::parse(bad), None, "{bad}");
        }
        assert_eq!(parse_subnets(" 10.0.0.0/8; ;fd00::/8 , 127.0.0.1").map(|v| v.len()), Ok(3));
        assert_eq!(parse_subnets("10.0.0.0/8;nope;also bad"), Err("nope".to_owned()));
        assert_eq!(parse_subnets(""), Ok(Vec::new()));
        assert!(subnets_contain("garbage; 127.0.0.0/8", ip("127.0.0.5")));
        assert!(!subnets_contain("garbage", ip("127.0.0.5")));
        assert!(!subnets_contain("", ip("127.0.0.5")));
    }

    #[test]
    fn bearer_tokens() {
        assert_eq!(bearer_token("Bearer abc"), Some("abc"));
        assert_eq!(bearer_token("bearer  abc "), Some("abc"));
        assert_eq!(bearer_token("Basic YTpi"), None);
        assert_eq!(bearer_token("Bearer "), None);
        assert_eq!(bearer_token("Bearer"), None);
    }

    #[test]
    fn bans_after_max_failures() {
        let mut b = BanList::default();
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        let t = Instant::now();
        let ban = Duration::from_secs(60);
        assert!(!b.failed(ip, 3, ban, t));
        assert!(!b.failed(ip, 3, ban, t));
        b.succeeded(ip);
        assert!(!b.failed(ip, 3, ban, t));
        assert!(!b.failed(ip, 3, ban, t));
        assert!(b.failed(ip, 3, ban, t));
        assert!(b.is_banned(ip, t + Duration::from_secs(59)));
        assert!(!b.is_banned("10.0.0.2".parse().unwrap(), t));
        assert!(!b.is_banned(ip, t + Duration::from_secs(61)));
    }

    /// Bug hunt 2026-11-05, 37: failures further apart than the ban duration do not add up.
    #[test]
    fn sparse_failures_lapse() {
        let mut b = BanList::default();
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        let t = Instant::now();
        let ban = Duration::from_secs(3600);
        let hour = Duration::from_secs(3600);
        // one typo a day for a week: never banned
        for day in 0..7u32 {
            assert!(!b.failed(ip, 2, ban, t + day * 24 * hour), "day {day}");
        }
        // two within the window still ban
        let s = t + 8 * 24 * hour;
        assert!(!b.failed(ip, 2, ban, s));
        assert!(b.failed(ip, 2, ban, s + hour - Duration::from_secs(1)));
        // a short ban duration still remembers a failure for a minute
        let ip2: IpAddr = "10.0.0.2".parse().unwrap();
        assert!(!b.failed(ip2, 2, Duration::ZERO, t));
        assert!(b.failed(ip2, 2, Duration::ZERO, t + Duration::from_secs(59)));
    }

    /// Security review 2026-10-22: an IPv6 client moving within its /64 keeps its count and its
    /// ban; the next /64 and IPv4 neighbours are separate clients, and an IPv4-mapped address
    /// is its IPv4 address.
    #[test]
    fn an_ipv6_client_is_counted_and_banned_by_its_64() {
        let mut b = BanList::default();
        let t = Instant::now();
        let ban = Duration::from_secs(60);
        let addr = |s: &str| -> IpAddr { s.parse().unwrap() };
        assert!(!b.failed(addr("2001:db8:1:2::1"), 3, ban, t));
        assert!(!b.failed(addr("2001:db8:1:2:aaaa:bbbb:cccc:dddd"), 3, ban, t));
        assert!(b.failed(addr("2001:db8:1:2:ffff:ffff:ffff:ffff"), 3, ban, t));
        assert!(b.is_banned(addr("2001:db8:1:2::1234"), t));
        assert!(!b.is_banned(addr("2001:db8:1:3::1"), t));
        // a login from inside the /64 clears its count
        assert!(!b.failed(addr("2001:db8:1:3::1"), 3, ban, t));
        b.succeeded(addr("2001:db8:1:3::2"));
        assert!(!b.failed(addr("2001:db8:1:3::3"), 2, ban, t));
        // IPv4 stays per address; a mapped address counts as its IPv4 address
        assert!(!b.failed(addr("10.0.0.1"), 2, ban, t));
        assert!(b.failed(addr("::ffff:10.0.0.1"), 2, ban, t));
        assert!(b.is_banned(addr("10.0.0.1"), t));
        assert!(!b.is_banned(addr("10.0.0.2"), t));
    }
}

//! Write interest only while there is something to write (issue #9).
//!
//! mio on Windows emulates edge-triggered readiness. Every call on a socket that returns
//! `WouldBlock` re-arms the socket's whole registered interest, and a connected TCP socket is
//! nearly always writable. A connection registered `WRITABLE` whose handler reads to `WouldBlock`
//! at each event is therefore woken again at once, round after round, for as long as it waits
//! for data: one core at 100 % and hundreds of thousands of "I/O other" operations a second in
//! Task Manager (each round re-submits an AFD poll and makes a `recv`). Linux's and the BSDs'
//! edge-triggered pollers report writability once, so they never showed it.
//!
//! The connections that wait for the other side (HTTP trackers, web seeds, UPnP, proxy
//! handshakes, the SOCKS5 UDP associate) keep `WRITABLE` only while they connect or have bytes
//! waiting to go out, and are registered `READABLE` alone the rest of the time.

use std::io;

use mio::event::Source;
use mio::{Interest, Registry, Token};

/// Whether a socket is registered `WRITABLE` besides `READABLE`.
#[derive(Debug)]
pub(crate) struct WriteInterest(bool);

impl WriteInterest {
    /// A socket just registered `READABLE | WRITABLE`, as a connecting one must be: the connect
    /// completes with writability.
    pub fn connecting() -> WriteInterest {
        WriteInterest(true)
    }

    /// Registers `WRITABLE` too while `want`, `READABLE` alone otherwise; calls the poller only
    /// when that changes.
    pub fn set<S: Source + ?Sized>(
        &mut self,
        registry: &Registry,
        s: &mut S,
        token: Token,
        want: bool,
    ) -> io::Result<()> {
        if want != self.0 {
            registry.reregister(s, token, interest(want))?;
            self.0 = want;
        }
        Ok(())
    }
}

/// `READABLE`, with `WRITABLE` when `writable`.
pub(crate) fn interest(writable: bool) -> Interest {
    if writable { Interest::READABLE | Interest::WRITABLE } else { Interest::READABLE }
}

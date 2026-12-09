//! What a UDP receive loop does when `recv_from` fails (issue #19).
//!
//! mio re-arms a socket on Windows only when a read returns `WouldBlock`: a loop that stops at
//! any other error never hears from that socket again. Windows reports ICMP errors for earlier
//! datagrams this way (port unreachable as `WSAECONNRESET`, TTL expired in transit as
//! `WSAENETRESET`), so one such error left the UDP listen socket deaf: the DHT's replies went
//! unread, its nodes timed out and its node count fell to zero, and uTP stopped with it.
//! libtorrent's `udp_socket::read` reads past every error but would-block; so do we, up to
//! [`MAX_RECV_ERRORS`] in one wakeup, so that an error that repeats (a network that went down)
//! cannot spin the engine. Past that the caller reads the socket again on its next tick.

use std::io;

/// The most receive errors one wakeup reads past before it leaves the socket to the next tick.
pub(crate) const MAX_RECV_ERRORS: u32 = 64;

/// How a receive loop goes on after an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecvErr {
    /// Nothing more to read: stop; mio re-arms the socket.
    Drained,
    /// That read failed (an ICMP error, an interrupted call): read the next datagram.
    Skip,
    /// Too many errors in this wakeup: stop, and read the socket again on the next tick, since
    /// mio has not re-armed it.
    Retry,
}

/// Counts one wakeup's receive errors.
#[derive(Debug, Default)]
pub(crate) struct RecvErrors(u32);

impl RecvErrors {
    pub(crate) fn new() -> Self {
        Self(0)
    }

    pub(crate) fn on_error(&mut self, e: &io::Error) -> RecvErr {
        if e.kind() == io::ErrorKind::WouldBlock {
            return RecvErr::Drained;
        }
        self.0 += 1;
        if self.0 > MAX_RECV_ERRORS { RecvErr::Retry } else { RecvErr::Skip }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn would_block_ends_the_loop_and_other_errors_are_skipped_up_to_the_cap() {
        let mut errs = RecvErrors::new();
        let wb = io::Error::from(io::ErrorKind::WouldBlock);
        assert_eq!(errs.on_error(&wb), RecvErr::Drained);
        // whatever the kind: Windows' WSAENETRESET has none of its own
        let other = io::Error::other("TTL expired in transit");
        let reset = io::Error::from(io::ErrorKind::ConnectionReset);
        for i in 0..MAX_RECV_ERRORS {
            let e = if i % 2 == 0 { &other } else { &reset };
            assert_eq!(errs.on_error(e), RecvErr::Skip, "error {i}");
        }
        assert_eq!(errs.on_error(&other), RecvErr::Retry);
        // would-block still ends it after the cap
        assert_eq!(errs.on_error(&wb), RecvErr::Drained);
    }

    /// On Windows a datagram whose TTL runs out on the way makes the next `recv_from` fail
    /// (`WSAENETRESET`). The socket must still report the datagrams that follow, which needs a
    /// loop that reads past the error to `WouldBlock`. Skipped where the first hop sends no
    /// ICMP time-exceeded (or the system reports none, as Linux and macOS do not).
    #[test]
    fn a_socket_read_past_an_icmp_error_still_reports_later_datagrams() {
        use mio::net::UdpSocket;
        use mio::{Events, Interest, Poll, Token};
        use std::time::{Duration, Instant};

        let mut poll = Poll::new().unwrap();
        let mut events = Events::with_capacity(8);
        let mut sock = UdpSocket::bind("0.0.0.0:0".parse().unwrap()).unwrap();
        poll.registry().register(&mut sock, Token(1), Interest::READABLE).unwrap();
        let port = sock.local_addr().unwrap().port();
        let mut buf = [0u8; 64];

        // A loop like the engine's: read until would-block, past errors.
        let drain = |sock: &UdpSocket, buf: &mut [u8], got: &mut Vec<Vec<u8>>, errs: &mut Vec<io::Error>| {
            let mut count = RecvErrors::new();
            loop {
                match sock.recv_from(buf) {
                    Ok((n, _)) => got.push(buf[..n].to_vec()),
                    Err(e) => {
                        let what = count.on_error(&e);
                        if what != RecvErr::Skip {
                            break;
                        }
                        errs.push(e);
                    }
                }
            }
        };

        // TTL 1 to a public address: the first router answers "time exceeded".
        sock.set_ttl(1).unwrap();
        if sock.send_to(b"ttl", "1.1.1.1:9".parse().unwrap()).is_err() {
            eprintln!("skipped: no route out");
            return;
        }
        let (mut got, mut errs) = (Vec::new(), Vec::new());
        let end = Instant::now() + Duration::from_secs(3);
        while errs.is_empty() && Instant::now() < end {
            poll.poll(&mut events, Some(Duration::from_millis(200))).unwrap();
            drain(&sock, &mut buf, &mut got, &mut errs);
        }
        sock.set_ttl(64).unwrap();
        if errs.is_empty() {
            eprintln!("skipped: no ICMP error came back");
            return;
        }
        eprintln!("receive error after the TTL ran out: {:?} ({})", errs[0].kind(), errs[0]);

        // Later datagrams still wake the poll.
        let other = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        other.send_to(b"later", ("127.0.0.1", port)).unwrap();
        let end = Instant::now() + Duration::from_secs(3);
        while got.is_empty() && Instant::now() < end {
            poll.poll(&mut events, Some(Duration::from_millis(200))).unwrap();
            // read only on an event: a socket mio never re-armed stays silent here
            if events.iter().any(|ev| ev.token() == Token(1)) {
                drain(&sock, &mut buf, &mut got, &mut errs);
            }
        }
        assert_eq!(got, [b"later".to_vec()], "the socket reported nothing after the error");
    }
}

# Parser security review

Date: 2026-10-22. Scope: every parser of network or file input in `rookparcel-core` and
`rookparcel-nox` (PLAN.md "Road to 1.0", item 14). Method: a grep for `unwrap()`, `expect(`,
slicing, `as usize`, shifts, `panic!` and `unreachable!` in the parser files to seed the hunt,
then a read of each parser and of the engine code that acts on its output (bounds of piece
indices and offsets, allocation driven by length fields, repeated work per read, what a remote
side can make us store or send). Compared with libtorrent 2.0.11 where the code is a port.

Every parser below has a cargo-fuzz target in `fuzz/fuzz_targets` (26 targets since the ICMP
replies' was added on 2026-11-02, all in `.github/workflows/fuzz.yml`); the CI fuzzes each for 120 s per push and 30
minutes weekly. Panics on malformed input are the fuzzers' job, so the read concentrated on
limits and on logic the fuzzers cannot judge.

## Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Medium | `engine/tracker.rs` `http_resolved` | libtorrent's `ssrf_mitigation` (on by default, `Settings::ssrf_mitigation`) was ported for web seeds only. An HTTP tracker URL in a torrent or magnet, or a tracker's redirect, could make us send GET requests to any service on loopback (`http://127.0.0.1:8080/admin/...`). | As libtorrent `http_tracker_connection::on_filter`: when the path does not start with `/announce` (case-insensitive), loopback addresses are dropped; with none left the request fails with "banned by IP filter". Scrapes of loopback trackers (`/scrape`) are refused too, as in libtorrent. | `engine::tracker::tests::ssrf_mitigation_keeps_http_trackers_off_other_loopback_paths`; `engine::listen::session_tests::a_lost_internet_address_resets_the_votes_and_reannounces` now expects the refused scrape |
| Medium | `engine/v2.rs` `on_hash_request` | A v2 peer's 49-byte `hash request` can ask for 8192 hashes (256 KiB), and every valid request was answered. Reading is not throttled by the send buffer, so a peer that sends requests and never reads grows our send buffer without bound (memory exhaustion). libtorrent has the same behaviour. | `HASH_REPLY_SEND_BUFFER_LIMIT` (1 MiB): with that much queued for the peer, requests get a `hash reject` (no larger than the request) and the hashes are not computed. ut_metadata already had this kind of guard (`ut_metadata::SEND_BUFFER_LIMIT`, libtorrent's). Recorded in docs/PORTING.md "Deliberate divergences". | `engine::v2::tests::hash_requests_are_rejected_while_the_send_buffer_is_full` |
| Low | `proto/http.rs` `parse_response_limited` (HTTP trackers, UPnP) | The buffered parser runs again after every read; a server that never ends its header made each run scan the whole buffer (up to `MAX_RESPONSE`, 4 MiB): quadratic CPU on the engine thread for the request's lifetime. | A header longer than `http_parser::MAX_HEADER` (16 KiB, the incremental parser's cap that web seeds and `fetch` already use) fails the request. | `proto::http::tests::an_endless_header_is_refused` |
| Low (hardening) | `store.rs` `log_entry` (`resume.log`) | Offsets of a journal entry were added unchecked: a length near `u32::MAX` would wrap on a 32-bit target. Not reachable on 64-bit. | `checked_add` throughout; the replay stops at the entry. `resume.db` parsing and the journal replay are now the functions `parse_db` / `replay_log`, so the fuzzer reaches them without files. | `store::tests::crafted_journal_entries_end_the_replay` |
| Low | `proto/http.rs` `parse_response_limited` (HTTP trackers, UPnP; `net/fetch.rs`) | Closed from "Open" (2026-10-22). The buffered parser decoded the whole chunked body again after every read: a tracker trickling a chunked body cost O(n²) copying, up to 4 MiB a run, until `tracker_completion_timeout` (30 s). | `ResponseParser` keeps its place across reads as libtorrent's `http_parser` does: the head's end (searched from where the last search stopped), the decode offset, the current chunk's remaining bytes, the body decoded so far. Each read costs the bytes it added. The tracker and UPnP connections and `fetch` hold one per request; `parse_response` stays as the one-shot form. Header (16 KiB) and body limits unchanged. | `proto::http::tests::a_body_trickled_one_byte_at_a_time_decodes`, `proto::http::tests::the_work_per_read_is_bounded` (1 MiB in 1 KiB chunks read 100 bytes at a time: at most the response's size plus 4 bytes a read scanned, where re-decoding scanned about 5 GiB) |
| Low | `engine/v2.rs` `on_hash_request` | Closed from "Open" (2026-10-22). Our trees hold piece layers only, so a hash request near a file's root, or one with proof layers, costs about one SHA-256 per piece of the file, and a peer could repeat it without limit (libtorrent too). | A per-peer token bucket of hash-tree work (`HashWorkBudget` on `PeerConn`): each valid request's cost is estimated before computing (`hash_request_cost`, `2^h - 1` hashes per node `h` layers above the piece layer, answers and proofs); beyond the budget the peer gets a `hash reject`. Burst `P × log2(P)` hashes (`P` the padded piece count, at least 65,536), refill 65,536 a second. A libtorrent client fetching every piece layer from us costs about `P × (log2(P) - 9)`, inside the burst; caching interior layers was not chosen because it doubles the trees' memory. Recorded in docs/PORTING.md. | `engine::v2::tests::a_client_fetching_piece_layers_stays_within_the_hash_budget` (the hash picker against our tree, no time passing), `engine::v2::tests::repeated_root_level_hash_requests_are_rejected_beyond_the_budget` |
| Low | `nox/src/webui/auth.rs` `BanList` | Closed from "Open" (2026-10-22). Failed logins were counted and banned per address: an IPv6 client could step through its /64 for a fresh count with each address (qBittorrent behaves the same). | IPv6 clients are counted and banned by their /64, IPv4 clients (IPv4-mapped IPv6 included) by address; the list stays bounded at 10,000 entries. | `webui::auth::tests::an_ipv6_client_is_counted_and_banned_by_its_64` |

## New fuzz targets

- `udp_tracker`: BEP 15 replies (connect, announce with IPv4 and IPv6 peers, scrape, error)
  through `proto::tracker::udp_decode`, checking the decoded sizes against the input.
- `resume_data`: a fast-resume record through `ResumeData::decode` with an encode / decode round
  trip of whatever decodes, and the store's start-up read (`resume.db` parsed, `resume.log`
  replayed over it, every record decoded).
- `remote_wire` (2026-10-22): the remote protocol (`core::remote`): the input as one frame
  through every decoder (commands, alerts, the hello, and the typed values on their own:
  settings, add-torrent parameters, statuses, peers, trackers, files, errors, bitfields), then
  split into length-prefixed frames by `FrameReader`, each through them again. Whatever decodes
  must re-encode to bytes that decode and encode to the same bytes (bytes, not values: floats
  may be NaN). Reached through `fuzzing::remote_wire` (`remote::fuzz_wire`, behind the
  `fuzzing` feature).

## Reviewed and judged fine

| Parser | File | Limits and checks | Notes |
|---|---|---|---|
| bencode | `bencode/bdecode.rs` | depth 100, 2,000,000 tokens (libtorrent's defaults), buffers up to 512 MiB (token offsets are 29 bits), string headers at most 17 bytes, integers over 20 digits rejected, exact overflow checked on read | Faithful port of libtorrent's token array; no recursion while decoding. |
| .torrent / info dict, v1 and v2 file trees | `metainfo/torrent_info.rs`, `file_storage.rs`, `sanitize.rs` | `LoadLimits`: 10 MB buffer, 2^21 pieces, depth 100, 3,000,000 tokens; piece size ≤ 512 MiB (power of two ≥ 16 KiB for v2); file sizes bounded; v1 and v2 file lists of a hybrid must agree | Every path element goes through `sanitize_append_path_element`: separators, `.`/`..`, control and bidi characters dropped or replaced, Windows-invalid characters replaced, long names cut. Absolute paths cannot arise. Symlink targets are sanitized and the disk layer never creates symlinks. Windows device names (`CON`) are left as is: the disk layer uses `\\?\` paths, as libtorrent. |
| BEP 52 piece layers, merkle proofs, hash requests | `metainfo/merkle_tree.rs`, `engine/hash_picker.rs`, `engine/v2.rs` | `validate_hash_request`: file index, layer, index + count within the layer, count ≤ 8192, proof layers below the root; a per-peer budget of hash-tree work (new); `hashes` replies must match the request size exactly and prove out, or the peer is dropped | Block-hash requests are rejected (the trees keep piece layers only). |
| Magnet links | `metainfo/magnet.rs` | `so=` indices ≤ 10,000 (libtorrent's cap), `x.pe` / `dht` endpoints validated | |
| HTTP responses (trackers, UPnP) | `proto/http.rs` | header 16 KiB (new), body 4 MiB (`MAX_RESPONSE`), chunk sizes checked against the limit before adding, decoded incrementally (new), 5 redirects | |
| HTTP responses (web seeds, `fetch`) | `proto/http_parser.rs`, `net/fetch.rs` | header 16 KiB, chunk headers, `fetch` body 16 MiB by default and one deadline for the whole exchange, redirects included | |
| gzip / deflate | `util/gzip.rs`, `util/puff.rs` | output limit chosen by the caller (512 MiB for block lists); running out of input is an error | |
| HTTP tracker responses | `proto/tracker.rs` | integers clamped to `u32`, compact peers in whole entries only, dictionary peers need a valid IP and port 1-65535 | Peers then go through `add_peer` (IP filter, `max_peerlist_size`). |
| UDP tracker responses | `proto/tracker.rs` `udp_decode`, `engine/tracker.rs` | replies must match a transaction id we sent, come from the address we sent to, and be in the stage that expects them | |
| DHT | `dht/` | libtorrent's: 2000 torrents and 500 peers per torrent stored, 100 peers per reply, 20 samples, the DoS blocker (`dht_block_ratelimit`), token checks on `announce_peer`, names cut to 100 bytes | |
| Peer wire, extension handshake | `proto/peer_wire.rs`, `engine/wire.rs` | messages ≤ 512 KiB; HAVE / BITFIELD / DONT_HAVE checked against the piece count (a bitfield of another size disconnects); without metadata HAVE indices < 2^21; requests: piece < count, 0 < length ≤ 128 KiB, `start + length` within the piece, we have the piece, at most `max_allowed_in_request_queue` queued; PIECE only for a block we requested with the exact length; ALLOWED_FAST kept to 64; `reqq` caps our queue only downwards | |
| ut_metadata | `proto/ut_metadata.rs`, `engine/metadata.rs` | `max_metadata_size`, block index and size against the announced total, data only for pieces we asked that peer for, answers held back above 160 KiB queued (libtorrent's 10 blocks), at most 1024 held-back requests, then rejects | |
| ut_pex | `proto/ut_pex.rs`, `engine/pex.rs` | 500 KiB per message, 6 messages per minute, `max_pex_peers` (50) known per peer, local addresses only from local peers | |
| MSE / PE handshake | `proto/pe_handshake.rs`, `crypto/mse.rs` | pads ≤ 512 bytes, sync point searched in at most 512 + 20 bytes | |
| uTP | `utp/` | a port of libtorrent's packet handling; fuzzed with datagrams into every socket state | Read line by line on 2026-10-22: see "uTP" below. |
| LSD | `proto/lsd.rs`, `engine/lsd.rs` | our own cookie ignored, info-hashes we do not have ignored, none for private torrents | |
| UPnP | `proto/upnp.rs`, `proto/xml.rs`, `engine/upnp.rs` | replies from outside the local network ignored (`ignore_nonrouters`), 50 devices, 50 mappings, plain HTTP locations and control URLs only, responses 4 MiB | The XML scanner expands no entities and builds no tree. |
| NAT-PMP / PCP | `proto/natpmp.rs`, `engine/natpmp.rs` | replies only from the gateway's endpoint, exact sizes | |
| Proxies (SOCKS4/5, HTTP CONNECT) | `proto/proxy.rs` | HTTP CONNECT header 8 KiB, SOCKS5 address types and lengths checked, host names cut to 255 bytes | |
| Web seeds | `proto/web_peer.rs`, `engine/web_seed.rs` | the response range must equal the request; requests ≤ `urlseed_max_request_bytes`; SSRF mitigation (no query strings to local addresses, no redirects from global to local addresses) | |
| ipfilter.dat / P2P | `net/ip_filter.rs` | 512 MiB per list (after gunzip), invalid lines counted and skipped | |
| Resume data and the state store | `resume.rs`, `store.rs` | records bdecoded with the default limits; `resume.db` with a token limit of half its size; journal entries bounds-checked (now overflow-checked); pack records checked against the file length before reading | Local files: unfinished pieces are bounds-checked by the picker; `mapped_files` may hold absolute paths, as libtorrent allows (renames are the user's; a remote session's renames must be relative names inside the save folder and its resume-data adds are refused, `remote::dispatch`, bug hunt 2026-11-21 item 2). |
| Part files | `disk/part_file.rs` | slot indices bounded by the piece count; a slot named twice is ignored the second time | |
| nox HTTP server | `nox/src/webui/http.rs`, `server.rs` | head 16 KiB, 100 headers, body 100 MiB (64 KiB before login), 1000 multipart parts, 64 connections, 30 s idle and 120 s body timeouts | |
| nox WebSocket | `nox/src/webui/ws.rs` | frames and messages 64 KiB (checked before the payload is buffered), client frames must be masked, control frames unfragmented and ≤ 125 bytes, reserved bits and unknown opcodes refused | |
| nox login | `nox/src/webui/api.rs`, `auth.rs` | constant-time comparisons, PBKDF2 password hash, failure count and ban per IPv4 address or IPv6 /64 (new; 5 failures, 1 h by default), ban list bounded at 10,000 entries | |
| Remote protocol | `core/src/remote/` | frames ≤ 256 MiB (nox: its body limit + 1 MiB), decoded with a token limit, exhaustive decoders that fail on anything malformed; fuzzed (`remote_wire`, new) | Reachable only after login. |

## Open

As of 2026-10-22 (the chunked decode, the hash-request CPU, the login ban by prefix and the
remote protocol's fuzz target are closed above; uTP was read line by line, see "uTP" below,
whose own "Open" list holds what is left there):

- Fuzzing runs for short periods (120 s per target per push). The new targets have had one
  local 60 s run each on Windows (`fuzz.bat`): `udp_tracker` 6,609,867 runs, `resume_data`
  961,403 runs, `remote_wire` 413,530 runs (coverage 1,522 edges, from an empty corpus), no
  findings.
- The hash-work budget is per connection: a peer that reconnects starts with a full burst
  (`P × log2(P)` hashes: tens of milliseconds of one core for 10,000 pieces, several seconds
  at the 2^21-piece maximum, about what serving that torrent's piece layers once costs).
  Connection limits bound how often that can happen.

## uTP

Date: 2026-10-22. Scope: `crates/core/src/utp/` (`mod.rs`, `socket.rs`, `packet_buffer.rs`,
`timestamp_history.rs`, about 3,900 lines with the tests), read line by line against
libtorrent 2.0.11's `src/utp_stream.cpp`, `src/utp_socket_manager.cpp`,
`include/libtorrent/aux_/utp_stream.hpp`, `src/packet_buffer.cpp` and
`src/timestamp_history.cpp`, and the engine's use of the manager (`engine/mod.rs`
`utp_dispatch`, read only). Questions asked of each path: what a short or malformed datagram
does, what one unsolicited datagram makes us store or send, what a peer that is connected can
make us allocate or compute, and where 16- and 32-bit wrapping arithmetic can turn around.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Medium | `utp/socket.rs` receive buffer | Every in-order packet was kept as its own heap packet until the engine read it, and the receive window (1 MiB) counted payload bytes only. A peer sending 1-byte packets made a full window cost about 100 bytes of heap per byte, about 100 MiB per connection, whenever the engine was not reading (download rate limit, disk backlog). libtorrent pools its packets but has the same per-packet cost class. | Received bytes go into one byte ring (`VecDeque<u8>`), shrunk to 16 KiB once drained: the window bounds the memory. | `utp::tests::one_byte_packets_take_one_byte_each_in_the_receive_buffer` |
| Medium | `utp/socket.rs` detached sockets | Once nothing of ours is in flight every incoming packet restarts the retransmission timer. A peer that kept sending data without acknowledging our FIN kept a socket the engine had let go alive for ever, storing up to 1 MiB that nobody read. Such sockets count against the SYN-flood bound (`2 × connections_limit` sockets), so enough of them shut out incoming uTP, and they are not engine peers, so the engine's own limit does not see them. libtorrent behaves the same. | A detached socket acknowledges data and drops it (its receive buffer is freed at detach, out-of-order data is not held), and it is deleted 60 s after the upper layer let go (`DETACHED_LINGER`) whatever arrives. | `utp::tests::a_detached_socket_stores_nothing_and_goes_away_although_the_peer_keeps_sending` |
| Low | `utp/socket.rs` `incoming` | An empty data packet received out of order was queued for the reader once the gap closed, uncounted: unbounded while the engine was not reading. libtorrent drops empty payloads (`size <= 0`). | Empty payloads are dropped (with the byte ring there is nothing to queue). | as the first row |
| Low | `utp/socket.rs` `parse_sack` | A SYN carrying a selective ACK made the new socket (sequence number 0, acked 0) step `acked_seq_nr` through all 65,536 values: about 0.1-0.3 ms of CPU per spoofed SYN. libtorrent does the same. | The selective ACK of a packet that reaches a socket in state `None` (only the SYN that opens it) is not walked. | `utp::tests::a_selective_ack_on_a_syn_does_not_walk_the_sequence_space` (counts the steps) |
| Low | `utp/mod.rs` `incoming_packet` | A SYN whose extension chain was malformed returned early from the socket's parser before the socket connected, and the manager still handed that socket to the engine as an incoming connection in state `None` (it lived until the engine's handshake timeout). libtorrent does the same. | A SYN that does not leave its socket `Connected` leaves no socket. | `utp::tests::a_syn_with_a_broken_extension_chain_leaves_no_socket` |
| Low | `utp/mod.rs` `incoming_packet` | A SYN sent again (its SYN-ACK was lost; libutp clients resend SYNs) made a second socket and a second incoming connection: the first stayed half-open until the handshake timeout. libtorrent does the same. | A SYN from the address and with the connection id of a socket we accepted is answered by that socket: acknowledged again while nothing else came from the other end, ignored after. | `utp::tests::a_syn_sent_again_is_acknowledged_again_without_a_second_socket` |
| Low | `utp/mod.rs` demultiplexing | A packet not for the last socket was matched by scanning every socket: O(sockets) work per datagram for anyone who can send datagrams (up to `2 × connections_limit` sockets from SYNs, more with outgoing ones). libtorrent uses a multimap by connection id. | An index by receive id (`by_recv_id`), kept on insert and remove. | `utp::tests::sockets_are_found_by_id_after_their_slots_are_reused` |
| Low | `utp/socket.rs` `send_pkt` | Nothing bounded the sequence numbers in flight. A receiver advertising a huge window, with a congestion window grown by fast ACKs, could have us send past half the 16-bit space without an ACK: the wrapping comparisons (ACK validity, `packet_buffer`, loss detection) then turn around and the send buffer's slots collide. libtorrent has no bound either; real receivers advertise about 1 MiB. | At most 16,384 sequence numbers unacknowledged (`MAX_OUTSTANDING`; 9 MiB at the smallest MTU, 23 MiB at 1452 bytes). | `utp::tests::no_more_than_a_quarter_of_the_sequence_space_is_in_flight` |
| Low | `utp/mod.rs` SYN-flood bound | With a negative `connections_limit` (unlimited to the engine) the bound `2 × limit` was negative and every incoming SYN was refused. | A negative limit counts as 10,000 connections for the bound (20,000 sockets). | `utp::tests::an_unlimited_connections_limit_still_accepts_and_bounds_syns` (also checks the bound with a limit of 2) |
| Low | `utp/mod.rs` `incoming_packet`, `engine/mod.rs` `utp_dispatch` | Closed from "Open" (2026-10-23). The manager acknowledged a SYN (the deferred `ST_STATE` went out when the UDP socket was drained) before the engine decided; a connection the engine then refused (paused session, `enable_incoming_utp` off, IP filter, connection limit) got a FIN as well: two 20-byte datagrams for one SYN, where libtorrent's session refuses inside the manager's callback and sends one FIN carrying the ACK. | The manager asks an accept filter, with the source address, about each SYN that makes a new connection, before anything is sent (`incoming_packet_filtered`). The engine's filter (`Engine::utp_refusal`) runs libtorrent's `incoming_connection` checks in its order and counts connections accepted earlier in the same wakeup against the limit; a refused socket is closed at once, so its FIN (acknowledging the SYN, cancelling the deferred ACK) is the only answer, it is never handed to the engine, and it lingers only until the FIN is acknowledged or its resends run out. The `PeerBlocked` alerts (`UtpDisabled`, `IpFilter`) are raised after the read loop. `utp_dispatch` keeps the same checks as a second line. | `utp::tests::a_refused_syn_gets_one_fin_carrying_the_ack_and_no_connection`, `utp::tests::a_refused_syn_whose_fin_is_never_acknowledged_goes_away`, `utp::tests::an_accepted_syn_through_the_filter_is_answered_and_connects`; the `utp` fuzz target's flood stage refuses one of its two addresses |
| Low (hardening) | `utp/socket.rs` `do_ledbat`, `experienced_loss` | The LEDBAT gain was computed in 64 bits; with a target delay near 1 µs and a large gain factor (both settings) a delay of a few hundred milliseconds overflowed (a panic in a debug build, a wrapped window in release). The loss cut multiplied by `utp_loss_multiplier` likewise. Not reachable with libtorrent's defaults. | Both in 128 bits, the window bounded at 2 GiB (`MAX_CWND`). | `utp::tests::an_extreme_target_delay_and_gain_do_not_overflow_the_window_arithmetic` (panics on the old code) |

### Fuzzing

The `utp` target (`fuzz/fuzz_targets/utp.rs`) gained a stage: the input's datagrams go
unpatched, one by one and from two addresses, into a manager with `connections_limit` 2, which
must never hold more than 5 sockets and never send more datagrams than it received (the
amplification bound: its sockets have nothing of their own to send). The accepted connection of
the connected stage is detached halfway, so the rest of the datagrams reach a closing socket
nobody reads, and after the final detach and 100 s of ticks no socket may be left. One local
run on Windows (`fuzz.bat utp 120`, from an empty corpus): 488,360 runs, coverage 1,353 edges
(5,742 features, a 556-entry corpus), no findings.

### Reviewed and judged fine

| Area | Checks | Notes |
|---|---|---|
| Header | at least 20 bytes, version 1 (checked by the manager before any lookup), type below 5 | A DHT message never parses as version 1 (`d` is 0x64). |
| Extension chain | each extension's two-byte header and its length checked against the datagram before reading; unknown extensions skipped; `close_reason` read and dropped | A selective ACK is at most 255 bytes (2,040 bits); the walk stops at our next sequence number. |
| 16-bit arithmetic | `wrapping_*` throughout; `compare_less_wrap`; an ACK must lie between `acked_seq_nr − 3` and the last sequence number sent (the FIN's in `syn_sent` / `fin_sent`); data more than `max(16, capacity / 1100)` = 953 packets ahead of `ack_nr` is dropped; data after a received FIN is ignored | Out-of-order bytes count against the same 1 MiB window as in-order ones. |
| `packet_buffer` | indices masked by a power-of-two capacity; `at`, `remove`, `insert` take distances modulo 0x10000 (the earlier wrap fix); growth bounded by the reorder window (receive side) and now `MAX_OUTSTANDING` (send side) | A distance past 0xffff cannot reach `reserve` from either side any more. |
| Unexpected packets per state | a SYN on an open socket is ignored (counted invalid); in `syn_sent` only a packet acknowledging the SYN connects; a RESET needs the socket's address, its receive id and an ACK within what we sent; a RESET or other packet for an unknown connection is ignored, and no RESET is sent for one (libtorrent's `#error send reset` is not done there either) | Off-path injection needs the 16-bit connection id, the address and an in-window ACK: BEP 29's weakness, as in libtorrent. |
| Amplification | an unknown non-SYN gets nothing; a SYN gets one 20-byte `ST_STATE`; a FIN one `ST_STATE`; a socket in an error state answers nothing (the RESET branch is unreachable, as in libtorrent) | A SYN the engine refuses (limit, IP filter) gets one 20-byte FIN instead of the `ST_STATE` (since 2026-10-23, see Found and fixed), resent at most `utp_fin_resends` times if never acknowledged. |
| Timestamps and delay | `u32` wrapping differences; the other side's base delay shift compensates only for drops of 0 to 10 ms; the delay used is clamped to the RTT; `target_delay` at least 1 (no division by zero); LEDBAT runs only with bytes in flight; `packet_timeout` capped at 60 s, the shift bounded by `num_timeouts < 7` | `timestamp_history` is a faithful port; its counter saturates at 0xfffe. |
| MTU discovery | `u16` subtractions bounded below (the floor starts at 548 and every ceiling the manager remembers is a socket's MTU, at least its floor); a probe that hits `EMSGSIZE` is resent unprobed | A peer that drops probes on three connections lowers the starting ceiling for new ones (the largest of the last three failures; libtorrent's design). |
| SYN flood | more than `2 × connections_limit` sockets: SYNs are dropped (libtorrent's rule); a socket whose address was never confirmed fails on its first timeout; accepted sockets go to the engine, whose connection limit, IP filter and handshake timeout apply | |
| Integer ranges | window and in-flight counters are `i32` / `i64` with the window now bounded; `adv_wnd` is the peer's `u32` and only ever a minimum; RTT samples come from `Instant` differences | |
| Shutdown | detach sends the FIN once everything queued is out; the socket goes once the FIN is acknowledged, its resends or timeouts run out, or now the linger expires; the session's shutdown drops the manager (libtorrent drops the FINs too) | |

Deliberate deviations from libtorrent, beside those in docs/PORTING.md: the retransmission
timer restarts only on ACK progress (2026-10-19); the timers run from the session tick (up to
one tick late); and the fixes above (byte receive buffer, empty payloads dropped, detached
sockets drop data and linger 60 s, at most 16,384 sequence numbers in flight, no selective ACK
walk on a SYN, a SYN sent again answered by its socket, unconnected SYN sockets removed, the
socket index, the unlimited-connections bound, wide LEDBAT arithmetic).

### Open

- Spoofed SYNs make half-open connections that take engine peer slots until the handshake
  timeout (uTP has no SYN cookies; libtorrent is the same). An engine-side mitigation would
  count unconfirmed incoming uTP connections apart, or give them a shorter handshake timeout.
- `send_pkt` scans every unacknowledged sequence number for packets to resend on each send:
  O(packets in flight) per packet, now at most 16,384 (libtorrent the same). The ready list's
  duplicate check is O(sockets) per mark.
- The accepting side cannot send before the initiator's first packet after the SYN (the SYN
  advertises a zero window; libtorrent the same). BitTorrent's initiator speaks first.
- Not run against other implementations since these changes: the SYN-resend handling with
  libutp clients (µTorrent, Transmission), and `MAX_OUTSTANDING` is never reached against real
  receivers (about 1 MiB windows). The fuzz target has had one 120 s local run.

## Release 1.1.32 (since v1.1.17)

Date: 2026-11-02_220138_1793653298. Scope: every parser of network or file input, and every
handler of untrusted downloaded data, added or changed in `git diff v1.1.17..HEAD`: keep ping
low's probes (`net/probe.rs`, D49) and its use of the uTP delays (`engine/auto_limit.rs`,
`UtpManager::shared_delays`); the Windows self-update (`net/fetch.rs` streaming,
`frontend/update.rs`, `win32/updater.rs`, D45) and `update.txt` (D43, nox and GTK); RSS
conditional GET and gzip, Torznab and the shim's `search/*`, the qBittorrent import,
watched folders; the libtorrent 2.0.12-2.1.2 ports (NAT-PMP gateway and lease, merkle proofs
and the hash picker, torrent metadata, HTTP parsing, web seeds, UPnP, proxies, LSD, the DHT's
IP filter, resume data). Method as above; ports compared with libtorrent.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Low | `win32/src/updater.rs` `run_setup`, `frontend/src/update.rs` `download_setup` | The setup's SHA-256 was taken while it was written to `%TEMP%\Rookparcel-update`, and the file was run by path after the "install now?" box, which can stay open for any time. Another process of the user (or of another user with a shared `TEMP`) could swap it between the check and the start; for an all-users install the user would then approve the UAC prompt of whatever was swapped in. | `download_setup` returns `Setup { path, sha256 }`; `spawn_checked` opens the file with `FILE_SHARE_READ` only (`open_locked`: no one can write, rename or delete it), hashes it again and starts it while holding that handle; a changed file is refused. | `updater::tests::the_setup_runs_only_as_checked`, `update::tests::the_setup_downloads_and_is_checked` |
| Low | `frontend/src/update.rs` `download_setup` | The part file was opened with `File::create`, which writes through a hard link or symlink planted at `<name>.part` and truncates its target. | The old `.part` is removed, then the file is opened with `create_new`. | `update::tests::the_setup_downloads_and_is_checked` (a planted hard link keeps its target's bytes) |
| Low | `net/fetch.rs` `exchange` (`http_get_to`, streaming to a sink) | Bytes after `Content-Length` in the same read were written into the setup file; a `Content-Length` over `max_size` was refused only after the first read reached the sink; a close-framed body could pass the limit by one read (16 KiB). | A `Content-Length` over the limit is refused before anything reaches the sink; each read hands over at most what is left of the named length; the limit is checked before the sink is called. | `net::fetch::tests::a_streamed_body_stops_at_its_length_and_the_limit` |
| Low (hardening) | `net/fetch.rs` `http_get_inner`, `frontend/update.rs` | A redirect from https to plain http was refused only when cookies were sent: a redirect in the `update.txt` / `SHA256SUMS` / setup chain could drop to clear text, where both the checksum list and the setup can be substituted. Needs GitHub itself to redirect so. | `FetchOptions::no_downgrade` (off by default: RSS and add-by-URL unchanged), set by the update check and the setup download. | `net::fetch::tests::https_to_http_redirects` (extended) |
| Low (hardening) | `frontend/update.rs` `Version::parse` | A version of any length up to the 64 KiB body was accepted; it goes into message boxes, URLs and the setup's file name. | At most 64 bytes (`VERSION_MAX`). | `update::tests::versions_parse_and_print_as_written` |
| Low | `frontend/search/source.rs` `url_origin` (`worker.rs` `download_reach`: `/pa/search/add`, the shim's `search/downloadTorrent`, `torrents/add` with `rookparcel-search:` URLs) | SEC-26 bypass by a parser mismatch, older than v1.1.17 (the shim adds ways to reach it). `download_reach` split a result link with the frontend's own parser (host after the last `@`); the fetch connects by `parse_url_components` (libtorrent's: an `@` ends userinfo only after a `:`, and only the first). `http://[127.0.0.1]@idx.example.org/x` looked like the source's origin and got `Reach::User`, but the fetch went to 127.0.0.1:80: a blind GET to loopback or the LAN from an indexer's link once the user adds that result. | `url_origin` reads URLs with `parse_url_components` (host lowercased, trailing dot dropped, the scheme's default port), the parser the fetch connects by; `clean_url` (the fetch's escaping) touches none of `@ : [ ] / ?` and cuts at `#`, which also ends the authority there. | `search::worker::tests::the_proxy_rule` (extended; fails on the old code) |
| Low | `frontend/torrent_folders.rs` `read`, `find`, `place`, `move_copy` (watched folders in all three frontends) | `fs::read` loaded the whole file before `TorrentInfo::from_bytes` refused anything over 10 MB: any `*.torrent` landing in a watched folder (a downloads folder, a share) was read whole, again after every restart since a failed file stays (on Unix `/dev/zero` for ever). | `read_torrent_file`: refused when the open file is over `LoadLimits::max_buffer_size`, and at most the limit + 1 bytes read. | `torrent_folders::tests::an_oversized_torrent_file_is_refused_without_reading_it` |
| Low (hardening) | `frontend/import.rs` `QbtLimit::target` | A huge qBittorrent `qBt-ratioLimit` / `qBt-seedingTimeLimit` saturated to `u32::MAX`, which `SeedGoal::load_override` reads back with `get_i32`: the ratio read as missing (default goal), the time as 0 (off). Local files. | Clamped to `1..=i32::MAX`. | `import::tests::qbittorrent_share_limits` (NaN, inf, 1e300, `i64::MAX`, a round trip at `i32::MAX`) |
| Low (hardening) | `frontend/rss/mod.rs` `fetch_feed` | A feed's `ETag` / `Last-Modified` were stored in `rss.dat` and sent back on every refresh at any length up to the 16 KiB head, control characters included (CR/LF were already stripped by `fetch::request`). | `validator()`: trimmed; dropped (no conditional request) over 1 KiB (`MAX_VALIDATOR`) or with control characters. | `rss::tests::oversized_or_odd_validators_are_not_kept` |
| Low | `metainfo/torrent_info.rs` `resolve_duplicate_filenames_slow` | Older than v1.1.17, libtorrent the same: `n` files of one name tried about `n²/2` names (8,000 in a 192 KB info section: 29.8 s in a debug build), and names forged to one CRC32C were all compared with each other; on the engine thread (`got_metadata`, adding a torrent). | Entries keyed by (CRC32C, keyed SipHash of the lowercase name); each base and extension remembers its last counter. Results equal libtorrent's. | `metainfo::torrent_info::tests::duplicate_names_resolve_in_linear_work` (3,000 duplicates: N-1 tries; 3,000 names forged to one CRC32C: none) |
| Low (fuzz CI) | `resume.rs` `from_node` (`pieces`) | Since records are saved as file-version 2, version-1 `pieces` whose length is not `lt-num-pieces`, or an empty one, did not read back the same once saved: the `resume_data` target's round trip would fail within seconds. | Both versions decode to the shape a version-2 save gives back (whole bytes, cut to `lt-num-pieces`; no bits is `None`). | `resume::tests::every_pieces_field_reads_back_the_same_once_saved` |
| Low (hardening) | `net/probe.rs` `parse_icmp` (Linux, macOS) | An echo reply was taken from whichever host sent it. macOS hands every echo reply on the machine to each socket (our identifier is the process id), Linux checks only its own identifier, and our sequence numbers count up: a forged reply could become the "router" the search found (then pinged four times a second) or a round trip. | A reply counts only from the address pinged (RFC 1122 3.2.2.6). A forged time-exceeded answer cannot be told apart (any router may send one). Windows matches replies itself, unchanged. | `net::probe::tests::an_echo_reply_counts_only_from_the_address_pinged` |
| Low (hardening) | `net/probe.rs` `ip_header_len` | The IHL was used without checking the version or that it covers a header (0 to 16 bytes): a router's time-exceeded answer quoting something else (version 6, IHL 5) was read as quoting our echo. | Version 4 and at least 20 bytes, or `None`. | `net::probe::tests::ip_headers_are_checked_before_their_length_is_used` (fails on the old code) |
| Low (hardening) | `net/probe.rs` Linux `read_error` (`recvmsg` on the error queue) | The control-message walk added each `cmsg_len` unchecked (a length near `usize::MAX` overflowed: a panic in debug, a backwards slice in release), and the queued packet's sequence number was read from the 576-byte buffer whatever `recvmsg` returned (a short packet matched sequence 0). Kernel data, not remote. | The walk is now `parse_error_queue`, a safe function on byte slices (fuzzed, tested on every platform) with checked offsets; the packet is cut to the bytes received. The `unsafe` is left to `recvmsg` with its buffers. | `net::probe::tests::the_error_queue_is_read_within_its_bounds` |
| Low | `engine/v2.rs` `hash_request_cost` | The estimate summed proof siblings for layers `k+1..=P`, but `MerkleTree::get_hashes` sends `k..=P` (`k` the layers the `count` hashes imply): the first sibling was never counted, so a piece-layer request with `count = 2^k` and `proof_layers = k` was estimated at 0 but cost `2^k - 1` SHA-256 (8,191 for 8,192 hashes) and never drained the `HashWorkBudget`; bounded only by the 1 MiB send-buffer guard and the upload rate. Fixed after the review (the file was in another change set). | The loop runs over `k..=proof_layers` at height `height + i`, as `get_hashes` sends. A libtorrent client fetching every piece layer now measures `P × (log2(P) - 8)` (81,858 hashes for 16,384 pieces), still inside the `P × log2(P)` burst. | `engine::v2::tests::repeated_root_level_hash_requests_are_rejected_beyond_the_budget` (count 512, `proof_layers` 9 at the piece layer: 511; one node with `proof_layers` 1 now counts its own sibling), `a_client_fetching_piece_layers_stays_within_the_hash_budget` |

### New fuzz targets

- `icmp` (`fuzz/fuzz_targets/icmp.rs`, through `fuzzing::icmp` = `net::probe::fuzz_icmp`): the
  input as an echo socket's message through `parse_icmp` (with and without the IPv4 header,
  with and without an identifier, from the address pinged and another), as an error-queue entry
  through `parse_error_queue`, and through the checksum. A reply must come from the address
  pinged and carry our sequence number; a filled-in checksum must sum to zero. One local run on
  Windows (`fuzz.bat icmp 120`, empty corpus): 10,787,825 runs, coverage 219 edges, no findings.
- `web_seed` also resolves a `Location` against a referrer from the input (the referrer's query
  and fragment handling of 2.0.12+ was not reached with a fixed referrer): 248,509 runs in 60 s,
  no findings. `resume_data` ran 60 s after the `pieces` fix: no findings.

### Reviewed and judged fine

| Parser or area | File | Limits and checks | Notes |
|---|---|---|---|
| ICMP replies, Windows | `net/probe.rs` `IcmpPinger` | `IcmpSendEcho2Ex` / `Icmp6SendEcho2` synchronous; replies read only when the call returns a count above 0, from the buffer's start; the 256-byte buffer is asserted at compile time to hold the documented minimum (structure, 32-byte payload, 8 bytes, `IO_STATUS_BLOCK`); a longer reply fails the call; the structures' pointers are not followed | The system matches replies to its requests. |
| ICMP replies, Linux and macOS | `net/probe.rs` | 1,500-byte receive buffer; `parse_icmp` and the quoted header bounds-checked with `get`; the sequence number (and on macOS the identifier) must match; time-exceeded answers count in the expiring mode only from the router found; `poll` with the remaining time, so a flood of foreign messages ends at the 1 s timeout | Forging needs the sequence number (sequential) and, off the path, the identifier: a fake round trip only misleads the cap (below). |
| uTP delay signal | `utp/socket.rs`, `utp/mod.rs` `shared_delays`, `engine/auto_limit.rs` | delays from connected sockets only, clamped to the RTT where one is known; negative values count as 0; the lowest of at least three sockets that measured in the last 2 s; combined with the pings by the lower | See "Keep ping low and fake delays" below. |
| `update.txt` | `frontend/update.rs` `Manifest::parse`, `fetch` | 64 KiB; only `stable=` / `prerelease=`; SemVer core plus `[0-9A-Za-z-]` identifiers, now at most 64 bytes; only versions above the running one | The version can only name a release tag of the fixed repository. |
| `SHA256SUMS`, setup name | `update.rs` `expected_sha256`, `setup_name` | 64 KiB over HTTPS from `github.com/<repo>/releases/download/v<ver>/`; exact file-name match; a full 32-byte digest; the file name is a fixed pattern | No path or quoting characters can reach the name. |
| Setup download and start | `fetch.rs` `http_get_to`, `win32/updater.rs` | 64 MiB; 30 s to the head, then 30 s between reads (Cancel ends it at once); SEC-26 reach rules; 5 redirects; checked before the rename; `CreateProcess` with an absolute path and fixed arguments (`/S`, `/CURRENTUSER` or `/ALLUSERS`, `/UPDATE=<pid>`); no elevation by Rookparcel | Nothing from `update.txt` or the server reaches the command line. |
| nox and GTK update checks | `nox/src/update_check.rs`, `gtk/src/app.rs` | check only, no download; the Web UI writes the version as text and links `https://` URLs only | |
| RSS conditional GET, gzip | `frontend/rss/` | validators sent only while the items are in memory, cleared when the URL changes; a 304 counts only for a conditional request; gzip inflated under `max_size` (16 MiB) | |
| Torznab, shim `search/*` | `frontend/search/torznab.rs`, `nox/webui/search.rs` | through the RSS parser (5,000 items, 8 KiB fields); caps 2,000 categories; pattern 512 characters, 5 running and 32 kept jobs; `fileUrl` only a checked `magnet:` or the opaque `rookparcel-search:` URL; `.torrent` 16 MiB, then `LoadLimits`; query values percent-encoded | Authenticated. Fuzzed by `rss`. |
| qBittorrent import | `frontend/import.rs` | default bdecode limits; `pieces`, `verified`, `unfinished` dropped; `mapped_files` sanitized | Local files. |
| NAT-PMP / PCP | `proto/natpmp.rs`, `engine/natpmp.rs`, `engine/portmap.rs` | lease a local setting (0 is 3,600); the router's lifetime × 3/4 in `u64`; the gateway setting an IP literal of the interface's family | |
| Merkle proofs, hash picker | `metainfo/merkle.rs`, `merkle_tree.rs`, `engine/hash_picker.rs` | zero nodes refused; uncle count checked before `leaf_count << n` (the old spin fixed by the port); reply length `count + num_proof_hashes()`; `add_hashes` validates first | |
| Metadata, magnets | `metainfo/torrent_info.rs`, `sanitize.rs`, `magnet.rs` | depth 100 on v1 paths, symlink targets and v2 trees; `is_valid_tracker_url`; `parse_decimal` overflow-checked; `dht=` ports 1-65,534 | |
| HTTP, web seeds, proxies, UPnP | `proto/http_parser.rs`, `http.rs`, `web_peer.rs`, `engine/web_seed.rs`, `proxy.rs`, `upnp.rs` | strict status codes; redirect query and fragment sliced on ASCII; credentials dropped across origins (`same_origin`); SOCKS version exactly 5 | |
| DHT IP filter, LSD | `dht/`, `engine/lsd.rs` | the filter before the DoS blocker and bdecode, on nodes from replies, bootstrap and `add_node`; LSD resends bounded | Routers deliberately unfiltered (libtorrent). |
| Peer wire, v2 blocks | `engine/wire.rs`, `smart_ban.rs`, `engine/peer.rs` | `piece_size_for_req - start` reached only for blocks we requested; v2 blocks kept below the piece's size | Read only (another change set was open there). |

### Keep ping low and fake delays

A peer controls both of its delays: `recv_delay` comes from the timestamps it sends, and
`send_delay` from the timestamp differences it echoes. What it can do with them:

- **Claim no delay.** With pings, the lower of the pings' queue and the uTP peers' is used, and
  the uTP figure is the lowest among the sockets: one peer claiming zero, among three that
  measured, hides a direction's queue, and the caps do not cut. The cost is the user's: the line
  bloats as without the feature. libtorrent's LEDBAT has the same exposure per socket.
- **Claim a large delay.** It only raises that peer's own figure; the minimum ignores it while
  any other uTP socket measured, and with pings the lower of the two ignores it too. It moves
  the caps only when there are no pings (FreeBSD, OpenBSD, Linux outside `ping_group_range`,
  nothing answering) and the attacker holds every uTP socket that measured in the last two
  seconds, at least three. Then a direction we use at half its cap or more is cut every three
  seconds to its floor: 10 kB/s or 5% of the highest rate seen on this network, and it grows
  back 5% a second once they go. This is wider than libtorrent's exposure (a fake delay there
  slows only that socket) but bounded by the floor, needs the pings to be missing, and is off by
  default. Accepted; see Open.

A forged ICMP reply (now only from the address pinged) or time-exceeded answer can likewise
only show a lower round trip, with the same effect as a zero delay.

### Open

- **v2 file-tree path memory (libtorrent the same).** `FileStorage::paths` stores each directory
  path in full while the tree pays for each element once: a 180 KB info section can make 37.8 MB
  of paths (about 210×), about 2 GB at the 3 M token limit, more from a magnet's metadata
  (`max_metadata_size` 30 MiB; `from_info_section` does not check `max_buffer_size`).
  Proposed: a `LoadLimits` cap on the total unique directory-path bytes, a policy decision.
  **Fixed in 1.2.118:** the directory paths a file tree adds are charged against
  max(16 × the info section, 1 MiB) and the torrent is refused as `MetadataTooLarge` past it
  (`v2_directory_paths_are_bounded`; the figure is a choice, real torrents are far below it).
- **Self-update: the checksum and the setup share one origin.** A compromised GitHub account
  or release workflow defeats the check. Proposed: an offline Ed25519 key signing `SHA256SUMS`,
  its public key in the binary; or Authenticode with a pinned publisher (`WinVerifyTrust`).
- **Self-update: the setup's own elevated re-launch.** For all users the NSIS setup re-launches
  `$EXEPATH` with `runas`; the file in `%TEMP%` can be swapped in that gap, after Rookparcel's
  lock ended. With a shared `TEMP` (`TMP=C:\Temp`) another user can also pre-create
  `Rookparcel-update` and plant DLLs beside the setup. Proposed: download into
  `%LOCALAPPDATA%\Rookparcel\update` (or a fresh random folder whose owner is checked), or have
  the setup copy itself to an admin-only folder before elevating.
- **`ROOKPARCEL_UPDATE_URL` / `ROOKPARCEL_UPDATE_FILES` are live in release builds** and accept
  plain http. Whoever sets the user's environment already runs code as the user, but for an
  all-users install this chooses the next update's UAC prompt. Proposed: debug builds only, or
  https only.
- **`http_get_to` has no overall deadline**: a server trickling a byte every 29 s is ended only
  by Cancel (fine for the dialog; a future caller without one would need a minimum rate).
- **Search fetch threads outlive their jobs.** A stopped or deleted shim job, or a replaced
  native search, leaves its per-source fetches running until their 30 s timeout: an
  authenticated client looping `search/start` + `search/delete` gets unbounded concurrent
  threads (each up to 16 MiB from the user's own indexers). Proposed: a shared in-flight
  counter in `frontend/search/worker.rs`. **Fixed in 1.2.118:** a process-wide pool of 32
  fetch threads with a queue; a replaced or stopped search's queued fetches are never made
  (one in flight still runs to its timeout, its answer dropped).
- **A merged search result** keeps the link of the source with most seeders, and
  `fetch_download` does not check the fetched torrent's info-hash against the result's: one
  indexer can answer for another's hash (older than v1.1.17).
- **Fake uTP delays without pings** (above): counting distinct hosts (IPv4 address, IPv6 /64)
  instead of sockets for the three would stop a single host. **Fixed in 1.2.118** that way
  (`shared_delays_count_hosts_not_sockets`); the loopback tests and the bloated-line lab use
  several addresses now (the lab not rerun).
- **Fuzzing gaps:** no target reaches the merkle tree and hash picker (`MerkleTree::add_hashes`
  / `get_hashes` and `merkle_validate_and_insert_proofs` on a small tree built from the input,
  honest replies must verify, altered ones must not); `import.rs`'s `qbittorrent_goal` /
  `qbittorrent_flags` are private behind a file-based entry. The new runs are one short local
  run each. **Closed in 1.2.119:** a `hash_picker` target (no node the tree holds may differ
  from the true tree; an honest reply to a picked request must be valid) and an `import` target
  through the file-based entry (qBittorrent and µTorrent records in a scratch folder). It found
  one fault, not reachable today: see BACKLOG "Security and TLS".

## Release 1.2.77 (since v1.2.76)

Date: 2026-11-23_071655_1795414615. Scope: `git diff v1.2.76..HEAD -- crates`: settings and
the nox state file are written only when they change (`private_file::write_if_changed`,
`Prefs::save`, nox `Shared::save`). One read-only reviewer (a fresh agent given the areas, not
the change's reasoning), its findings checked at the cited lines here. Nothing high.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Medium | nox `Shared::save` | The first version skipped a save when the text equalled what this process had last written, without looking at the file: a `webui.json` deleted, replaced or widened to 0644 (`chmod -R`) while nox ran stayed so until a setting changed, where every add used to restore it at 0600. | nox compares with the file on disk too (`write_if_changed`), so a changed, deleted or wider file is written again at the next save. | `unchanged_state_file_not_written_again` (an edited and a deleted file are written again) |
| Low | `private_file::same_file_as` | `symlink_metadata` then a `read` that follows links: a file swapped for a link to a FIFO in between could hang the saving thread (needs write access to the user's own config folder). | Opened with `O_NOFOLLOW` and `O_NONBLOCK` on Unix, the metadata taken from that handle, at most `len + 1` bytes read. | `same_bytes_are_not_written_again` (a link with the same bytes is replaced by a file) |

### Reviewed and judged fine

- D70: the stamp is part of the compared text, so a new version or a confirmed reading writes;
  a held (Kept) stamp leaves the file alone as intended; `may_save` still refuses first; a
  damaged, UTF-16 or BOM file never compares equal. Hosted nox hands changes to the host.
- Nothing persisted is left out of the comparison (BTreeMaps, sorted lists); a failed read or a
  different length or mode falls back to the full write. Crash safety unchanged: a skipped
  write leaves a file already written through a flushed temporary file.

### Open

- Accepted: on Windows a skipped file keeps its ACL (a new file inherits the folder's); the
  secrets in it are sealed with DPAPI there.

## Release 1.2.76 (since v1.2.69)

Date: 2026-11-22_184404_1795369444. Scope: `git diff 13d405d0..HEAD -- crates` (1.2.71-1.2.75); the code up to
`13d405d0` (1.2.70) was read by the 2026-11-21 bug hunt ([BUGHUNT-2026-11-21.md](BUGHUNT-2026-11-21.md)),
so this read covered its fixes and the storage hold (D79) and Recheck changes. One read-only
reviewer (a fresh agent given the areas, not the fixes' reasoning), its findings checked at the
cited lines here. Nothing critical or high.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Medium | `engine/peer_list.rs` `erase_candidate`, `Peers::add`, `Peers::incoming` | 1.2.71 kept every banned entry in the list (so no eviction lifted a ban), counted towards `max_peerlist_size` (3000). A swarm member with many addresses (one IPv6 /64 is enough) that sends one bad block from each gets each banned; once banned and connected entries fill the list, every tracker, DHT and PEX peer and every incoming connection is refused until the torrent stops. About 3000 × 16 KiB of upload. | `banned_ips` already holds the ban, so an unconnected entry whose IP is in it is the first a full list gives up (`evict_ip_banned`; libtorrent erases a banned peer that failed). A peer banned as ourselves (`ban`) has no IP entry and stays. PORTING row updated. | `bans_cover_the_ip_and_survive_a_full_list`, `incoming_peers_keep_to_the_cap` (reworked: the banned entry goes first, its IP stays banned) |
| Low | `run_program.rs` `RE_PARSE_LINE` | The guard is a list; programs not on it that run a string as code passed with a code inside that string: `script -qc "cmd %N" /dev/null`, `expect -c`, `forfiles /c "cmd /c ..."`, `wmic process call create`, `vim -c "!..."`, `emacs --eval`, `gdb -ex`, `dc -e`. Only a user's own Run Program line reaches this. | Those programs (and `vi`, `nvim`, `gvim`, `lldb`) take no code anywhere in their line. | `wrappers_and_interpreters_that_run_a_string_get_no_codes` (nine more lines) |
| Low (not security) | `engine/mod.rs` `user_recheck`, `set_flags` | A requested check holds its torrent outside the queue (`rechecks`) until `on_checked`; a check ended by a Stop, or a Recheck of a magnet without metadata, left the entry, and the torrent ran past the queue limits at its next start. | A pause removes the entry; a torrent without metadata gets none. | `a_held_torrent_starts_when_its_path_is_back` (Recheck, then Stop) |

### Reviewed and judged fine

- Piece layers against the file roots (`parse_piece_layers`, `set_piece_layers`, `build_trees`,
  `distrust_pieces`): lengths checked before `chunks_exact`, all or nothing, as libtorrent's
  `merkle_root_scratch` with `merkle_pad`. Remote adds and renames (`is_relative_name`: both
  separators, `..`, drive and UNC roots, `:`, names Windows trims to nothing); the Web UI's
  `valid_new_path` now splits on `\` too.
- RSS and fetch reach follow the server that answered (`peer_addr`), so rebinding the feed's
  name does not help; names the proxy resolves are not looked up. Feed-edit races and the
  episode undo are bounded.
- Web UI auth: the failure counts before PBKDF2, the ban check is under the lock, the hash
  outside it; the retry loops end; a live session skips the API key safely; `peers_answer`
  answers 404 instead of panicking.
- Storage hold: guarded arithmetic, one probe thread at a time (a hung probe only delays the
  next). `recheck_now` drops its lock before engine calls. Picker end-game, tracker cookies and
  `late_announce`, UPnP `release_slot`, `store.rs` `write_log`, Win32 `posted.rs` (an id, not a
  pointer, in `lParam`). MSRV 1.85 holds (no let-chains).
- `banned_ips` is not capped: each entry costs a ban for bad data, about 16 KiB of upload for
  some 50 bytes kept, and the set goes with the torrent's list.

### Open

- Run Program stays a list: a program not on it that runs a string as code still passes, and a
  code that fills a whole argument can start with `-` and act as an option (older than this
  range). Handing the values over as environment variables would remove the guessing.
- Not read: the test files beyond their intent; the GTK and Win32 UI changes other than
  `posted.rs`; `app.js`, `secure_transport.rs`, `ip_filter.rs`, `web_seed.rs`, `mock.rs`,
  `pref_pages.rs`, `rss/episode.rs`, `rss/feed.rs`; the `merkle_*` helpers' bodies.

## Release 1.2.102 (since v1.2.96)

Date: 2026-12-03_141201_1796303521. Scope: `git diff v1.2.96..main -- crates` (1.2.97-1.2.102):
icon packs (`frontend::icon_pack`, the capped decoder `decode_png_limited`, the three GUIs'
loaders), the engine's write interest (issue #9: `engine::interest`, web seeds, trackers, UPnP,
proxies), the listen port move (`listen.rs`), the Web UI's Files column order and "[uTP]" mark,
`ui.files_order`. One read-only reviewer, its finding checked against the code here. Nothing
critical, high or medium.

- **Low, fixed in 1.2.115** (a size folder is taken only when its name is the number written
  plainly; `a_pack_is_indexed_and_its_images_fall_back` has `024/` and `+24/`). Was:
  `Pack::open` takes a size folder by `parse::<u32>()`, so
  `016` or `+16` counts as 16, and is checked (`real_dir`, the file and byte caps) under its own
  name, while `make` reads `<kind>/16/` rebuilt from the number, a folder never checked: a pack
  with `016/` and a `16` link or junction is read through the link, against "no links followed".
  Only files the user can read, at most 1 MiB each, decoded as PNGs of at most 256 px and shown
  locally; aliases also let a kind folder hold 2,000 size folders instead of 256. Fix: take a
  size folder only when `px.to_string()` equals its name (or keep its path).
- **Judged fine:** the decoder (signature, `checked_add` chunk lengths, IHDR first and once,
  sides against the cap before allocating, `checked_mul` sizes, the zlib check, inflate capped
  at the declared rows, filters, palette and `tRNS` bounds; fuzzed and mutation-tested); the
  pack id (`[a-z0-9-]`, 40 characters) and file names (known ids only), links refused, reads
  capped, `pack.ini` 4 KiB; `ui.icon_pack` only from local settings (remote windows keep the
  local value); every timeout of the waiting connections runs from the tick, so a silent server
  still times out, and a failed re-register closes the connection; the port move recurses at
  most once and only with no port configured; the Web UI's stored order is sanitised and peer
  text set with `textContent`; `ui.files_order` capped at 64 entries below 64.
- **Not checked:** mio's AFD flags for a peer closing an associate registered `READABLE` alone
  (from memory of mio, not its source); Win32 menu bitmaps on a pack switch (a display matter).

## Release 1.2.96 (since v1.2.81)

Date: 2026-12-02_073759_1796193479. Scope: `git diff v1.2.81..HEAD -- crates .github/workflows/geoip-mirror.yml`
(1.2.82-1.2.95): peer countries (`frontend::geoip`: the download from DB-IP and its GitHub
mirror, `parse_csv`, the packed cache), the mirror workflow, the check point of an interrupted
check (`resume.rs` `read_check_point`, `disk` `continue_check`), remote protocol 22's
`PostPieceHave` / `PieceHave`, the Web UI's and the qBittorrent API's new fields, palette PNGs
for the flags, the uTP window. One read-only reviewer, its findings checked against the code
here. Nothing critical or high.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Medium | `.github/workflows/geoip-mirror.yml` | `GH_TOKEN` (`contents: write`) was set for the whole job, so the cargo build of the checker, every dependency's build script and proc macro, could read it, and `actions/checkout` kept it in `.git/config`. A compromised crate or a moved action tag could have pushed to branches or replaced any release's files, on a daily schedule nobody starts. | Two jobs: `fetch` (`contents: read`, `persist-credentials: false`) downloads, builds and checks and passes the files as an artifact; `publish` (`contents: write`) runs only `gh` on them, its checkout sparse and without credentials. | the workflow's next run |
| Low | `utp/socket.rs` `RECEIVE_WINDOW` | D85's 4 MiB window applied from the SYN: a peer that opened sockets (about 400 at the default `connections_limit` 200) and sent data past a hole pinned 4 MiB in each before any BitTorrent handshake, about 1.6 GB (400 MB with libtorrent's 1 MiB). | A socket starts at `INITIAL_RECEIVE_WINDOW` (1 MiB) and gets `RECEIVE_WINDOW` once the application has read `RECEIVE_WINDOW_AFTER` (1 MiB) from it in order. | `utp::tests::the_receive_window_grows_once_the_application_reads` |

### Reviewed and judged fine

- The GeoIP addresses are constants (no setting moves them), with `no_downgrade`; answers are
  capped at 32 MiB, inflating to 256 MiB, at most `MAX_RANGES` per family, on a worker thread.
  `parse_csv` refuses out-of-order and overlapping lines and a list with more bad lines than
  ranges; `CountryTable::from_bytes` checks exact lengths, increasing starts and country bytes.
  The cache goes through `private_file::write`; a `.part` is removed after a failure or when the
  feature was turned off meanwhile. The mirror is unsigned but serves only country labels, read
  through the same checks.
- The workflow interpolates only values it makes itself (`date`, file names); a bad DB-IP file
  is mirrored only after `geoip_check` reads it whole with at least 100,000 ranges.
- `read_check_point` needs both bitfields at `num_pieces` (more than 0), keeps only passed pieces
  that were hashed, refuses negative sizes and drops the record on anything malformed; `fits()`
  is checked before any index. Trusting a file's size and time is no wider than trusting resume
  `pieces`; Recheck clears it.
- Protocol 22: `PieceHave` uses the frame limits and `Bitfield` decoding, is smaller than
  `PostPieceInfo` and needs the authenticated remote. `file_piece_range` clamps to the bitfield,
  so a short one cannot reach `Bitfield::get`'s assert.
- Web UI: country names, codes, flag positions and the attribution go through `textContent` and
  attributes; the preference goes through the authenticated, CSRF-checked path; the public flag
  PNGs are embedded. `decode_png` sees only embedded assets.
- Side notes, not changed: 256 MiB of inflation is generous for a 30 MB list, but only the two
  TLS sources can send it; the third-party actions are pinned by tag, as in the other workflows,
  and now run without a token that can write.

## Release 1.2.69 (since v1.2.67)

Date: 2026-11-17_211440_1794946480. Scope: `git diff v1.2.67..HEAD -- crates` (1.2.68): the Trackers and Peers tab
sort in the shared model (`Detail::set_sort_of` / `toggle_sort_of`, in-place sorting of each
peer and tracker update with engine positions, `row_keys` / `rows_of_keys`, the two
preferences) and its wiring in Win32, GTK and the Mac (`RPTableSource::select` re-reading a
stale selection). One read-only reviewer, its findings checked against the code here. Nothing
critical, high or medium; the comparators are total orders (ties end at the unique engine
position), so the sort cannot panic on an inconsistent order.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Low | `frontend/detail.rs` `sort_peers` / `sort_trackers` | The comparators built `peer_flags` and `tracker_status` strings at every comparison and compared whole client names, which a peer sets at any length (extension handshake `v`): thousands of peers with long names made each one-second update cost O(n log n · len) plus allocations on the GUI thread. | The Client, Flags and Status texts are made once per row per update, client names and statuses cut to 128 bytes at a character (`capped`); the cells still show the whole text. | `the_trackers_and_peers_tabs_sort_by_their_columns` (a 10,000-byte client, a cut inside a character, flags, statuses) |
| Low | `gtk/app.rs` `sorted_list_keys` | GTK noted a sorted tab's selection only while that tab was shown, so an update for a hidden sorted tab moved its selection to other rows (visual only; nothing acts on it). | Noted whether shown or not, as Win32 and the Mac do. | (GTK, checked by reading) |

### Reviewed and judged fine

- `sort_rows` rebuilds the positions whenever their count differs from the list's, so a
  direct write to `peers` or `trackers` cannot index out of bounds; every writer uses the
  setters; out-of-range columns from the ini or a header are no sort.
- No `RefCell` re-entrancy panic (`with_app`, `with_core`, `peek` try to borrow); GTK's header
  signal settles; the Mac's `select` cannot loop and only re-fires a hook when the kept ids
  were stale. No let-chains (MSRV 1.85), no new `unwrap` outside tests.

## Release 1.2.67 (since v1.2.65)

Date: 2026-11-17_184916_1794937756. Scope: `git diff v1.2.65..HEAD -- crates` (1.2.66): the GTK and macOS Files
tab sort (header clicks mapped onto `Detail::toggle_file_sort`, the Mac outline's
`outlineView:sortDescriptorsDidChange:` and `sort_click` hook, `RPTableSource::set_sort` /
`reload_select`, selection keeping by `file_marks` / node, the stored `ui.files_sort`) and
`Core::set_file_sort` / `toggle_file_sort`. One read-only reviewer, its findings checked
against the code here. Nothing critical, high or medium; nothing a peer, tracker, `.torrent`
or remote daemon sends reaches a panic, an unbounded loop or an allocation beyond the
torrent's own file count.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Low | `frontend/detail.rs` `set_file_done` | Sorted by Done or %, every progress alert whose byte counts changed counted as a new order (`file_order`), so all three GUIs reloaded every row and set the selection back each second, O(files) work with a large torrent even when nothing moved. | The order is compared before and after the re-sort (`FileTree::node_order`, or the plain list's rows) and counted only when it differs. | `the_files_tab_sorts_by_its_columns` (progress that moves no row, in the list and the tree) |

### Reviewed and judged fine

- The stored column is range-checked twice (`file_sort_from_pref`, `set_file_sort`); GTK's
  `show_sort` and the Mac's `set_sort` look columns up with bounds; the Files headers do not
  move, and the Mac finds columns by key.
- Marks only map to rows of the current model: a rebuilt tree (`tree_gen`), a list/tree
  switch and, on the Mac, another torrent drop them; GTK bounds rows by `n_items` after the
  refresh, the Mac reselects after `reloadData`.
- GTK's header signal settles (`files_header_changed` returns nothing when the header equals
  the model, `show_sort` returns early when unchanged); the Mac's `sorting` flag keeps
  `setSortDescriptors` from re-entering the click hook; no `RefCell` is borrowed mutably on
  either path while a shared borrow is held. No new `unsafe` blocks; no let-chains (MSRV 1.85).

### Open

- A header click that arrives while the app state is borrowed (a nested main loop) is
  dropped and the header keeps the toolkit's own arrow until the next click; cosmetic, and
  the model cannot be read then to put it back.

## Release 1.2.65 (since v1.2.63)

Date: 2026-11-17_144407_1794923047. Scope: `git diff v1.2.63..HEAD -- crates` (1.2.64): `Engine::resume_download` and
`TrackerEntry::announce_soon` (a finished torrent whose file is turned on), the Files tab sort
(`FileTree::sort_nodes`, `Detail` sort, `file_marks` / `file_rows_of`, the `ui.files_sort`
preference) and the Win32 header click, selection keeping and unfocused selection colours
(D78). One read-only reviewer given the areas, its findings checked against the code here. A
throwaway check of `natural_cmp` (400 strings with digits, leading zeros, `İ`, U+0307, the
Kelvin sign, ß/ẞ, Σ/ς/σ; every triple) found no antisymmetry or transitivity violation, so the
sorts cannot panic on an inconsistent order. Nothing critical, high or medium; nothing a peer,
tracker or `.torrent` sends reaches the new paths (only `SetFilePriority`, from the user or an
authenticated remote or Web API client).

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Low | `engine/tracker.rs` `announce_soon` / `announced` | A tracker that gave no `min interval` (every UDP tracker, many HTTP ones) had no floor: turning a file off and on in a finished torrent announced to every working tracker once per toggle. | libtorrent's defaults: an HTTP reply without `min interval` counts as 30 s, every UDP reply as 60 s, so `announce_soon` waits at least that long after the last announce. | `announce_soon_keeps_the_min_interval_and_the_backoff` (the HTTP and UDP defaults) |
| Low | `engine/mod.rs` `resume_download`, `peer_list.rs` | Forgetting every peer's last connection also dropped the growing delay of peers that keep failing, so each toggle retried them all. | Only peers without a failure forget it (`forget_last_connected_of_sound`); leaving upload mode still forgets all, as in libtorrent. | `the_reconnect_delay_runs_from_the_close` |
| Low | `frontend/detail.rs` `FileMarks` (Win32 selection keeping) | Tree marks are node ids. A file list that rebuilds the tree (a rename) with a sort on could put the kept selection on other files, which a following priority change would then take. | Marks carry the tree's generation (`tree_gen`, counted at each build); marks of an earlier tree name nothing, so the selection is dropped rather than moved. | `the_files_tab_sorts_by_its_columns` (a rename) |
| Info | `frontend/detail.rs` Pieces column and its sort | `last_piece - first_piece` underflowed for a file entry with `first_piece > last_piece`, which only a remote daemon could send (wrapping in release, a panic in debug). | `saturating_sub` in the cell and both comparators. | the same test (an inverted range sorted in both views) |

### Reviewed and judged fine

- `announce_soon` never moves an announce later, keeps a failing tracker's backoff and leaves
  busy, never-started, paused and stopped torrents' trackers alone.
- DHT and LSD: the private, paused and disabled checks are in the consumers, so asking them
  again cannot leak a private torrent's info-hash; `connect_peers_for` checks active, checking,
  error and the connection limits.
- `file_sort_from_pref` rejects malformed, overflowing and out-of-range values; the header
  click's column is clamped, and header drag-and-drop keeps original column indices.
- The comparators are total orders (ties broken by index, `fraction_cmp` cross-multiplies in
  u128); `sort_nodes(None)` restores the torrent's order exactly.
- Selection keeping uses rows of the current model only (below the item count), outside the
  app borrow; the unfocused colour mix cannot overflow; High Contrast keeps the user's colours.

### Open

- `resume_download` connects at once even when the auto-manager is about to queue the torrent
  (download slots full); those connections are closed when it is paused.
- While sorted by Done or %, each progress alert re-sorts (tens of ms at 100,000 files) and
  may set a large partial selection back row by row.
- BACKLOG "Security review 1.2.65".

## Release 1.2.63 (since v1.2.57)

Date: 2026-11-16_213625_1794861385. Scope: `git diff v1.2.57..HEAD` (1.2.58-1.2.62) without the
translations and window layouts: D71 (UI Lock page), D72 download order, D73 Copy Magnet Link
and Export .torrent (`frontend::export`, nox's export routes), D74 excluded names
(`frontend::patterns`, `exclude`), D75 the block list from an https address and CIDR lines
(`frontend::ip_filter_list`, `net/ip_filter.rs`, nox's `/pa/prefs/ipfilter*`), D76 tags
(`frontend::tags`, nox's `/pa/tags*` and the shim's tag calls, the qBittorrent import), D77
`.!ut` / `.!qB` names (`disk/mod.rs`, the probe, renames, delete, export, the importers), remote
protocol 20. Method as above: three read-only reviewers (the daemon and Web UI, the engine and
shared code, the desktop programs), every finding reproduced or checked here; the daemon probed
live on loopback (403, 405, Origin and Host checks on every new endpoint); the `ip_filter` fuzz
target run 90 s (982,822 runs, CIDR lines reached, no artifacts). Nothing critical or high.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Medium | `disk/mod.rs` probe, `set_names`, `rename_file`, `export_file` (D77) | Reproduced. A torrent holding both `x` and `x.!ut` (option on), `x` and `X.!UT` (Windows), or `x` and `x.!qB` (option off, the default) made two of its files resolve to one path: one file's data overwrote or replaced the other's. Within the torrent's own files; a recheck recovered it. | A per-storage collision index (`Clash`, paths case-folded on every platform, built only when a path of the torrent ends like a suffixed or export name) forbids a suffix whose path is another file or directory of the torrent (`NO_UT`, `NO_QB`); the probe, `set_names`, `rename_file` and the export's temporary name (`export_temp`) never take another file's path. | `disk::names_tests`: `a_file_never_takes_another_files_name_with_the_suffix`, `a_restart_never_gives_two_files_one_name`, `the_probe_never_takes_another_files_name`, `an_export_never_takes_another_files_name`, `a_user_rename_never_takes_another_files_name`, `paths_are_compared_as_the_file_systems_do`, and the randomised `files_named_like_suffixed_ones_never_share_a_path` |
| Low | `disk/mod.rs` `delete_files` (D77) | Reproduced. Remove and Delete Data deleted a same-named `.!ut` / `.!qB` file the torrent never wrote (another client's partial in the save folder). | A file under a suffixed name is deleted only with evidence it is this torrent's (`OURS`: written by this or the running storage, a piece passed a check, pieces or blocks the engine has, `Storage::note_data`); otherwise kept, and a Logger line says so. | `deleting_keeps_suffixed_files_not_known_to_be_ours`, `our_own_partial_files_are_deleted_with_the_data` |
| Low | nox tag endpoints and the shim's tag calls | Names × torrents work under the State lock: an 80 KB `tags=a,a,...` against 2,000 torrents held it 11.7 s (debug build). | Names normalised, sorted, deduplicated and capped at 1024 once per request, before the lock (`tag_names`); `put_tags` and `delete_tags` do one pass. | `many_tag_names_cost_what_their_distinct_names_do` |
| Low | nox `prefs::model` (`GET /pa/prefs`) | The block-list address and the tracker-list address were sent whole, credentials included, to every session; hosted, the host's addresses. | Sent as `ip_filter_list::redact` gives them, empty when hosted; the shown form sent back counts as no change and keeps the stored value (`keep_addresses`). | `the_list_addresses_are_sent_without_their_credentials` |
| Low | nox adds; `frontend::patterns` | Excluded-names matching and a second `.torrent` parse ran under the State lock, the matcher O(pattern × name) in the worst case. | Computed before the lock from the parsed torrent; a bit-parallel matcher with the old one's results (checked exhaustively against it for short inputs). | `the_same_answers_as_backtracking`, `a_hostile_list_against_hostile_names_stays_fast` |
| Info | nox `Alert::TorrentFile` | Exported `.torrent` replies (and those of the `.torrent` folders and waiting magnets) stayed in the reply cache. | Cached only while an export waits, dropped when the last is done. | `torrent_files_are_cached_only_for_a_waiting_export` |
| Low | `frontend::ip_filter_list`, Win32 Preferences (D75) | Update Now with another address, then Cancel, deleted the kept copy of the old list and left the filter empty without a word; a new address whose fetch failed lost the old copy after a restart. | The old copy stays until the new address's list is saved; a copy is loaded only for its own address, else a Logger line; Win32's Update Now on unapplied fields is a trial (`try_config`, `ipfilter-url.dat.try`) that changes nothing until applied. | `a_new_address_keeps_the_old_copy_until_its_own_list_is_saved`, `a_trial_changes_nothing_until_its_fields_are_applied`, Win32 `update_now_then_cancel_leaves_the_ip_filter_as_it_was` |
| Low | Win32 `popup` (D69) | Context menus, the new Tags group's among them, whose picks are carried out where the menu returns rather than through `on_command`, could open while locked (a posted `WM_CONTEXTMENU`). | No popup opens, and no pick counts, while locked, except the tray's (`popup_always`). | `no_context_menu_opens_while_locked` |
| Low | GTK actions (D69; open since the 1.2.54 review) | Window and application actions were invocable over the session D-Bus (`org.gtk.Actions`) while locked: Copy Magnet Link, export, tags, start and remove. | Every action is made by `action` / `stateful_action`, whose first handler refuses all but Quit and Lock while locked. Checked live on the Xubuntu VM with `gdbus`, with a negative control. | `actions_are_refused_while_locked` |
| Low (hardening) | `net/fetch.rs` `FetchError` | A server's HTTP reason phrase (up to the 16 KiB head) and redirect hosts reached status lines and the Logger unfiltered (terminal escapes, bidi overrides). | `util::string::remote_text`: cut to 100 characters (URLs 300), control and format (bidi, zero-width) characters dropped. | `a_reason_phrase_is_shown_short_and_clean`, `remote_text_is_cut_and_has_no_controls` |
| Info | `ip_filter_list::redact`; `torrent_folders::file_name`; Mac `Tag(i)` / `Label(i)` | `redact` showed part of a password typed with `?` or `/`; export file names missed Windows device names with superscript digits (`COM¹`) and `CONIN$` / `CONOUT$` (core's sanitiser already covered them); the Mac resolved a menu item's index against the live tag or label list at click time. | `redact` takes everything to the last `@` as user info when it may be; `is_device_name`; the Mac's items name the lists the menu was built from (`built_tag`, `built_label`). The tracker list's error for a bad redirect target is redacted too. | `a_password_with_odd_characters_is_never_shown`, `torrent_folders` tests, core `device_names_with_superscript_digits_and_console_names`, Mac `the_items_name_what_the_menu_was_built_from` |

### Reviewed and judged fine

- **New endpoints:** `/pa/tags*`, `/pa/torrents/*-tag*`, `/pa/torrents/export`, `/pa/prefs/ipfilter*` and
  the shim's tag and export calls are behind the login, CSRF, Host and POST-only rules (probed
  live); the block-list address needs the current password and a hosted Web UI refuses it.
- **Export:** `Content-Disposition` (`http::attachment`) has an ASCII `filename` without `"`, `\`
  and `%` and an RFC 8187 `filename*`, cut at 255 bytes; the folder export's names go through
  `file_name` and `create_new`; `app.js` builds no HTML from torrent names (no `innerHTML`).
- **Tags:** `tags::normalize` (no comma or control character, 128 bytes, 1024 known) on every
  path: both APIs, the GUIs, the import, the stored keys read back.
- **Block-list fetch:** https only, no downgrade on redirects, no redirect from a public address
  to a local one (SEC-26's reach rule), 32 MiB fetched, 256 MiB inflated (bounded while inflating), 120 s; written to a
  `.part` then renamed; CIDR parsing with checked shifts and bounds.
- **D77 and the importers:** the qBittorrent importer sanitises mapped paths after stripping
  `.!qB`; renames never replace (`rename_no_replace`).
- **D72:** the first and last pieces' arithmetic stays within the torrent's pieces.
- **Remote protocol 20:** the new `FileCompleted` alert and setting decode exhaustively; fuzzed by
  `remote_wire`.
- **UI lock (D71):** the lock keys stay out of the hosted Web UI both ways; turning the lock off
  or changing the PIN checks the PIN.

### Open

- A block list is trusted whole: one blocking everything is accepted, and with a new address no
  rules are in force until its first fetch lands.
- No Mark-of-the-Web or quarantine on downloads, and no question before Open of an unfinished or
  executable file (unchanged by this range; with "Append .!ut" on, an unfinished file has an
  extension no shell runs).
- The tracker list (D66) still deletes its kept copy on an address change.
- Magnet file lists are still matched against the exclusions under nox's State lock (with the
  fast matcher).
- Context menus inside the RSS and Add dialogs are not lock-gated (those dialogs are hidden while
  locked).
- A tracker's `failure reason` text is not cleaned like the fetcher's reason phrases.
- A user rename giving two files the same name is allowed, as in libtorrent;
  `rename_no_replace` on file systems without hard links is check-then-rename; a µTorrent or
  qBittorrent partial adopted but never verified is now kept on Remove and Delete Data.
- No fuzz target covers `ip_filter_list::parse_list`, `patterns`, `exclude`, `tags` or `import.rs`.
- BACKLOG "Security review 1.2.63".

## Release 1.2.57 (since v1.2.54)

Date: 2026-11-15_174308_1794760988. Scope: `git diff v1.2.54..HEAD` without the translations, the fixtures and the
docs: D70 (`frontend::prefs` reading and copies, `frontend::guard`, `settings::store` keeping
lines, the engine's hold and `NetworkStatus::Held`, the remote `hold_transfers`, nox's
`read_state`, `migrate_keys` and confirmation, the GUIs' start check), nox's network rule keys and
proxy line. Method as above, code read by a subagent, every finding checked here; the fixes have
tests and two end-to-end runs of the real nox.

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| High | Win32 `apply_options_from`, GTK `apply_options`, `Core::apply_options` | OK lifted the hold before the settings just entered reached the engine: `hold_transfers(false)` went first, so listen sockets, the DHT and magnets' peers could start without the proxy until `ApplySettings` came. | The hold is lifted only by `confirm_settings`, after `apply_options` (settings and IP filter sent first); nox already had that order. | the end-to-end run: the new port listens before "held torrents run again" |
| Medium | `core::fetch` callers (RSS, `.torrent` links, tracker list, update check, search) | The frontends' own fetches ignored the hold and went out directly while the proxy could not be trusted: a private tracker's RSS URL carries its passkey. | `fetch::set_held`: every `http_get` fails at once while held; `StartCheck::hold_fetches` at start, `guard::confirm` lets them go. | |
| Medium | nox `commit_settings`, `app/setPreferences`, the limit endpoints, the legacy `preferences` object; the Setup Guide; GTK's tracker list update | Anything that committed a preference confirmed: a remote window's scheduler, a VPN port-forward helper posting `listen_port`, a limit change, the Setup Guide (no proxy page) lifted the hold and dropped the unreadable lines. | Only the Preferences dialog (OK, Apply) and the Web UI's Preferences page (`commit_request`) confirm; a remote window's OK reaches nox's own `prefs::confirm` (`Request::HoldTransfers`). nox's `store` keeps a line it cannot read unless the commit changed that row. | `only_the_preferences_page_confirms_the_settings`; the end-to-end run |
| Medium | `prefs::read`, `setup_guide::should_show` | A file with no settings counted as a first start: zeroes or another encoding after a crash, an empty file beside saved torrents, a link to a missing file. The engine started on defaults, unheld. `private_file::write` did not sync before the rename. | Text without a setting is `Damaged` (copy, held); no settings beside a library with torrents is `NoSettings` (held, no guide); a dangling link is `Unreadable`; `sync_all` before the rename. | `no_settings_beside_saved_torrents_hold_the_transfers`, `a_file_that_cannot_be_read_as_it_is_says_so` |
| Low | `guard::prune` | Pruned any `<name>.*.bak`, the user's own copies too. | Only a version-shaped middle part (a digit first). | `backups_keep_the_newest_three_and_stay_in_the_folder` |
| Low | `prefs::read` | Every load of a damaged file made a new `.damaged-` copy, also the loads that never save (remote windows' language). | An identical earlier copy is reused. | `a_file_that_cannot_be_read_as_it_is_says_so` |
| Low | nox `store` | Dropped the `lt.net.*` keys, so a downgrade to 1.2.54 lost the network rule. | Written beside the new keys (not in a hosted host's file). | `old_network_keys_are_migrated_and_kept_for_older_versions`, `a_network_rule_survives_a_restart` |
| Low | `guard::on_start_for` | A damaged file never held, even when a bad byte cut a proxy key or no copy could be kept. | Held when the damage touches a key or a proxy, network rule or listen line, and always without a copy. | `damage_near_the_proxy_holds_the_transfers` |
| Low | `Prefs::save` | A run whose file was unreadable dropped the confirmed settings silently. | `save` is an error then, and the callers' "could not save" line says so. | `a_file_that_cannot_be_read_as_it_is_says_so` |
| Low | nox `read_state` | No retry: a scanner holding `webui.json` a moment stopped the start. | Five tries, 100 ms apart, as `Prefs` does. | |
| Info | `guard::on_start_for` | A hand-made stamp's every field was logged, raw (terminal escapes on nox's console). | Only the five known fields are compared; control characters become `?`. | `a_stamp_is_compared_by_its_known_fields_only` |

### Reviewed and judged fine

- **Copies' paths:** the `.bak` name keeps only `[A-Za-z0-9.-]` of the version from the file; the
  `.damaged-` name is built from the file's own name and the seconds; both go through
  `private_file::write` (0600, `O_NOFOLLOW` temporary file, rename); `prune` does not follow links.
- **Secrets:** `check.guard` has no user name or password; `LogSettingUnreadable` cannot print one
  (the secret rows are text rows, which always parse); nox's proxy line prints host and port.
- **The engine's hold:** set before the first listen socket and the first restored torrent; while
  held nothing is bound or listens (no DHT, LSD, uTP, port mapping), trackers' sockets close,
  direct connections fail, `is_running` stops force-start and resume; settings, network and
  pause-setting changes keep it; the local scheduler never lifts it.
- **Authentication:** the remote `hold_transfers` needs the authenticated upgrade like every
  remote command; protocol 19 shuts out older clients.
- **Robustness:** the read retry is bounded; no `unwrap` or slicing on file data.

### Open

- A GUI-hosted Web UI cannot confirm (its changes reach the host as a journal); the host window's
  Preferences confirm. BACKLOG "Settings guard".
- The `.bak` and `.damaged-` copies keep old secrets (same permissions as the settings file).
- The search helper process and Keep ping low's probes are not stopped by the hold; a held
  start's scrapes resolve tracker names through the system DNS before their bound connections fail.

## Release 1.2.54 (since v1.2.46)

Date: 2026-11-14_163756_1794670676. Scope: `git diff v1.2.46..HEAD` without the translations
and window layouts: the UI lock (D69: `core::crypto::password`, moved from nox's `webui::auth`;
`frontend::ui_lock`; the three GUIs' prompts, menus and the forwarding of `--reset-lock` and of
torrents between instances; the Web UI host's filter of the lock keys), the JSON `\u` check of
the Web UI and the search helper, the web seed URL of a v2-only single file, the LSD interval
floor and the GTK quit signals. Method as above, code read only; the releases between v1.1.32
and v1.2.46 have no section here (the 2026-11-05 bug hunt and the 1.2.44 bug review read their code for bugs).

### Found and fixed

| Severity | Where | Problem | Fix | Test |
|---|---|---|---|---|
| Low (hardening) | `frontend/ui_lock.rs` `submit`, `win32/app.rs` `on_command` | Set PIN never asked for the current PIN, so it replaced an existing one; on Windows only the greyed menu item stood in the way, and any process on the desktop could post its `WM_COMMAND` while the windows were unlocked and set a new PIN. The Mac already refused it (`pin_command`); GTK greys the action. The lock is privacy, not security (the hash is in `rookparcel.ini`), so this changes no claim. | `submit` treats Set with a PIN as needing the current PIN, which its form has no box for: "Wrong PIN.", counted by the guard. `on_command` opens Set, Change and Remove only in the state their menu items are enabled in, as on the Mac. | `ui_lock::tests::the_forms_do_what_their_ok_does` (Set over a PIN fails, the old PIN still verifies) |
| Low (regression, not security) | `proto/web_peer.rs` `serves_one_file`, `WebPeer::new`, `engine/web_seed.rs` | 1.2.52's rule (a file and its tail pad are one file) applied to v1 and hybrid torrents too: a `files` list of one file and a BEP 47 pad (libtorrent never makes one; other tools or a crafted torrent can) became a single file, its seed was asked for the directory URL itself, and a bad piece banned the seed at once. | The rule holds only for v2-only torrents (`ti.v1()` passed in). | `proto::web_peer::tests::a_tail_pad_is_a_second_file_only_with_v1_metadata` (with the 1.2.52 rule: "unknown path /web_seed") |

### Reviewed and judged fine

- **`crypto::password`:** a byte-for-byte move (100,000 PBKDF2 rounds, a 16-byte OS-random
  salt, a 32-byte hash, constant-time compare); `parse` refuses 0 rounds, odd hex and hashes over
  64 bytes; every nox caller unchanged.
- **`ui_lock`:** 4 to 6 ASCII digits checked before hashing; a hash that does not parse is no
  PIN; the wrong-PIN guard lives as long as the app (closing the prompt does not reset it, a
  restart does, as documented); masked boxes in all three GUIs; logs only say a PIN was removed.
  The unsealed hash allows an offline search of 10^6 PINs, which the wiki's warning covers.
- **Web UI:** the hosted Web UI starts without the lock keys and `sync_web` / `on_web_changes`
  filter them both ways; nox writes only fixed keys, `torrent.<hash>.*` and
  `webui.category.<name>` (control characters refused), so no route reads or writes
  `ui.lock_pin` or `ui.locked`; the remote protocol carries engine calls only.
- **Forwarding:** Win32 `copydata_reset` checks `dwData`, the size and the pointer and only
  asks; torrents arriving while locked are held, posted commands refused; GTK and the Mac ask
  first as well.
- **JSON `\u`:** four ASCII hex digits checked before `from_str_radix`; byte indexing, no slicing
  on non-ASCII input; nox refuses lone surrogates, the helper maps them to U+FFFD.
- **Web seeds, LSD, GTK signals:** v2-only requests end at the file's end; paths go through
  `escape_file_path`; `interval.max(1)` before the multiply; the GTK handlers stay installed and
  `quit_app` returns early while closing.

### Open

- **GTK window actions while locked:** closed in 1.2.63 (see "Release 1.2.63": confirmed over
  the session bus, every action now passes a lock gate).
- **The search helper's surrogates:** a high surrogate followed by an escape that is not a low
  one drops the second escape (older than v1.2.46; one character lost).

## Release 1.3.2 (since v1.3.0)

Date: 2026-12-10_083813_1796888293. Scope: `git diff v1.3.0..HEAD -- crates`: `net::udp_recv`
and the UDP read loops of the listen socket, the UDP trackers, LSD, UPnP and NAT-PMP; the
Seeding Time column and its 34 translated titles. Read here line by line.

- **Judged fine:** a receive error now skips one read instead of ending the loop; nothing is
  parsed from a failed read. A sender cannot spin the engine with errors: at most 64 per wakeup
  are read past, then the socket waits for the next tick (`tick_interval`). The UDP tracker
  loop had no such cap before, so a lasting error could have held the engine there. Nothing
  new is sent.
- **The Seeding Time column:** its cell is a number of seconds the engine counted, formatted
  by `fmt::duration`; nothing from a peer or tracker reaches it. The Web UI writes the cell as
  text as for every column, and its title comes from the translation tables (checked by the
  tables' tests).

## Release 1.3.0 (since v1.2.147)

Date: 2026-12-09_223645_1796852205. Scope: `git diff v1.2.147..HEAD -- crates` (82 files): the
Peers tab's Port and Peer dl. columns, the Trackers tab's DHT, LSD and PeX rows, the Mac
window's system look, the Tags buttons' repaint, and tests. The engine, the remote protocol
and the Web UI read here line by line; the GUIs' column and window changes skimmed.

- **Judged fine:** a peer's download estimate (`HaveRate`) keeps at most 32 announcements per
  connection, only for a HAVE of a piece the peer did not have and only after the
  connection's first 5 s; the piece index is checked against the torrent before it is used
  and the size comes from our metadata, so a peer can only inflate its own displayed rate,
  which is capped at `u32::MAX`. The DHT's and LSD's sets of announced torrents are pruned to
  the running ones once they pass twice that number plus 64. The new remote fields
  (`remote_dl_rate`, `TrackerList::sources`) decode through the existing readers, inside a
  frame's size limit; a client and server of other protocols refuse each other as before. The Web UI writes the peer's `address:port`
  with `textContent` (`setTextIf`), and the qBittorrent API's source rows carry numbers and a
  fixed message only.
- **The update check's kept lines (D98, added the same day):** a `stable-<program>-below-<floor>=`
  line is read only for the program that set its platform, its floor is at most four numbers
  (anything else skips the line), and its value passes the same `Version::parse` as `stable=`;
  the release offered is still only a version shown and a GitHub URL built from it, and
  Windows' setup download keeps its `SHA256SUMS` check. Nothing new is sent: the Mac's version
  is compared on the machine, not in the request. `update.txt` itself still comes from the
  project's Pages over HTTPS.

## Release 1.2.147 (since v1.2.146)

Date: 2026-12-06_103137_1796549497. Scope: `git diff v1.2.146..HEAD -- crates`: `open_listen_socket`'s tries when no
port is configured, the failure alert's address, and tests. Read here line by line.

- **Judged fine:** the random ports come from the dynamic range (49152-65535) and only when no
  port is configured and TCP refused one; a configured port is tried as before. The tries are
  capped (`max_retry_port_bind`, at most 3, doubled plus one: 7) and each is one bind of each
  protocol, so a refusing system costs at most 14 binds per endpoint. Nothing from outside
  picks the port. The failure alert names the port refused last for an unconfigured port; a
  configured one is named as before, which the status bar's "port in use" text reads.

## Release 1.2.146 (since v1.2.145)

Date: 2026-12-05_232113_1796509273. Scope: `git diff v1.2.145..HEAD -- crates`: Why Suspicious?'s file list and the
Files tab marks (`fake_hold::review_files`, `file_mark`, `file_tip`, `fake_check::shown`), shown
in a Win32 TaskDialog's expanded part, a GTK window, an NSAlert accessory view and the Web UI,
plus the marks and tooltips in each Files tab. One read-only reviewer given the areas, each
finding checked against the code here; then a 31-file torrent of crafted names on all four.
Nothing critical, high or medium; no injection.

- **Low, fixed in 1.2.146:** a long name lost its end, so `Film.mp4` + 200 spaces + `.exe`, or a
  program under deep folders, showed as a film in the review and the list (the check still
  held it). Runs of spaces are one now, and a long name loses its middle, never its end.
- **Low, fixed in 1.2.146:** U+2028/U+2029 (not control characters to `char::is_control`, kept by
  the engine's path filter) started a line of their own in Pango and AppKit: a flagged file could
  show an unmarked second line, or a forged "…and N more". Every format character
  (`util::string::is_format`) is written out now, as the hidden ones were.
- **Low, fixed in 1.2.146:** a name starting with ⚠ looked flagged in the review. ⚠ is written
  out there and in the tooltips; the Files tab's name cell still shows the real name (BACKLOG).
- **Low, fixed in 1.2.146:** the review on Windows (no scroll bar) grew to 832 px with 20 long
  paths, its buttons below a laptop screen; paths are cut at 72 characters (547 px).
- **Info, fixed in 1.2.146:** the Web UI sent the joined reasons with every flagged row of each
  Files refresh (100,000 flagged files: megabytes); each text goes once now (`fake_why`).
- **Info, open (BACKLOG):** a flagged file set to Don't Download loses its ⚠ in the hosted Web UI
  while skipped and on the desktop after a restart (the reasons are worked out from the files
  as they are).
- **Judged fine:** plain text everywhere (`textContent`/`title`, GTK `set_text` and
  `set_tooltip_text`, `NSTextView setString`, no TaskDialog hyperlinks); `copy_to` keeps to
  `cchTextMax` and ends with NUL; marks go by the torrent's file index in every view (pad files,
  tree rows); `binary_search` over sorted finding files; the stripped top folder is only one that
  heads every path; the file list is the engine's shared list, kept only while a torrent is held
  or marked; 10,000 flagged files take 0.6 ms for the review and 2.6 ms for every row's mark
  (`ten_thousand_flagged_files_stay_quick`).

## Release 1.2.145 (since v1.2.141)

Date: 2026-12-05_212341_1796502221. Scope: `git diff v1.2.141..HEAD -- crates` (1.2.142-1.2.144):
D93, the fake download check (`fake_check.rs`'s rules over untrusted file names and sizes,
`fake_hold.rs`'s hold and its marks in the preferences, the Why Suspicious? endpoints, the hosted
Web UI's relay of `torrent.<hash>.fake`, the dialogs in every GUI). One read-only reviewer with a
release-build benchmark; each finding checked against the code here. Nothing critical or high.

- **Medium, fixed in 1.2.145:** the check was quadratic in the number of program files (each
  looked for among the disguised ones), and the Web UI's torrent-info marked flagged files the
  same way: a crafted torrent of 100,000 `a<n>.mp4.exe` files took 6.0 s per check in a release
  build, run twice per add on a GUI's thread or under nox's lock. Masks by index now: 82 ms at
  100,000 files (`a_huge_file_list_is_quick` covers disguised programs too).
- **Low, fixed in 1.2.145:** a v2-only magnet's mark, kept under its v2 hash, was not found after
  a restart once its metadata had brought a v1 hash (`key_hex` prefers v1): a held torrent came
  back without upload mode or its mark. A read-back mark is now also looked for under the v2 hash
  and kept under the new key (`a_v2_magnets_mark_is_found_under_its_v1_hash_after_a_restart`).
- **Low, fixed in 1.2.145:** course words beside a claim of a film (`New Film 2025 1080p
  Lessons` holding only a program) only warned; a `.jar` was excused under any folder named
  `bdmv`; a book named as a film could excuse scripts in code folders. Now held, `BDMV/JAR/`
  only, and the code-folder exemption needs a name that claims no video.
- **Low, fixed in 1.2.145:** on Windows two presses of Enter released a held torrent (the review's
  default was its first button, the question's Yes). The review defaults to Keep on hold and the
  question to No (`dialogs::confirm_risk`); GTK's question defaults to Cancel, and on the Mac
  Return no longer answers Download Anyway.
- **Low, fixed in 1.2.145:** a browser's `torrent.<hash>.fake` value for a torrent the Windows
  host already marks stayed in the host's preferences until its next change. The host writes its
  marks back after any such change (`Checks::rewrite`).
- **Info, open (BACKLOG):** read-back marks whose torrent is gone are never dropped, and such a
  stale mark makes a later add of the same torrent skip the check; a waiting magnet with its
  metadata runs about a second after a restart before its upload mode comes back; the hosted Web
  UI's General tab runs the check on each refresh of a selected torrent; the review's shortened
  name (80 characters) can hide a trailing `.exe` (the reason still says "program").
- **Judged fine:** slicing, overflow and empty lists in the rules; no markup or format strings
  from names in GTK, Win32 (no hyperlinks, `SS_NOPREFIX`), AppKit or the page (`textContent`);
  direction and control characters shown as `[U+XXXX]`; both endpoints behind the session check,
  the POST behind `X-Requested-With`, hashes looked up, choices from a fixed list and re-checked
  against the torrent's state; `adopt` takes only `hold`/`warn`/`wait` for keys it does not
  know; the hold (upload mode, stopped, outside the queue, re-paused on any resume) against
  Start, Force Start, Start All, Recheck, the scheduler and Run Program.
- **Not checked by the reviewer:** the qBittorrent shim endpoint by endpoint, the Cocoa Add
  window, a remote window's local marks against a server's torrents, size caps on `.torrent`
  files from RSS or the watched folder.

## Release 1.2.141 (since v1.2.137)

Date: 2026-12-05_114945_1796467785. Scope: `git diff v1.2.137..main -- crates` (1.2.138-1.2.139): D92, Pre-allocate
all files (`disk/allocate.rs`, `file_pool.rs`'s create paths, the check's and the priority
barrier's `make_all_allocated`, the `rp-allocated` record and Delete Data, the box on every
page, remote protocol 24). One read-only reviewer; each finding checked against the code here.
Nothing critical, high or medium.

- **Low, fixed in 1.2.140:** the record of pre-allocated files outlived a move that kept a file
  it found at the new path (`DontReplace`) or a reset save path, so Delete Data after a restart
  deleted that file (another client's `x.!ut` or `x.!qB`) as the torrent's own, which D77 had
  kept. The move now reports the files it did not bring (`Completion::Moved::foreign`) and the
  torrent forgets them (swarm test `a_file_kept_by_a_move_is_not_deleted_as_preallocated`, which
  fails without the fix on ext4).
- **Low, fixed in 1.2.140:** files a check or a priority change made were not recorded when a
  pause or stop overtook it (the answer came for a storage no longer current), so a full-size
  `.!ut` stayed behind after Delete Data. They are recorded whenever the torrent is there
  (engine test `preallocated_files_are_recorded_behind_a_stop_and_held_in_upload_mode`). Still
  open: an answer that comes during shutdown is not read (BACKLOG).
- **Low, fixed in 1.2.141** (found here while checking the fixes): a magnet waiting for its
  Add Torrent dialog is in upload mode, yet its check pre-allocated its files in the folder it
  was added with; a folder changed in the dialog (`ResetSavePath`) left them there, full size.
  A storage in upload mode now reserves nothing (`Storage::upload_mode`); the first write does.
- **Low, open (BACKLOG):** a failed reservation removes the files that call made; a second
  torrent with the same paths running at once (cross-seeding into one folder) may already have
  opened one of them.
- **Info, fixed in 1.2.140:** `rp-allocated` indices beyond the torrent's files are dropped
  when it is restored; the GTK remote window leaves the box to the engine's system, as Win32's
  does (a FreeBSD window to a Linux engine could not set it).
- **Info, open (BACKLOG):** folders made before a refused file system's answer stay; files
  reserved by a first write are not recorded; stacked file systems (overlayfs, mergerfs) and
  ZFS on Linux are not told apart; a Linux or Mac remote window to a Windows engine can tick a
  box that does nothing there.
- **Judged fine:** the `statfs` and `fstore_t` layouts and constants against libc 0.2.191 for
  glibc, musl and Apple, `fstatfs$INODE64` on Intel Macs only, the variadic `fcntl`; errno and
  EINTR; `create_new` never truncates or follows a link; rollback touches only files made in
  the same call; same-torrent races (checks and the barrier run alone); hostile `rp-allocated`
  (range-checked, suffixed names of the torrent's own paths only); protocol 23 and 24 refuse
  each other cleanly; strict booleans in the Web UI, refused where unsupported.
- **Not checked by the reviewer:** Linux and macOS at run time (Windows takes only the
  "cannot" branch); the Win32 dialog and the Mac tour. The fixes were run here on Windows and
  on the Xubuntu VM (ext4): core and nox suites, the pre-allocation swarm and disk tests.

## Release 1.2.137 (since v1.2.134)

Date: 2026-12-05_001237_1796425957. Scope: `git diff v1.2.134..main -- crates` (1.2.135-1.2.136): Web UI dates in the
browser's zone (`rp_tz` cookie, `fmt::with_utc_offset`), the hosted Web UI's tracker list, Run
Program's "added" program for magnets (`RunProgram::on_alert_held`, `AwaitingMetadata::cancel`),
the Trackers page's refusals, secrets left out of settings copies (`guard.rs`, `prefs.rs`), the
unmounted save path guard (`disk/save_device.rs`), the write cache's box. One read-only
reviewer; each finding checked against the code here. Nothing critical, high or medium.

- **Low, fixed in 1.2.137:** nox ran the "added" program for a magnet cancelled in the Web UI
  when its last status and its removal came in one alert batch (`awaiting` saw the removal
  first). An id removed in the same batch counts as held.
- **Low, fixed in 1.2.137:** the Web UI's own check still let a changed tracker list with a line
  that is no tracker, more than 200 trackers, or a non-https list or IP filter address through
  while its box was off (cut or stored silently); it refuses them now, as the GUIs do.
- **Low, fixed in 1.2.137:** the tracker list's and IP filter list's addresses, which can carry a
  user name, password or key, stayed in the `.bak` and `.damaged-` copies; the copies leave
  those parts out.
- **Low, open (BACKLOG):** a magnet whose metadata or dialog is answered after a restart never
  runs the "added" program (the wait is not saved).
- **Low, open (BACKLOG):** a status posted before OK's rename and move reach the engine can run
  the program with the old folder and name.
- **Info, open (BACKLOG):** `PartFile::flush_metadata` and `rename_file`'s `create_dir_all` make
  files or folders without the mount check; a torrent checked while its mount is gone notes the
  file system above; the host's tracker list still shows in the Trackers tab of the hosted Web
  UI's new public downloads (it is added to them); a hand-edited list over 200 trackers blocks
  every OK with its box on; an old `.damaged-` ini copy starting with `{` keeps its secrets.
- **Judged fine:** hostile `rp_tz` values, the per-request and per-WebSocket scoping and its
  restore on unwind, no shared cache of formatted dates; nox's lock order (run, then State);
  no program running twice, `unready` and `cancelled` bounded by the session's torrents; UTF-16
  copies, rewritten copies 0600 through a temporary file without following links, only
  version- and digit-named copies touched; symlinked save paths, the guard's cost on new files
  only, Windows unchanged; `use_write_cache` on every page and the remote wire (protocol 23).
- **Not checked:** the Mac's call sites; whether the host's Logger reaches hosted sessions;
  `helper.ini`'s old damaged copies; the remote protocol from hosted sessions. The reviewer ran
  the core and frontend tests of the changed areas; the fixes' tests and the workspace suite
  were run here.

## Release 1.2.134 (since v1.2.127)

Date: 2026-12-04_203321_1796412801. Scope: `git diff v1.2.127..main -- crates .github` (1.2.128-1.2.133): the write
hold (`disk/write_hold.rs`, `disk/mod.rs`), the picker's `write_failed` and smart ban's
no-blame path for restored blocks, the ports of libtorrent 2.0.16 and 2.1.3 (tracker URL
check, redirect caps, intervals, web-seed redirect depth, PEX ports, DHT storage, node and
routing table, v2 shared roots, renames), remote protocol 23, the Win32 `dialogs::with_state`
lending, the workflows' read-only tokens. One read-only reviewer; each finding checked against
the code here. Nothing critical or high.

- **Medium, fixed in 1.2.134:** the new web-seed redirect depth could be got around. A server
  redirecting a file to a fresh URL, which redirected it back to the original seed, landed on
  that seed at its old depth (0), so every cycle added a seed and the limit never came. A seed
  a redirect lands on now takes the deeper depth (`add_redirect`); the cycle ends after about
  five seeds (`a_redirect_cycle_reaches_the_depth_limit`).
- **Low, fixed in 1.2.134:** the tracker URL check stops at `#`, but the request line carried
  the fragment, so `/announce#/../admin` reached a loopback server that resolves it. Requests
  no longer send a fragment (`proto/http.rs` `request_target`).
- **Low, fixed in 1.2.134:** a piece whose restored block was missing dropped its held blocks
  unwritten; smart ban then read stale data back and could ban the honest sender once the
  piece passed. They are written first (`a_failed_restore_writes_the_held_blocks_first`).
- **Low, fixed in 1.2.134:** the two-minute write-out of idle held blocks, and the read
  cache's expiry, ran only when a disk thread's queue was empty; a busy thread never ran them.
  They run after any job once due.
- **Low, fixed in 1.2.134:** `write_cache_size` had no upper limit; it is capped at 262144
  blocks (4 GiB).
- **Judged fine:** the hold's counters on every path, the alignment of held blocks, fences,
  barriers, reads and shutdown writing or dropping them in order; `write_failed` freeing the
  piece; the no-blame path (only resume data makes downloader-less blocks, once per piece,
  block hashes still recorded); the interval clamps, redirect URL caps, PEX port filter, DHT
  /56 cap and sampling, self-ID skip, split replacements, v2 root matching, `check_file_roots`;
  protocol 23's exact match and decoding; `with_state` strictly nested, Search Results freed
  after its lend; `contents: read` tokens.
- **Not checked:** each `with_state` closure for message pumping in Add, Closing, Create,
  Properties, the setup guide, the updater and the search helper; raw-pointer dialogs outside
  the diff (`dialogs.rs`, `remote_ui.rs`, `shutdown.rs`); the DHT sampling loops beyond the
  changed lines; findings against upstream 2.1.3 itself. Nothing was run by the reviewer; the
  fixes' tests and the workspace suite were run here.

## Release 1.2.127 (since v1.2.102)

Date: 2026-12-04_162232_1796397752. Scope: `git diff v1.2.102..main -- crates fuzz .github`
(1.2.103-1.2.126): the IP filter list's conditional fetch, the exclude patterns kept for
magnets, the search thread pool, nox's `adding` reservations and prefs, the Web UI's new menus,
the tracker list's kept copy, the v2 path budget, the DHT `v` bytes, uTP keep ping low, the
Win32 rescale and reopen code (posted messages, window properties, tooltips, the tray and lock),
Cocoa and GTK tag delete, the fuzz workflow. One read-only reviewer; each finding checked
against the code here. Nothing critical, high or medium.

- **Low, fixed in 1.2.127:** the v2 path budget charged a new directory's path once, but the
  file storage keeps it twice (its list and its index's key) plus about 100 bytes of overhead,
  so a hostile swarm's 30 MiB metadata could still hold about 1 GB for the torrent's life. Each
  new path is now charged `2 * len + 64` (`stored_path_cost`).
- **Low, fixed in 1.2.127:** `help::cursor_depth` sliced the cursor's mask with the colour
  image's size; a cursor made of a mask smaller than its colour image (another program's) would
  panic in a window procedure and abort. Rows are now read with `get` and the mask's own size.
- **Low, fixed in 1.2.128** (soundness): Add Torrent's `rescaled` and `resizable` held a
  `&mut State` from `DWLP_USER` across `SetWindowPos`, which re-enters the dialog procedure and
  derived a second one. The sizing fields are now cells, and the resize path and the messages it
  sends back (`WM_SIZE`, `WM_GETMINMAXINFO`) use shared references only. An audit then found
  the same pattern in nine more dialogs (message boxes, pickers, menus and control
  notifications re-entering, Search Results freeing its state under a live reference); since
  1.2.129 every dialog lends its state through `dialogs::with_state`, one `&mut` at a time.
- **Judged fine:** validators of the conditional fetch (control characters dropped, 1 KiB cap,
  sent only for the kept copy's own address, an unrequested 304 is an error); exclude patterns
  from local prefs only, capped, not saved when hosted; the search pool (32 threads, dropped
  jobs discarded, panics caught, no lock across a fetch); nox's `adding` reservations (expire
  after 60 s, released on failure, authenticated callers); `tidy_trackers` on both sides; no
  `innerHTML` in `app.js`, tag delete asks first; the tracker list's old copy handed to the
  engine only for its own address; DHT `v` from fixed bytes; keep ping low counting hosts by
  IPv4 address or IPv6 /64 (a /48 holder can still be three hosts); the Win32 posted messages
  carry no data, window properties hold integers and go at `WM_NCDESTROY`, `REOPEN` is distinct
  from 0 and -1, the tray restore checks the lock.
- **Not checked:** most of `preferences.rs`, `dialogs.rs` and `app.rs` outside the rescale
  code, `setup_guide.rs`, `create.rs`, GTK `detail.rs`/`list.rs`, most Cocoa changes; the new
  fuzz targets' assertions. `fuzz.yml` had no `permissions:` block (unchanged here); since
  1.2.128 it, `ci.yml`, `freebsd.yml` and `macos-gate8.yml` run with `contents: read`. Nothing
  was run.

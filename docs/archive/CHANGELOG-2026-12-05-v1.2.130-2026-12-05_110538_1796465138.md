# Changelog archive: 1.2.130

Moved verbatim from the root changelog on 2026-12-05_110538_1796465138.

## 2026-12-04_184719_1796406439: 1.2.130, fixes from libtorrent 2.0.16 and 2.1.3

- **Survey** (issue #12): every ChangeLog line of 2.0.16 and 2.1.3 against the port; what
  applies is in, the rest in BACKLOG. The engine stays a 2.0.11 port; 2.1's disk cache is the
  next entry's subject.
- **DHT:** lookups don't count the short timeout as a failure and never query our own ID;
  a routing-table split keeps its replacements and `depth()` no longer sticks at -1;
  `get_peers` and `sample_infohashes` sample without bias; one IPv6 /56 holds at most 16
  announces per info-hash.
- **Trackers and web seeds:** dot segments after `/announce` fail the SSRF check; redirect
  URLs over 4096 bytes are refused; announce intervals are capped at a week; a web-seed
  redirect chain stops after 5, and seeds left with no files by redirects no longer use up
  web-seed connections.
- **PEX:** an incoming peer's listen port goes through the port filter and the privileged-port
  rule before we pass it on.
- **v2 and renames:** hash replies for files that share a root are matched; a torrent whose
  files share a root but not a size is refused (`TorrentInconsistentFileRoots`); a rename back
  to a sanitized duplicate name survives a restart.
- **Peer ID:** `-RP1016-` from 1.2.132, as the PEX and DHT fixes change what we send.
- Tests: upstream's new DHT, storage, tracker, PEX, web-seed (`redirect_chain`,
  `redirect_chain_limit`) and rename tests ported; core suite passes.

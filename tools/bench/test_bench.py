"""Small offline checks for the benchmark protocol and result summaries."""

import json
import socket
import struct
import unittest
import urllib.request
from unittest.mock import Mock, mock_open, patch

import bench
import summarize


class BenchTests(unittest.TestCase):
    def test_batch_acknowledgements(self):
        client = object.__new__(bench.Qbittorrent)
        client.save = "downloads"
        client.call = Mock(side_effect=[
            b"Ok.",
            json.dumps({"success_count": 1, "pending_count": 1, "failure_count": 0}).encode(),
        ])
        client.add([b"torrent"] * 102)
        self.assertEqual([len(c.args[2]) for c in client.call.call_args_list], [100, 2])

    def test_rejected_or_incomplete_batch(self):
        client = object.__new__(bench.Qbittorrent)
        client.save = "downloads"
        for failures in (0, 1):
            client.call = Mock(return_value=json.dumps({
                "success_count": 1, "pending_count": 0, "failure_count": failures,
            }).encode())
            with self.assertRaises(RuntimeError):
                client.add([b"one", b"two"])

    def test_tracker_isolates_remote_and_local_peers(self):
        local = "127.0.0.1"
        remote = "192.0.2.1"  # Documentation address, only encoded into a localhost reply.
        for endpoint in (None, (remote, 49160)):
            with self.subTest(endpoint=endpoint), patch.object(bench, "local_ip", return_value=local):
                tracker = bench.Tracker(0, endpoint)
                try:
                    url = f"http://{local}:{tracker.server.server_port}/announce?info_hash=test&port="
                    for port in (30001, 30002):
                        with urllib.request.urlopen(url + str(port), timeout=3) as reply:
                            data = reply.read()
                    host, peer_port = endpoint or (local, 30001)
                    expected = socket.inet_aton(host) + struct.pack(">H", peer_port)
                    self.assertEqual(data, bench.bencode({"interval": 30, "peers": expected}))
                finally:
                    tracker.server.shutdown()
                    tracker.server.server_close()

    def test_network_medians_exclude_failed_and_local_transfers(self):
        base = dict(scenario="network", client="rookparcel", version="example", verified=True,
                    mib=1024, cpu_s_per_gib_total=2)
        rows = [dict(base, seconds=elapsed, first_byte_s=first)
                for elapsed, first in [(8, 2), (9, 1), (12, 9)]]
        rows.extend([dict(base, verified=False), dict(base, error="timeout"),
                     dict(base, scenario="transfer")])
        self.assertEqual(summarize.network_table(rows)[1],
                         ["Rookparcel", "example", "3 of 5", "9.00", "6.00", "1,432", "2.00"])

    def test_incomplete_library_is_excluded(self):
        row = dict(scenario="many", client="rookparcel", count=10000, count_seen=9999)
        self.assertEqual(summarize.many_table([row], 10000)[1][1], "Incomplete library")
        restored = dict(row, count_seen=10000)
        self.assertEqual(summarize.many_ok([row, restored], "rookparcel", 10000), [restored])

    def test_partial_memory_access_keeps_rss_and_marks_pss_unknown(self):
        status = mock_open(read_data="VmRSS: 100 kB\nVmHWM: 120 kB\n")
        with patch("builtins.open", status), patch.object(bench, "tree", return_value=[1, 2]), \
                patch.object(bench, "smaps_rollup", side_effect=["Pss: 80 kB", ""]):
            self.assertEqual(bench.memory(1), (200 * 1024, 240 * 1024, None))


if __name__ == "__main__":
    unittest.main()

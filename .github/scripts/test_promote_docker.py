"""Offline publication events and registry responses for promote_docker.py."""

import importlib.util
import json
from pathlib import Path
import subprocess
import unittest

SPEC = importlib.util.spec_from_file_location('promote_docker', Path(__file__).with_name('promote_docker.py'))
docker = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(docker)
PIN = 'sha256:' + '1' * 64


class Promotion(unittest.TestCase):
    def setUp(self):
        self.release = dict(id=17, tag_name='v1.3.57', draft=False, prerelease=False,
                            body=f'Notes\n<!-- rookparcel-nox {PIN} -->')
        self.event = dict(action='published', release=self.release)
        self.latest = [self.release, self.release]
        self.status = 'ahead'
        self.summary = f'Digest:    {PIN}\n'
        self.arches = ['arm64', 'amd64']
        self.writes = []

    def command(self, *args):
        if args[:2] == ('gh', 'api'):
            if args[2] == 'repos/org/project/releases/latest':
                return json.dumps(self.latest.pop(0))
            self.assertEqual(args[2], 'repos/org/project/compare/abc...main')
            return json.dumps(dict(status=self.status))
        self.assertEqual(args[:3], ('docker', 'buildx', 'imagetools'))
        if args[3] == 'create':
            self.writes.append(args[4:])
            return ''
        if args[4] == '--raw':
            self.assertEqual(args[5], f'{docker.IMAGE}@{PIN}')
            platforms = [dict(os='linux', architecture=a) for a in self.arches]
            platforms.append(dict(os='unknown', architecture='unknown'))  # provenance
            return json.dumps(dict(manifests=[dict(platform=p) for p in platforms]))
        self.assertEqual(args[3:], ('inspect', f'{docker.IMAGE}:1.3.57'))
        if self.summary is None:
            raise subprocess.CalledProcessError(1, args)
        return self.summary

    def promote(self):
        return docker.promote(self.event, 'org/project', 'abc', self.command)

    def test_published(self):
        self.promote()
        self.assertEqual(self.writes, [('-t', f'{docker.IMAGE}:latest', f'{docker.IMAGE}@{PIN}')])

    def test_skipped(self):
        for change in [dict(draft=True), dict(prerelease=True), dict(tag_name='v1.3.57-rc.1')]:
            self.event['release'] = dict(self.release, **change)
            self.promote()
        self.event['release'] = self.release
        self.status = 'diverged'
        self.promote()
        self.assertFalse(self.writes)

    def test_no_rollback(self):
        newer = dict(self.release, id=18, tag_name='v1.3.58')
        for responses in [[newer], [self.release, newer]]:
            self.latest = responses
            self.promote()
        self.assertFalse(self.writes)

    def test_missing_or_changed_image(self):
        for summary in [None, 'Digest: sha256:other', self.summary]:
            self.latest = [self.release]
            self.summary = summary
            self.arches = ['arm64']
            with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                self.promote()
        self.assertFalse(self.writes)


if __name__ == '__main__':
    unittest.main()

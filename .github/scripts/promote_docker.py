"""Promote the draft's Docker image when its stable main release goes live."""

import json
import os
import re
import subprocess

IMAGE = 'ghcr.io/balls0fsteel/rookparcel-nox'


def run(*args):
    return subprocess.check_output(args, text=True)


def promote(event, repo, sha, command=run):
    release = event['release']
    tag = release['tag_name']
    if (event['action'] != 'published' or release['draft'] or release['prerelease']
            or not re.fullmatch(r'v[0-9]+\.[0-9]+\.[0-9]+', tag)):
        return 'Skipping a non-stable or unpublished release.'

    def api(path):
        return json.loads(command('gh', 'api', f'repos/{repo}/{path}'))

    def current():
        latest = api('releases/latest')
        return (latest['id'] == release['id'] and latest['tag_name'] == tag
                and not latest['draft'] and not latest['prerelease'])

    if not current():
        return 'Skipping a release other than GitHub latest.'
    # target_commitish can say main even for an existing tag on a kept line.
    if api(f'compare/{sha}...main')['status'] not in ('ahead', 'identical'):
        return 'Skipping a tag outside main.'

    pins = re.findall(r'<!-- rookparcel-nox (sha256:[0-9a-f]{64}) -->', release['body'] or '')
    if len(pins) != 1:
        raise ValueError('Expected one Docker digest in the published release notes')
    source = f'{IMAGE}@{pins[0]}'

    def tools(*args):
        return command('docker', 'buildx', 'imagetools', *args)

    version = f'{IMAGE}:{tag[1:]}'
    summary = tools('inspect', version)
    if not re.search(rf'^Digest:\s+{pins[0]}\s*$', summary, re.MULTILINE):
        raise ValueError(f'{version} does not match the draft digest')
    index = json.loads(tools('inspect', '--raw', source))
    platforms = [item.get('platform', {}) for item in index['manifests']]
    arches = sorted(p['architecture'] for p in platforms if p.get('os') == 'linux')
    if arches != ['amd64', 'arm64']:
        raise ValueError(f'Incomplete or unexpected Linux platforms in {version}: {arches}')

    if not current():
        return 'Skipping a superseded release.'
    tools('create', '-t', f'{IMAGE}:latest', source)
    return f'Promoted {version} ({pins[0]}) to latest.'


if __name__ == '__main__':
    with open(os.environ['GITHUB_EVENT_PATH'], encoding='utf-8') as f:
        print(promote(json.load(f), os.environ['GITHUB_REPOSITORY'], os.environ['GITHUB_SHA']))

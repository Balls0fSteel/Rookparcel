"""Stress a real, loopback-only nox with two logged-in browsers and a lost reply."""

import argparse
import os
from pathlib import Path
import tempfile
import time

from playwright.sync_api import expect, sync_playwright

from batch import torrent
from scan import ROOT, server


def exercise(browser, url, password, work, shots):
    errors = []

    def login():
        page = browser.new_page(viewport=dict(width=1000, height=810),
                                device_scale_factor=2, color_scheme='dark')
        page.on('pageerror', lambda e: errors.append(str(e)))
        page.route('**/*', lambda r: r.continue_() if r.request.url.startswith(url + '/') else r.abort())
        page.goto(url)
        authenticate(page)
        return page

    def authenticate(page):
        page.fill('[name=username]', 'tester')
        page.fill('[name=password]', password)
        page.keyboard.press('Enter')
        page.wait_for_selector('#login', state='hidden')

    def capture(name):
        if shots:
            page.screenshot(path=shots / (name + '.png'), animations='disabled')

    def library(count):
        deadline = time.monotonic() + 30
        while True:
            rows = other.request.get(url + '/api/v2/torrents/info').json()
            if len(rows) == count:
                return {r['name']: r for r in rows}
            assert time.monotonic() < deadline, (len(rows), count)
            other.wait_for_timeout(100)

    page = login()
    headers = {'Origin': url, 'X-Requested-With': 'Rookparcel'}
    prefs = {'ui.show_batch_dialog': True, 'files.fake_check': True, 'ui.add_stopped': True}
    assert page.request.post(url + '/pa/prefs', data=prefs, headers=headers).ok
    other = login()
    files = [torrent(work, f'Example-{i:04}.txt') for i in range(999)]
    files.append(torrent(work, 'Film.2024.1080p.WEB-DL.mp4.exe', 1000))
    page.set_input_files('#file', files)
    rows = page.locator('#batch-rows tr')
    expect(rows).to_have_count(1000, timeout=120000)
    expect(page.locator('#batch-title')).to_have_text('Torrents hinzufügen')
    page.uncheck('#batch-start')
    page.fill('#batch-label', 'Shared')
    rows.nth(20).locator('button').first.click()
    page.fill('#add-label', 'Special')
    page.click('#add-ok')
    page.wait_for_selector('#batch .custom')
    rows.nth(21).locator('input').uncheck()
    page.click('#batch-more summary')
    page.check('#batch-skip')
    page.fill('#batch-save', '/tmp/Downloads')
    for width in (1000, 620, 390):
        page.set_viewport_size(dict(width=width, height=810))
        page.locator('#batch .custom').evaluate("e => e.scrollIntoView({block: 'center'})")
        assert page.locator('#batch-list').evaluate('d => d.scrollWidth <= d.clientWidth')
        expect(page.locator('#batch-warning')).to_be_visible()
        capture(f'dark-{width}')
    page.set_viewport_size(dict(width=1000, height=810))
    page.fill('#batch-save', work)
    page.uncheck('#batch-skip')
    page.click('#batch-more summary')

    # The server accepts the 17th file but the browser never gets the reply.
    calls = 0

    network = page.context.new_cdp_session(page)

    def disconnect(event):
        nonlocal calls
        calls += 1
        args = {'requestId': event['requestId']}
        if calls < 17:
            network.send('Fetch.continueRequest', args)
        else:
            assert event['responseStatusCode'] == 204
            network.send('Fetch.failRequest', dict(args, errorReason='ConnectionReset'))

    network.on('Fetch.requestPaused', disconnect)
    network.send('Fetch.enable', {'patterns': [{'urlPattern': '*/pa/batch-add', 'requestStage': 'Response'}]})
    page.click('#batch-ok')
    expect(page.locator('#batch-interrupted')).to_be_visible(timeout=30000)
    assert calls == 17
    capture('interrupted')
    expect(rows).to_have_count(983)
    expect(page.locator('#batch-label')).to_have_value('Shared')
    expect(page.locator('#batch .custom')).to_be_visible()
    assert files[16].stem in library(17)
    network.detach()
    other.set_input_files('#file', files[30:32])
    other.uncheck('#batch-start')
    other.fill('#batch-label', 'Other')
    other.click('#batch-ok')
    library(19)
    page.click('#batch-ok')
    expect(page.locator('#batch')).not_to_be_visible(timeout=180000)
    expect(page.locator('#batch-errors li')).to_have_count(3)
    data = library(999)
    assert files[21].stem not in data
    assert data[files[20].stem]['category'] == 'Special'
    assert all(data[f.stem]['category'] == 'Other' for f in files[30:32])
    assert sum(r['category'] == 'Shared' for r in data.values()) == 996
    held = data[files[-1].stem]
    assert other.request.get(url + '/pa/suspicious?hash=' + held['hash'], headers=headers).json()['held']
    page.fill('#search', 'Film')
    expect(page.locator('#body .row:visible')).to_have_count(1, timeout=30000)
    capture('recovered')
    print('1000 reviewed, 999 unique, 1 held, 3 conflicts, custom and unchecked rows preserved.')
    page.click('#batch-dismiss')
    page.fill('#search', '')
    # Expire the original login during another upload. A new review must not
    # reset the save folder, overrides or start flag or requeue excluded files.
    more = [torrent(work, f'Login-{i:02}.txt') for i in range(52)]
    page.set_input_files('#file', more)
    expect(rows).to_have_count(52)
    page.fill('#batch-label', 'After login')
    page.fill('#batch-save', str(Path(work, 'after')))
    page.uncheck('#batch-start')
    rows.nth(10).locator('button').first.click()
    page.fill('#add-label', 'Mine')
    page.locator('#add-files td.n').first.click(button='right')
    page.locator('#menu .mi').first.click()  # High
    page.click('#add-ok')
    page.wait_for_selector('#batch .custom')
    rows.last.locator('input').uncheck()
    submitted = 0

    def expire(route):
        nonlocal submitted
        submitted += 1
        if submitted == 4:
            page.context.clear_cookies()
        route.continue_()

    page.route('**/pa/batch-add', expire)
    page.click('#batch-ok')
    expect(page.locator('#login')).to_be_visible(timeout=30000)
    page.unroute('**/pa/batch-add')
    authenticate(page)
    expect(rows).to_have_count(48, timeout=30000)
    expect(page.locator('#batch-label')).to_have_value('After login')
    expect(page.locator('#batch-start')).not_to_be_checked()
    expect(page.locator('#batch-save')).to_have_value(str(Path(work, 'after')))
    expect(page.locator('#batch .custom')).to_be_visible()
    page.click('#batch-ok')
    expect(page.locator('#batch')).not_to_be_visible(timeout=60000)
    data = library(1050)
    assert more[-1].stem not in data
    custom = data[more[10].stem]
    assert custom['category'] == 'Mine'
    assert Path(custom['save_path']) == Path(work, 'after')
    details = other.request.get(url + '/api/v2/torrents/files?hash=' + custom['hash'])
    assert details.json()[0]['priority'] == 7
    assert all(r['state'] == 'pausedDL' for r in data.values())
    assert sum(r['category'] == 'After login' for r in data.values()) == 50
    # A server outage during preview should stop at the current four reads.
    previews = 0

    def offline(route):
        nonlocal previews
        previews += 1
        route.abort('connectionreset')

    page.route('**/pa/batch-preview', offline)
    page.set_input_files('#file', files[:500])
    expect(page.locator('#batch-reload')).to_be_visible(timeout=30000)
    assert previews == 4
    capture('reload')
    page.unroute('**/pa/batch-preview')
    page.click('#batch-reload')
    expect(rows).to_have_count(500, timeout=60000)
    # The previously unchecked file is the only one not on the server.
    expect(page.locator('#batch-rows .skipped')).to_have_count(499)
    expect(page.locator('#batch-rows .ready')).to_contain_text(files[21].stem)
    expect(page.locator('#batch-ok')).to_have_text('1 hinzufügen')
    page.click('#batch-cancel')
    library(1050)
    assert not errors, errors
    print('Session expiry kept all remaining choices. Reload rechecked all 500 hashes.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/debug/rookparcel-nox')
    parser.add_argument('--shots', type=Path)
    args = parser.parse_args()
    env = dict(os.environ, ROOKPARCEL_LANG='de')
    with (tempfile.TemporaryDirectory() as work,
          server(args.binary, work, ['--listen', '127.0.0.1:0', '--network', 'range:127.0.0.0/8',
                                     '--save', work], env) as (url, password),
          sync_playwright() as pw):
        browser = pw.chromium.launch(channel='chrome', args=['--mute-audio'])
        exercise(browser, url, password, work, args.shots)
        browser.close()


if __name__ == '__main__':
    main()

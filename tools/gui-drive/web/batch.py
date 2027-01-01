"""Exercise batch additions against a temporary nox mock library in muted Chrome."""

import argparse
import os
from pathlib import Path
import tempfile
import time

from playwright.sync_api import expect, sync_playwright

from scan import ROOT, server


def torrent(work, name, size=10):
    """Metainfo only. The mock engine never downloads data."""
    data = (f'd4:infod6:lengthi{size}e4:name{len(name)}:{name}12:piece lengthi16384e'
            f'6:pieces20:aaaaaaaaaaaaaaaaaaaaee')
    path = Path(work, name + '.torrent')
    path.write_bytes(data.encode('ascii'))
    return path


def exercise(page, url, password, work, shots):
    errors = []

    def login(client):
        client.fill('[name=username]', 'tester')
        client.fill('[name=password]', password)
        client.keyboard.press('Enter')
        client.wait_for_selector('#body .row:visible', timeout=30000)

    def connect(client):
        client.on('pageerror', lambda e: errors.append(str(e)))
        client.set_default_timeout(10000)
        client.route('**/*', lambda r: r.continue_() if r.request.url.startswith(url + '/') else r.abort())
        client.goto(url)
        login(client)

    def capture(name):
        if shots:
            page.screenshot(path=shots / (name + '.png'), animations='disabled')

    def prefs(values):
        response = page.request.post(url + '/pa/prefs', data=values,
                                     headers={'Origin': url, 'X-Requested-With': 'Rookparcel'})
        assert response.ok, response.text()

    def library(count):
        deadline = time.monotonic() + 10
        while True:
            rows = page.request.get(url + '/api/v2/torrents/info').json()
            if len(rows) == count:
                return {r['name']: r for r in rows}
            assert time.monotonic() < deadline, (len(rows), count)
            page.wait_for_timeout(100)

    connect(page)
    prefs({'ui.show_batch_dialog': True, 'ui.show_add_dialog': True,
           'files.fake_check': True, 'ui.add_stopped': True})
    library(1)
    normal = [torrent(work, f'item-{i:02}.txt') for i in range(50)]
    normal[2] = torrent(work, 'Field-recordings-' + 'long-filename-' * 8 + 'end.txt')
    held = torrent(work, 'Film.2024.1080p.WEB-DL.mp4.exe', 1000)
    duplicate = Path(work, 'same.torrent')
    duplicate.write_bytes(normal[0].read_bytes())
    bad = Path(work, 'bad.torrent')
    bad.write_bytes(b'Not metainfo')
    batch = page.locator('#batch')
    editor = page.locator('#add')
    rows = page.locator('#batch-rows tr')
    filters = page.locator('#batch-filters button')

    # A single file still gets its ordinary editor. Cancel and login never add.
    page.set_input_files('#file', normal[0])
    expect(editor).to_be_visible()
    page.click('#add-cancel')
    page.set_input_files('#file', normal[:2])
    expect(batch).to_be_visible()
    page.click('#batch-review')
    expect(editor).to_be_visible()
    # Expire the login on Save so a background refresh cannot close the
    # dialog between clearing the cookies and clicking the button.
    def expire(route):
        page.context.clear_cookies()
        route.continue_()

    page.route('**/pa/batch-preview', expire, times=1)
    page.click('#add-ok')
    expect(page.locator('#login')).to_be_visible()
    expect(batch).not_to_be_visible()
    login(page)
    expect(batch).to_be_visible()
    expect(rows).to_have_count(2)
    page.keyboard.press('Escape')
    expect(batch).not_to_be_visible()
    library(1)

    # Two distinct drops remain two reviews, also on a phone. Back closes
    # only the topmost dialog, keeping the previous review intact.
    page.set_viewport_size(dict(width=390, height=800))
    page.evaluate("""files => {
      for (const pair of [files.slice(0, 2), files.slice(2)]) {
        const dataTransfer = new DataTransfer();
        for (const [name, data] of pair) dataTransfer.items.add(new File([data], name));
        document.dispatchEvent(new DragEvent('drop', {dataTransfer}));
      }
    }""", [(p.name, p.read_text()) for p in normal[:4]])
    expect(rows).to_have_count(2)
    expect(rows.first).to_contain_text('item-00.txt')
    assert batch.evaluate('d => d.scrollWidth <= d.clientWidth')
    rows.first.locator('button').click()
    expect(editor).to_be_visible()
    page.evaluate('history.back()')
    expect(editor).not_to_be_visible()
    expect(batch).to_be_visible()
    page.click('#batch-cancel')
    expect(rows.first).to_contain_text(normal[2].stem)
    page.click('#batch-cancel')
    page.set_viewport_size(dict(width=1280, height=800))

    prefs({'ui.show_add_dialog': False})
    page.set_input_files('#file', normal + [held, duplicate, bad])
    expect(batch).to_be_visible()
    expect(filters).to_have_text(['All (53)', 'Ready (50)', 'On hold (1)', 'Skipped (2)'])
    expect(page.locator('#batch-summary')).to_contain_text('On hold: 1')
    expect(page.locator('#batch-ok')).to_have_text('Add 51')
    page.fill('#batch-save', '/tmp/Downloads')
    capture('desktop')
    page.set_viewport_size(dict(width=390, height=800))
    capture('phone')
    assert page.locator('#batch-list').evaluate('d => d.scrollWidth <= d.clientWidth')
    filters.nth(3).click()
    capture('phone-skipped')
    expect(rows).to_have_count(2)
    expect(rows.first).to_contain_text(duplicate.name)
    expect(rows.first).to_contain_text('Duplicate in batch')
    expect(rows.last).to_contain_text('Invalid torrent')
    assert all(c.is_disabled() for c in rows.locator('input').all())
    filters.nth(2).click()
    capture('phone-held')
    expect(rows).to_have_count(1)
    page.set_viewport_size(dict(width=1280, height=800))
    rows.first.locator('button').click()
    expect(page.locator('#add-files input[type=checkbox]').first).to_be_checked()
    page.click('#add-none')
    page.check('#add-skip')
    page.click('#add-ok')
    expect(rows).to_have_count(0)
    warning = page.locator('#batch-warning')
    expect(warning).to_be_visible()
    filters.first.click()
    custom = rows.nth(50)
    expect(custom).to_contain_text('Custom')
    custom.locator('input').uncheck()
    expect(warning).not_to_be_visible()
    custom.locator('input').check()
    expect(warning).to_be_visible()
    capture('custom')
    custom.locator('button').last.click()
    expect(filters.nth(2)).to_have_text('On hold (1)')
    expect(custom).not_to_contain_text('Custom')
    expect(warning).not_to_be_visible()
    rows.nth(49).locator('input').uncheck()
    filters.nth(1).click()
    expect(rows.nth(49).locator('input')).not_to_be_checked()
    expect(page.locator('#batch-ok')).to_have_text('Add 50')
    page.fill('#batch-label', 'original')
    page.uncheck('#batch-start')
    page.click('#batch-more summary')
    page.check('#batch-skip')
    expect(warning).to_be_visible()
    page.click('#batch-more summary')
    expect(warning).to_be_visible()
    page.locator('#batch-list').evaluate('d => d.scrollTop = 0')
    capture('collapsed')
    edge = batch.locator('[data-edge=e]').bounding_box()
    page.mouse.move(edge['x'] + 2, edge['y'] + 20)
    page.mouse.down()
    page.mouse.move(edge['x'] - 400, edge['y'] + 20)
    page.mouse.up()
    assert batch.bounding_box()['width'] == 540
    capture('narrow')
    page.set_viewport_size(dict(width=390, height=800))
    capture('phone-collapsed')
    page.click('#batch-more summary')
    capture('phone-expanded')
    page.uncheck('#batch-skip')
    expect(warning).not_to_be_visible()
    page.click('#batch-more summary')
    page.set_viewport_size(dict(width=1280, height=800))
    page.fill('#batch-save', work)
    page.click('#batch-review')
    expect(page.locator('#add-label')).to_have_value('original')
    page.fill('#add-label', 'custom')
    page.fill('#add-save', str(Path(work, 'own')))
    page.locator('#add-files td.n').first.click(button='right')
    page.locator('#menu .mi').first.click()  # High
    page.fill('#add-name', 'renamed.txt')
    page.click('#add-ok')
    expect(page.locator('#add-name')).to_have_value('item-01.txt')
    page.click('#add-cancel')
    expect(rows.first).to_contain_text('renamed.txt')
    rows.first.locator('td').first.dblclick()
    expect(page.locator('#add-label')).to_have_value('custom')
    expect(page.locator('#add-save')).to_have_value(str(Path(work, 'own')))
    page.click('#add-cancel')
    page.fill('#batch-label', 'shared')
    library(1)
    # Another authenticated session wins two hashes after the original preview.
    other = page.context.browser.new_page()
    connect(other)
    other.set_input_files('#file', normal[1:3])
    other.fill('#batch-label', 'other')
    other.click('#batch-ok')
    assert library(3)['item-01.txt']['category'] == 'other'
    other.close()
    page.click('#batch-ok')
    expect(batch).not_to_be_visible()
    issues = page.locator('#batch-errors')
    expect(issues.locator('li')).to_have_text([p.name + ': Already added' for p in normal[1:3]])
    capture('race')
    page.set_viewport_size(dict(width=390, height=800))
    expect(issues).to_be_in_viewport()
    assert issues.evaluate('d => d.scrollWidth <= d.clientWidth')
    capture('phone-race')
    page.click('#batch-dismiss')
    expect(issues).not_to_be_visible()
    page.set_viewport_size(dict(width=1280, height=800))
    saved = library(51)
    assert 'item-49.txt' not in saved
    assert Path(saved['renamed.txt']['save_path']) == Path(work, 'own')
    files = page.request.get(url + '/api/v2/torrents/files?hash=' + saved['renamed.txt']['hash'])
    assert files.json()[0]['priority'] == 7
    check = page.request.get(url + '/pa/suspicious?hash=' + saved[held.stem]['hash'],
                             headers={'X-Requested-With': 'Rookparcel'})
    assert check.ok and check.json()['held'], check.text()
    assert saved['renamed.txt']['category'] == 'custom'
    assert saved['item-01.txt']['category'] == 'other'
    assert saved[normal[2].stem]['category'] == 'other'
    assert saved['item-03.txt']['category'] == 'shared'
    added = [r for r in saved.values() if r['category'] in ('custom', 'shared')]
    assert len(added) == 48 and all(r['state'] == 'pausedDL' for r in added)
    page.set_input_files('#file', normal[:2])
    expect(filters.nth(3)).to_have_text('Skipped (2)')
    expect(page.locator('#batch-ok')).to_be_disabled()
    page.click('#batch-cancel')

    # The independent preference bypasses the whole review, even with singles on.
    prefs({'ui.show_batch_dialog': False, 'ui.show_add_dialog': True})
    page.set_input_files('#file', [normal[-1], torrent(work, 'last.txt')])
    library(53)
    expect(batch).not_to_be_visible()
    expect(editor).not_to_be_visible()
    assert not errors, errors
    print('Batch review, login, cancel, filters, drafts, holds and submission passed.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/debug/rookparcel-nox')
    parser.add_argument('--shots', type=Path, help='Save walkthrough screenshots in this directory')
    parser.add_argument('--chromium', action='store_true', help='Use Playwright Chromium instead of Chrome')
    args = parser.parse_args()
    env = dict(os.environ, ROOKPARCEL_LANG='en')
    with (tempfile.TemporaryDirectory() as work,
          server(args.binary, work, ['--mock-library', '1', '--save', work], env) as (url, password),
          sync_playwright() as pw):
        browser = pw.chromium.launch(channel=None if args.chromium else 'chrome', args=['--mute-audio'])
        page = browser.new_page(viewport=dict(width=1280, height=800))
        exercise(page, url, password, work, args.shots)
        browser.close()


if __name__ == '__main__':
    main()

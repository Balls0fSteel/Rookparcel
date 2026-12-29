"""Headless axe scans of a temporary nox instance with a simulated library."""

import argparse
import os
from contextlib import contextmanager
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import tempfile
import time

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[3]


@contextmanager
def server(binary, work, extra, env):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    password = secrets.token_hex(16)
    Path(work, 'pass').touch(mode=0o600)
    Path(work, 'pass').write_text(password, encoding='ascii')
    cmd = [binary.resolve(), 'run', '--state-dir', work, '--config-dir', work,
           *extra, '--no-update-check', '--webui', f'127.0.0.1:{port}',
           '--webui-user', 'tester', '--webui-pass-file', 'pass']
    env.update(HOME=str(work), XDG_CONFIG_HOME=str(work), XDG_DATA_HOME=str(work))
    with subprocess.Popen(cmd, cwd=work, env=env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL) as proc:
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError('nox exited during startup')
                with socket.socket() as sock:
                    if not sock.connect_ex(('127.0.0.1', port)):
                        break
                time.sleep(.1)
            else:
                raise RuntimeError('nox startup timed out')
            yield f'http://127.0.0.1:{port}', password
        finally:
            if proc.poll() is None:
                try:
                    proc.terminate()
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    proc.kill()


def check_add_sort(page):
    """The folder fixture starts with a.txt, followed by sub/{b.bin,c.bin}."""
    table = page.locator('#add-files')

    def names():
        return table.locator('td.n').evaluate_all('cells => cells.map(c => c.title)')

    original = names()
    assert original == ['a.txt', 'sub', 'b.bin', 'c.bin'], original
    table.locator('td[title="b.bin"]').click()
    table.locator('button[data-col=name]').click()
    assert names() == ['sub', 'b.bin', 'c.bin', 'a.txt']
    page.keyboard.press('Space')
    assert names() == ['sub', 'c.bin', 'b.bin', 'a.txt']
    assert table.locator('tr.sel.cur td.n').get_attribute('title') == 'b.bin'
    assert table.locator('tr.sel.cur input').is_checked()
    assert table.locator('th[aria-sort=descending] button:focus').count() == 1
    page.keyboard.press('Enter')
    assert names() == original and not table.locator('th[aria-sort]').count()
    page.click('#add-collapse')
    table.locator('button[data-col=size]').click()
    assert names() == ['sub', 'a.txt']
    page.fill('#add-filter', '.bin')
    assert names() == ['sub', 'c.bin', 'b.bin']
    page.fill('#add-filter', '')
    assert names() == ['sub', 'a.txt']
    page.click('#add-expand')
    table.locator('button[data-col=priority]').click()
    assert names() == ['sub', 'b.bin', 'c.bin', 'a.txt']
    table.locator('td[title="b.bin"]').click()
    table.focus()
    page.keyboard.press('Space')
    assert names() == ['sub', 'c.bin', 'b.bin', 'a.txt']
    assert table.locator('tr.sel.cur td.n').get_attribute('title') == 'b.bin'
    assert not table.locator('tr.sel.cur input').is_checked()
    table.locator('td[title="b.bin"]').click(button='right')
    page.locator('#menu .mi').first.click()  # High
    assert names() == ['sub', 'b.bin', 'c.bin', 'a.txt']
    assert table.locator('tr.sel.cur input').is_checked()
    table.locator('button[data-col=priority]').click()
    assert names() == ['sub', 'c.bin', 'b.bin', 'a.txt']


def exercise(page, url, password, axe, arabic):
    failures = set()

    def scan(name):
        issues = page.evaluate("""async () => {
          const result = await axe.run(document, {resultTypes: ['violations']});
          return result.violations.map(v => [v.id, v.nodes.map(n => [n.target, n.failureSummary])]);
        }""")
        print(name, len(issues), flush=True)
        for rule, nodes in issues:
            for target, reason in nodes:
                key = (rule, str(target), reason)
                if key not in failures:
                    print(rule, target, reason, flush=True)
                    failures.add(key)

    page.set_default_timeout(6000)
    page.on('pageerror', lambda e: (print(e), failures.add(str(e))))
    page.goto(url)
    page.evaluate(axe.read_text(encoding='utf-8'))
    page.wait_for_selector('#login:visible')
    assert page.get_attribute('html', 'dir') == ('rtl' if arabic else 'ltr')
    forward = 'ArrowLeft' if arabic else 'ArrowRight'
    scan('Login')
    page.fill('[name=username]', 'tester')
    page.fill('[name=password]', password)
    page.keyboard.press('Enter')
    page.wait_for_selector('#body .row:visible')
    page.focus('#body')
    page.keyboard.press('ArrowDown')
    page.wait_for_selector('.row.sel[aria-selected=true]')
    assert page.evaluate('document.querySelector("#body").ariaActiveDescendantElement.matches(".sel")')
    page.keyboard.press('Shift+F10')
    page.wait_for_selector('#menu:visible')
    page.keyboard.press('ArrowDown')
    page.wait_for_selector('#menu .mi:focus')
    scan('Menu')
    page.keyboard.press('Escape')
    page.wait_for_selector('#body:focus')
    page.keyboard.press('Shift+F10')
    page.wait_for_selector('#menu:visible')
    page.keyboard.press('End')
    page.keyboard.press('Enter')
    page.wait_for_selector('#props[open]')
    scan('Properties')
    page.click('#props-cancel')
    page.focus('#tabs [aria-selected=true]')
    page.keyboard.press(forward)
    page.wait_for_selector('#tabs [data-tab=trackers][aria-selected=true]:focus')
    page.keyboard.press('Home')
    for tab in page.locator('#tabs button').all():
        tab.click()
        page.wait_for_selector('#tab-body > *', state='attached')
        scan(tab.get_attribute('data-tab'))
    with tempfile.TemporaryDirectory() as work:
        subprocess.run([sys.executable, ROOT / 'tools/gui-drive/make_fixture.py', work],
                       check=True, stdout=subprocess.DEVNULL)
        page.set_input_files('#file', Path(work, 'torrents/folder.torrent'))
        page.wait_for_selector('#add[open]')
        check_add_sort(page)
        scan('Add torrent')
        page.click('#add-cancel')
    page.click('#tb-prefs')
    page.wait_for_selector('#prefs-tree .pt')
    for item in page.locator('#prefs-tree .pt').all():
        item.click()
        scan('Preferences ' + item.inner_text())
        if item.get_attribute('data-page') == 'scheduler':
            page.focus('input[data-id="sched.enable"]')
            page.keyboard.press('Space')
            page.keyboard.press('Tab')
            page.wait_for_selector('.sched-c[data-i="0"]:focus')
            page.keyboard.press(forward)
            page.keyboard.press('ArrowDown')
            cell = page.locator('.sched-c[data-i="25"]:focus')
            before = cell.get_attribute('aria-label')
            page.keyboard.press('Space')
            assert before and before != cell.get_attribute('aria-label')
            page.keyboard.press('End')
            page.keyboard.press(forward)
            page.wait_for_selector('.sched-c[data-i="47"]:focus')
            page.keyboard.press('Home')
            page.keyboard.press('ArrowRight' if arabic else 'ArrowLeft')
            page.wait_for_selector('.sched-c[data-i="24"]:focus')
            scan('Scheduler enabled')
            page.keyboard.press('F1')
            help_pane = page.locator('#prefs-help:focus')
            assert help_pane.inner_text(timeout=3000).strip()
            page.keyboard.press('End')
            page.wait_for_function("""() => {
                const pane = document.querySelector('#prefs-help');
                return pane.scrollHeight <= pane.clientHeight || pane.scrollTop > 0;
            }""", timeout=3000)
            page.keyboard.press('F1')
            page.wait_for_selector('.sched-c[data-i="24"]:focus', timeout=3000)
        if page.locator('.adv-list').count():
            page.focus('.adv-list tr[tabindex="0"]')
            page.keyboard.press('ArrowDown')
            page.wait_for_selector('.adv-list tr.sel:focus')
    page.click('#prefs-cancel')
    page.click('#tb-rss')
    for tab in page.locator('#rss-tabs button').all():
        tab.click()
        scan('RSS ' + tab.inner_text())
    page.click('#rss-feed-add')
    scan('Add feed')
    page.click('#rss-f-cancel')
    page.click('#rss-close')
    page.click('#tb-find')
    scan('Search')
    page.click('#find-manage')
    scan('Sources')
    page.click('#find-src-add')
    scan('Add source')
    page.click('#find-e-cancel')
    page.click('#find-src-close')
    page.click('#find-close')
    for name in ['stats', 'whatsnew']:
        page.click('#tb-' + name)
        page.wait_for_selector('#' + name + '[open]')
        scan(name)
        page.keyboard.press('Escape')
    page.wait_for_selector('dialog[open]', state='hidden')
    page.set_viewport_size(dict(width=390, height=800))
    page.wait_for_selector('.prow .pn')
    scan('Phone')
    page.click('#tb-menu')
    page.wait_for_selector('#tree .item.on button.t:focus')
    scan('Phone categories')
    page.keyboard.press('Escape')
    page.wait_for_selector('#tb-menu:focus')
    page.wait_for_selector('#tree', state='hidden')
    page.focus('#body')
    page.keyboard.press('Home')
    page.wait_for_selector('#body:focus .prow.cur[aria-selected=true]')
    page.keyboard.press('Enter')
    page.wait_for_selector('#sheet-close:focus')
    scan('Phone details')
    page.keyboard.press('Escape')
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('axe', type=Path)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/debug/rookparcel-nox')
    parser.add_argument('--chrome', action='store_true')
    parser.add_argument('--arabic', action='store_true')
    parser.add_argument('--dark', action='store_true')
    args = parser.parse_args()
    env = dict(os.environ, ROOKPARCEL_LANG='ar' if args.arabic else 'en')
    with (tempfile.TemporaryDirectory() as work,
          server(args.binary, work, ['--mock-library', '120'], env) as (url, password),
          sync_playwright() as pw):
        browser = pw.chromium.launch(channel='chrome' if args.chrome else None, args=['--mute-audio'])
        page = browser.new_page(viewport=dict(width=1500, height=900),
                                color_scheme='dark' if args.dark else 'light')
        page.route('**/*', lambda r: r.continue_() if r.request.url.startswith(url + '/') else r.abort())
        failures = exercise(page, url, password, args.axe, args.arabic)
        browser.close()
        if failures:
            raise SystemExit(f'{len(failures)} distinct violations or page errors')


if __name__ == '__main__':
    main()

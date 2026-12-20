"""Exercise asynchronous language installation using a real, loopback-only nox."""

import argparse
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import tempfile
import threading
import tomllib

from playwright.sync_api import sync_playwright

from scan import ROOT, server

TABLE = (ROOT / 'crates/frontend/lang/hi.lng').read_bytes()
TITLE = next(line.split('=', 1)[1] for line in TABLE.decode().splitlines()
             if line.startswith('ToolPreferences='))
STALE = TABLE.replace(('ToolPreferences=' + TITLE).encode(), b'ToolPreferences=stale')
LANGUAGE = 'select[data-id="ui.language"]'


class LanguageHandler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.server.requests.append(self.path)
        if self.path not in self.server.tables:
            self.send_error(404)
            return
        self.server.requested.set()
        if not self.server.release.wait(30):
            self.send_error(503)
            return
        data = self.server.tables[self.path]
        self.send_response(200)
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)


@contextmanager
def mirror():
    with ThreadingHTTPServer(('127.0.0.1', 0), LanguageHandler) as http:
        http.requests = []
        http.tables = {'/hi.lng': TABLE}
        http.requested = threading.Event()
        http.release = threading.Event()
        thread = threading.Thread(target=http.serve_forever)
        thread.start()
        try:
            yield http
        finally:
            http.release.set()
            http.shutdown()
            thread.join()


@contextmanager
def session(binary, browser, profile, http):
    env = dict(os.environ, ROOKPARCEL_LANG_FILES=f'http://127.0.0.1:{http.server_port}')
    for key in ('ROOKPARCEL_LANG', 'PATORRENT_LANG'):
        env.pop(key, None)
    with server(binary, profile, ['--listen', '127.0.0.1:0'], env) as (url, password):
        page = browser.new_page()
        page.set_default_timeout(10000)
        page.route('**/*', lambda r: r.continue_() if r.request.url.startswith(url + '/') else r.abort())
        errors = []
        navigations = []
        page.on('pageerror', lambda e: errors.append(str(e)))
        page.on('request', lambda r: navigations.append(r.url) if r.is_navigation_request() else None)
        try:
            page.goto(url)
            page.fill('[name=username]', 'tester')
            page.fill('[name=password]', password)
            page.keyboard.press('Enter')
            page.wait_for_selector('#tree .item')
            yield page, navigations
            assert not errors, errors
        finally:
            page.close()


def translated(page):
    page.wait_for_function('title => document.querySelector("#tb-prefs")?.innerText === title', arg=TITLE)
    page.wait_for_selector('html[lang=hi] #tree .item')
    page.wait_for_timeout(1500)  # a further tick must not trigger another reload


def init_profile(profile):
    options = {f'lt.enable_{key}': 'false' for key in ['dht', 'lsd', 'upnp', 'natpmp']}
    version = tomllib.loads((ROOT / 'Cargo.toml').read_text())['workspace']['package']['version']
    options.update({'ui.language': 'en', 'ui.whats_new_seen': version, 'peers.resolve_country': '0'})
    (profile / 'webui.json').write_text(json.dumps({'options': options}), encoding='utf-8')


def exercise(binary, browser, profile, http):
    init_profile(profile)
    cache = profile / 'lang/hi.lng'
    with session(binary, browser, profile, http) as (page, navigations):
        page.click('#tb-prefs')
        page.select_option(LANGUAGE, 'hi')
        page.click('#prefs-apply')
        page.wait_for_selector('#prefs', state='hidden')
        assert http.requested.wait(5)
        page.wait_for_timeout(1500)
        assert len(navigations) == 1 and page.get_attribute('html', 'lang') == 'en'
        http.release.set()
        translated(page)
        assert len(navigations) == 2 and cache.read_bytes() == TABLE
        print('Delayed download switched the live page once.', flush=True)

    http.tables['/hi.lng'] = b'unavailable'
    with session(binary, browser, profile, http) as (page, navigations):
        translated(page)
        assert len(navigations) == 1 and http.requests == ['/hi.lng']
        print('Cached restart used the local table without a fetch.', flush=True)

    cache.write_bytes(STALE)
    with session(binary, browser, profile, http) as (page, navigations):
        page.wait_for_function("""async () =>
            (await (await fetch('pa/prefs')).json()).fields['ui.language'].retry === true""", polling=300)
        assert cache.read_bytes() == STALE
        assert page.inner_text('#tb-prefs') == 'stale', 'Use a normal cargo build without all-tables'
        assert http.requests == ['/hi.lng'] * 2 and len(navigations) == 1
        print('Failed refresh preserved the stale table.', flush=True)
        http.tables['/hi.lng'] = TABLE
        http.requested.clear()
        http.release.clear()
        page.click('#tb-prefs')
        assert page.input_value(LANGUAGE) == 'hi'
        page.click('#prefs-ok')  # unchanged selection, explicit retry
        assert http.requested.wait(5)
        page.click('#tb-prefs')
        page.select_option(LANGUAGE, 'de')  # unsaved edit must survive the refresh
        http.release.set()
        page.wait_for_function("""async title =>
            (await (await fetch('lang.js')).text()).includes('ToolPreferences":"' + title + '"')""",
            arg=TITLE, polling=300)
        page.wait_for_timeout(1500)
        assert len(navigations) == 1 and page.input_value(LANGUAGE) == 'de'
        page.click('#prefs-cancel')
        translated(page)
        assert len(navigations) == 2 and cache.read_bytes() == TABLE
        assert http.requests == ['/hi.lng'] * 3
        print('Retry installed the same-code refresh, leaving unsaved edits intact.', flush=True)


def all_languages(binary, browser, profile, http):
    init_profile(profile)
    registry = (ROOT / 'crates/frontend/src/lang/mod.rs').read_text(encoding='utf-8')
    downloads = set(re.findall(r'downloaded!\("([^"]+)"', registry))
    rtl = set(re.findall(r'!\("([^"]+)", "[^"]+", rtl\)', registry))
    tables = {p.stem: p.read_bytes() for p in (ROOT / 'crates/frontend/lang').glob('*.lng')}
    http.tables = {f'/{code}.lng': tables[code] for code in downloads}
    http.release.set()
    with session(binary, browser, profile, http) as (page, _):
        page.click('#tb-prefs')
        page.wait_for_selector(LANGUAGE)
        codes = page.locator(LANGUAGE + ' option').evaluate_all('opts => opts.map(o => o.value)')
        assert sorted(codes) == ['', *sorted(tables)], codes
        assert page.input_value(LANGUAGE) == 'en'
        for code in sorted(tables.keys() - {'en'}) + ['en']:
            page.select_option(LANGUAGE, code)
            page.click('#prefs-apply')
            direction = 'rtl' if code in rtl else 'ltr'
            page.wait_for_selector(f'html[lang="{code}"][dir="{direction}"] #tree .item')
            page.click('#tb-prefs')
            assert page.input_value(LANGUAGE) == code, code
            if code in downloads:
                assert (profile / 'lang' / f'{code}.lng').read_bytes() == tables[code], code
        assert sorted(http.requests) == sorted(http.tables), http.requests
        print(f'Selected {len(tables)} languages, fetched {len(downloads)} tables and checked text direction.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/debug/rookparcel-nox')
    parser.add_argument('--chrome', action='store_true')
    parser.add_argument('--all-languages', action='store_true')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work, mirror() as http, sync_playwright() as pw:
        browser = pw.chromium.launch(channel='chrome' if args.chrome else None, args=['--mute-audio'])
        exercise(args.binary, browser, Path(work), http)
        if args.all_languages:
            with tempfile.TemporaryDirectory() as fresh, mirror() as local:
                all_languages(args.binary, browser, Path(fresh), local)
        browser.close()


if __name__ == '__main__':
    main()

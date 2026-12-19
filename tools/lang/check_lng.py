#!/usr/bin/env python3
"""Checks a translated string table (crates/frontend/lang/<code>.lng) against en.lng.

The same rules as the Rust tests in crates/frontend/src/lang/mod.rs, so a translator (or a
translation worker) can check one file without building or registering it:

    python3 tools/lang/check_lng.py crates/frontend/lang/hi.lng [--help-required]

Checks: every English key once, no unknown keys (with --strict-order, in en.lng's order); placeholders,
line breaks and the mnemonic (`&`) as in English; the mnemonic on a letter or digit; no
spaces around a text; a colon and an ellipsis kept; the Preferences pages' and the main menu
bar's access keys distinct; help texts without `&` or placeholders. Prints each problem and
exits 1 when there is one.
"""

import argparse
import os
import re
import sys
import unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
LANG_DIR = os.path.join(HERE, '..', '..', 'crates', 'frontend', 'lang')
PLACEHOLDER = re.compile(r'\{([a-z0-9_]+)\}')

# Menus whose items must not share an access key (the main menu bar on Windows and GTK).
MENUS = {
    'menu bar': ['MenuFile', 'MenuOptions', 'MenuHelp'],
    'File': ['MenuAddTorrent', 'MenuAddUrl', 'MenuCreate', 'MenuBackup', 'MenuProfiles',
             'MenuConnectRemote', 'MenuLock', 'MenuExit'],
    'File > Export/Import': ['MenuExportBackup', 'MenuImportBackup', 'MenuImportQbt',
                             'MenuImportUt'],
    # The tray menu (with Show or Hide) and the torrent menu's Bandwidth submenu share items
    # with the File menu (test the_tray_and_file_menus_have_a_letter_per_item).
    'tray (Show)': ['MenuShow', 'MenuAddTorrent', 'MenuAddUrl', 'MenuStartAll', 'MenuStopAll',
                    'MenuSetDownLimit', 'MenuSetUpLimit', 'MenuLock', 'MenuExit'],
    'tray (Hide)': ['MenuHide', 'MenuAddTorrent', 'MenuAddUrl', 'MenuStartAll', 'MenuStopAll',
                    'MenuSetDownLimit', 'MenuSetUpLimit', 'MenuLock', 'MenuExit'],
    'Bandwidth': ['MenuSetDownLimit', 'MenuSetUpLimit'],
    'Options': ['MenuPreferences', 'MenuSetupGuide', 'MenuRss', 'MenuShowToolbar',
                'MenuShowDetails', 'MenuShowStatus', 'MenuShowTree', 'MenuColumns',
                'MenuAutoShutdown', 'MenuCloseToTray', 'MenuMinimizeToTray'],
    'Help': ['MenuWebsite', 'MenuCheckUpdates', 'MenuStatistics', 'MenuWhatsNew', 'MenuDonate',
             'MenuAbout', 'MenuNotices'],
}


def unescape(s):
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c == '\\' and i + 1 < len(s):
            n = s[i + 1]
            out.append({'n': '\n', 't': '\t'}.get(n, n))
            i += 2
        else:
            out.append(c)
            i += 1
    return ''.join(out)


def parse(path):
    """(key, text) pairs in file order, and the problems of the file's shape."""
    pairs, problems = [], []
    with open(path, encoding='utf-8') as f:
        for n, line in enumerate(f.read().split('\n'), 1):
            line = line.lstrip('\ufeff')
            if not line.strip() or line.startswith('#'):
                continue
            if '=' not in line:
                problems.append('line {}: no "=": {!r}'.format(n, line[:60]))
                continue
            key, text = line.split('=', 1)
            pairs.append((key, unescape(text)))
    return pairs, problems


def mnemonic(text):
    """The character after the first single `&`, or None."""
    i = 0
    while i < len(text):
        if text[i] == '&':
            if i + 1 < len(text) and text[i + 1] == '&':
                i += 2
                continue
            return text[i + 1] if i + 1 < len(text) else ''
        i += 1
    return None


def is_alnum(c):
    return bool(c) and (c.isalnum() or unicodedata.category(c) in ('Mn', 'Mc'))


def family(key):
    """The Preferences page of a `Pref<Page>...` key (as `a_pages_access_keys_differ`)."""
    if not key.startswith('Pref'):
        return None
    rest = key[4:]
    for i, c in enumerate(rest):
        if i > 0 and c.isupper():
            return rest[:i]
    return rest


def check(path, help_required=False, strict_order=False):
    en_pairs, _ = parse(os.path.join(LANG_DIR, 'en.lng'))
    en = dict(en_pairs)
    order = [k for k, _ in en_pairs]
    pairs, problems = parse(path)
    seen = {}
    for k, t in pairs:
        if k in seen:
            problems.append('{}: given twice'.format(k))
        seen[k] = t
        if k not in en:
            problems.append('{}: not an English key'.format(k))
    missing = [k for k in order if k not in seen and (help_required or not k.startswith('help.'))]
    if missing:
        problems.append('missing {} keys: {}'.format(len(missing), ', '.join(missing[:20])))
    got_order = [k for k, _ in pairs if k in en]
    if strict_order and got_order != [k for k in order if k in seen]:
        problems.append('keys are not in en.lng\'s order')
    for k, t in seen.items():
        if k not in en:
            continue
        e = en[k]
        if t.strip() != t or not t:
            problems.append('{}: empty, or spaces around it'.format(k))
        if sorted(PLACEHOLDER.findall(t)) != sorted(PLACEHOLDER.findall(e)):
            problems.append('{}: placeholders {} (English {})'.format(
                k, sorted(PLACEHOLDER.findall(t)), sorted(PLACEHOLDER.findall(e))))
        if t.count('\n') != e.count('\n'):
            problems.append('{}: {} line breaks (English {})'.format(k, t.count('\n'), e.count('\n')))
        if k.startswith('help.'):
            if '&' in t:
                problems.append('{}: a help text has no "&"'.format(k))
            continue
        me, mt = mnemonic(e), mnemonic(t)
        if (me is None) != (mt is None):
            problems.append('{}: mnemonic "&" {} (English {})'.format(
                k, 'missing' if mt is None else 'added', e))
        elif mt is not None and not is_alnum(mt):
            problems.append('{}: "&" must mark a letter or digit: {!r}'.format(k, t))
        if re.search(r'(:|\uff1a|\.\.\.|\u2026)\s*\(&', t):
            problems.append('{}: the bracketed access key goes before the ":" or "...": {!r}'.format(k, t))
        if re.search(r'\(&(?![A-Za-z0-9]\))[^&]', t):
            problems.append('{}: a bracketed access key is one ASCII letter or digit, "(&F)": {!r}'.format(k, t))
        if e.endswith(':') and not (t.endswith(':') or t.endswith('\uff1a')):
            problems.append('{}: must end with ":" like the English'.format(k))
        if e.endswith('...') and not (t.endswith('...') or t.endswith('\u2026')):
            problems.append('{}: must end with "..." like the English'.format(k))
    # access keys: one per Preferences page, one per menu
    groups = {}
    for k in order:
        f = family(k)
        if f and k in seen:
            groups.setdefault('Preferences page ' + f, []).append(k)
    groups.update({'menu ' + n: [k for k in ks if k in seen] for n, ks in MENUS.items()})
    for name, keys in groups.items():
        taken = {}
        for k in keys:
            m = mnemonic(seen[k])
            if not m:
                continue
            m = m.lower()
            if m in taken:
                problems.append('{}: {} and {} share the access key {!r}'.format(name, taken[m], k, m))
            taken[m] = k
    return problems


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('files', nargs='+')
    ap.add_argument('--help-required', action='store_true',
                    help='every help.<Key> line must be translated too')
    ap.add_argument('--strict-order', action='store_true',
                    help='the keys must follow en.lng\'s order (new tables)')
    a = ap.parse_args()
    bad = 0
    for path in a.files:
        problems = check(path, a.help_required, a.strict_order)
        for p in problems:
            print('{}: {}'.format(os.path.basename(path), p))
        if not problems:
            print('{}: ok'.format(os.path.basename(path)))
        bad += bool(problems)
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()

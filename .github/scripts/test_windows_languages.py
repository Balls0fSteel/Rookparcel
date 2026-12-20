"""Check Windows language metadata against the app tables without an SDK."""

import csv
from pathlib import Path
import re
import unittest
import xml.etree.ElementTree as ET


ROOT = Path(__file__).resolve().parents[2]
MSIX = ROOT / 'packaging/msix'
NSIS = ROOT / 'packaging/windows'


class Languages(unittest.TestCase):
    def test_store_languages(self):
        names = {'en': 'en-US', 'az': 'az-Latn', 'sr': 'sr-Cyrl'}
        tables = [names.get(p.stem, p.stem) for p in (ROOT / 'crates/frontend/lang').glob('*.lng')]
        manifest = ET.parse(MSIX / 'AppxManifest.xml')
        resources = [e.attrib['Language'] for e in manifest.findall('./{*}Resources/{*}Resource')]
        self.assertEqual(resources[0], 'en-US')
        self.assertCountEqual(resources, tables)
        # The English copy is in listing/README.md.
        with (MSIX / 'listing/descriptions.csv').open(encoding='utf-8', newline='') as f:
            rows = list(csv.DictReader(f))
        self.assertCountEqual([row['Language'] for row in rows], resources[1:])
        for row in rows:
            self.assertTrue(row['Description'].strip(), row['Language'])

    def test_installer_strings(self):
        # NSIS supports only a subset. Each loaded language needs every custom string.
        script = (NSIS / 'rookparcel.nsi').read_text(encoding='utf-8')
        languages = re.findall(r'^!insertmacro MUI_LANGUAGE "([^"]+)"', script, re.M)
        self.assertEqual(languages[0], 'English')
        self.assertEqual(len(languages), len(set(languages)))
        strings = (NSIS / 'strings.nsh').read_text(encoding='utf-8')
        pairs = re.findall(r'^LangString (\w+) \$\{LANG_(\w+)\} ".+"$', strings, re.M)
        keys = {key for key, language in pairs if language == 'ENGLISH'}
        self.assertTrue(keys)
        self.assertCountEqual(pairs, [(key, name.upper()) for name in languages for key in keys])


if __name__ == '__main__':
    unittest.main()

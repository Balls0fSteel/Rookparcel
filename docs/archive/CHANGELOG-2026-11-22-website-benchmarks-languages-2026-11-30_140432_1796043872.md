# Changelog, 2026-11-22 (the website's benchmarks and languages)

Moved verbatim from the root changelog on 2026-11-30_140432_1796043872.

## 2026-11-22_210021_1795377621: the website's benchmarks now show the Hetzner run

- **On the owner's word** ("update the benchmark on the site if you still have the VPS run results"): `site/benchmarks.html` filled with `summarize.py --fill` from the 2026-11-19 Hetzner CCX23 run, which replaces the 2026-11-11 VM run. The Rookparcel there was built from source (a 1.2.70 pre-release and the 1.2.69 tag), not a published tarball, and the page says so; 1.2.76 is not measured yet. Prose rechecked against the numbers: "Since 1.0.1" became "Against the previous release" (the older history points at BENCHMARKS.md), the method names the server, and a new limit says Rookparcel's download CPU depends on SHA extensions (about twice the others' on the Xeon run). Site tests pass.

## 2026-11-22_224500_1795383900: the website in French, Spanish, German and Hungarian; the user guide linked

- **Guide:** every page's toolbar has **Guide**, the wiki (each language's own wiki home); the Docs page opens with the user guide and its main pages instead of "a user guide is planned"; the FAQ's Windows search guide link goes to the wiki.
- **Languages:** `site/fr|es|de|hu/` hold translated `index`, `download`, `install`, `faq`, `docs` and `donate` (eight Sonnet agents, two per language; UI names from the app's `.lng` tables); News, Benchmarks and 404 stay English and are linked with `hreflang="en"`. A language list in the top bar (`<!-- build:langs -->`) links the same page in each language, `<!-- build:alternates -->` adds `hreflang` links. The texts `build.py` writes go through `t()` with `site/i18n/<code>.json` (91 strings, dates per language); a test checks each table against `all_strings()`. `install.js` reads its button texts from `data-*` on `#guide`. Docs in WEBSITE.md "Languages".
- **Checked:** 41 site tests, the build's link check (every local link, image and anchor in all five languages) with no warning, and the French install guide at phone width.

# Search pages and current benchmarks

Help people comparing BitTorrent clients decide whether to switch and find instructions in their own language. The [guide index](https://balls0fsteel.github.io/Rookparcel/guides.html) groups questions about choosing a client, migration and setup.

## Publication checklist

- [x] Retain the seven existing topic URLs per language. Add a Transmission comparison and a guide index in English, German, Spanish, French and Hungarian.
- [x] Link the 40 topic pages from the five indexes and homepages. Link back from each topic and connect the indexes to the README and documentation.
- [x] Build self-referencing canonical URLs, reciprocal language links and a [sitemap](https://balls0fsteel.github.io/Rookparcel/sitemap.xml) with all 78 public pages. Keep the error page out.
- [x] Verify every transfer and restored count on a dedicated Linux server. Remove the server and key.
- [x] Refresh the qBittorrent comparison and retain the five-client results separately.
- [x] Validate search metadata, local links, phone and desktop layouts and the updater manifest.

## Results

The January Linux runs pair Rookparcel 1.3.78 with qBittorrent 5.1.4. All ten downloads matched the source, and all six library runs restored the full list. The temporary server and SSH key were deleted and their removal verified. The Transmission page uses the November 2026 dataset throughout so both clients ran on the same host.

The strict build and 52 tests passed. Headless Chrome checked 224 layouts including a 320-pixel phone and dark mode without JavaScript. Long Docker commands now wrap on small screens. The update manifest matched the previous build.

## How to assess the pages

1. After deployment, submit the sitemap in a verified Search Console property. Inspect a comparison URL and a non-English counterpart to see whether Google chose the intended canonical URL.
2. Once there are four weeks of data, group impressions, clicks and click-through rate by language and topic. Compare existing URLs with their previous four weeks. Use the first period as the baseline for new pages.
3. Compare overall trends with release downloads and Store acquisitions. These totals cannot attribute installs to individual pages. The site adds no tracking scripts or cookies.
4. Improve a title or opening answer when queries show that a page misses the question. Add another page only for a distinct need with evidence, such as a reproducible test or a working migration path. Keep [the build instructions](../../WEBSITE.md) and [benchmark methods](../../BENCHMARKS.md) current.

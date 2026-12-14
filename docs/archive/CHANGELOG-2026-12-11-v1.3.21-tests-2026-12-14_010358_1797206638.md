## 2026-12-11_220225_1797022945: 1.3.21, the release is 1.3.21: a language test raced the others on CI

- **Found by CI on `main` (Windows):** 15 Win32 tests failed with texts in Czech, Danish,
  Hungarian and others: two tests that walk every language (Expand / Collapse All in the Add
  window, Preferences' When Adding group; 1.3.11-1.3.12) switched the process's language while
  the other tests ran beside them. The VM runs had used one thread, which hid it.
- **Fixed:** `lang::for_this_thread` gives one thread its own language (the texts, the help,
  the code and right to left), and the two tests use it; a test checks that other threads keep
  theirs. Win32 226 passed twice in parallel on the Windows VM.
- **Release:** the version is 1.3.21; notes (`docs/releases/1.3.21.md`), Flatpak metainfo,
  README and the wiki's version lines follow. Everything in the 1.3.20 entry stands.

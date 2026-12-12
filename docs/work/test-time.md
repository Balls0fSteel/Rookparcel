# Test time investigation

Goal: shorten the edit-to-result cycle while retaining confidence in releases. Planning only. Test count alone cannot show where the time goes.

- [ ] Record the commit, machine, runner, cache state and commands. Compare a clean build, a repeat with no changes and a small edit to one GUI. Repeat each case and report median and range. Separate compilation and linking, runner startup, fixture setup, test execution and teardown.
- [ ] Use nextest timings and CI job logs to rank suites by wall time on the critical path and by total CPU time. Include retries, serial groups and repeated platform jobs. Compare against Cargo for small tests where process startup might dominate. Keep the fake IGD isolation in place.
- [ ] Profile native and Web UI checks separately. Time application launch, window creation, event waits, profile and torrent fixtures, screenshots and shutdown. Look for fixed sleeps, repeated launches and assertions already covered by the shared frontend. Identify what only the real widget, keyboard handling, DPI, locale or platform integration can catch.
- [ ] Map each expensive candidate to the regression it protects. Try one change at a time, starting with event-based waits with deadlines, cheaper fixtures or shared model tests with focused native smoke tests. Check isolation by varying order and repeating runs. Keep cases that catch different failures.
- [ ] Compare focused local checks, pull request checks and the full release matrix on representative changes. Document when each runs and where every check still runs. Keep full coverage during the experiment. No removals or CI changes in this planning task.

Done when a before/after table shows time saved and variance per workflow, flake rates, and evidence that representative known regressions still fail. Recommend only reproducible wins with no loss of unique coverage. Record a no-change conclusion if the evidence supports it.

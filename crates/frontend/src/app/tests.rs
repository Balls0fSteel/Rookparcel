//! `Core` on a mock session: alerts made up here go through [`Core::handle_alerts`], and the
//! engine's own (adds, flags, queue moves) come back through [`Core::on_alerts`].

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rookparcel_core::{
    Alert, InfoHashes, MockConfig, Session, SessionStats, Settings, Sha1Hash, TorrentFlags, TorrentId,
    TorrentState, TorrentStatus,
};

use super::*;
use crate::add::AddChoice;
use crate::scheduler::Mode;
use crate::seeding::SeedGoal;

/// A folder of the test's own.
fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rookparcel-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Monday 2026-11-02 12:00 UTC.
const NOON: i64 = 1_793_966_400;

struct Setup {
    prefs: Prefs,
    options: Options,
    mock: MockConfig,
    remote: Option<Remote>,
    demo: bool,
    /// Files put in the settings folder before the start.
    files: Vec<(&'static str, Vec<u8>)>,
}

impl Setup {
    fn new() -> Setup {
        let prefs = Prefs::default();
        let options = Options::load(&prefs, "/dl");
        Setup { prefs, options, mock: MockConfig::default(), remote: None, demo: false, files: Vec::new() }
    }

    fn start(self, name: &str) -> Core {
        let dir = temp(name);
        for (file, bytes) in &self.files {
            std::fs::write(dir.join(file), bytes).unwrap();
        }
        let settings = Settings { tick_interval: 50, ..self.options.settings.clone() };
        let session = Session::start_mock(settings, self.mock);
        Core::start(Start {
            session,
            remote: self.remote,
            prefs: self.prefs,
            options: self.options,
            dirs: Dirs { config: dir.clone(), settings: dir.clone(), data: dir.clone(), root: dir },
            wake: Arc::new(|_| {}),
            clock: Arc::new(|| Some((NOON, 0))),
            updates: false,
            demo: self.demo,
        })
    }
}

fn hash(n: u8) -> InfoHashes {
    InfoHashes::v1(Sha1Hash([n; 20]))
}

/// A torrent's status as a made-up `StateUpdate` carries it.
fn status(id: u64, n: u8, name: &str, finished: bool) -> TorrentStatus {
    TorrentStatus {
        id: TorrentId::from_raw(id),
        info_hashes: hash(n),
        name: name.to_owned(),
        is_finished: finished,
        is_seeding: finished,
        state: if finished { TorrentState::Seeding } else { TorrentState::Downloading },
        flags: TorrentFlags::AUTO_MANAGED,
        ..TorrentStatus::default()
    }
}

/// A `.torrent` of 4 GiB (it never finishes in a test), named `name`.
fn torrent(name: &str) -> Vec<u8> {
    // 256 pieces of 16 MiB
    let mut b = format!(
        "d4:infod6:lengthi4294967296e4:name{}:{name}12:piece lengthi16777216e6:pieces5120:",
        name.len()
    )
    .into_bytes();
    b.extend([b'a'; 5120]);
    b.extend(b"ee");
    b
}

/// Asks the engine for the torrents' state and drains the alerts until `done` holds.
fn pump(core: &mut Core, what: &str, mut done: impl FnMut(&Core) -> bool) -> Events {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut all = Events::default();
    loop {
        core.handle.post_torrent_updates();
        std::thread::sleep(Duration::from_millis(20));
        all.merge(core.on_alerts());
        if done(core) {
            return all;
        }
        assert!(Instant::now() < deadline, "waited in vain for {what}");
    }
}

fn logged(core: &Core, text: &str) -> bool {
    core.detail().log.iter().any(|l| l.contains(text))
}

fn choice() -> AddChoice {
    AddChoice {
        save_path: "/dl".into(),
        name: None,
        file_priorities: Vec::new(),
        start: true,
        skip_hash_check: false,
        top_of_queue: false,
        label: String::new(),
        sequential: false,
        first_last: false,
    }
}

#[test]
fn first_sight_takes_the_label_and_pause_mark_from_the_preferences() {
    let mut s = Setup::new();
    let key = hash(1).key_hex();
    s.prefs.set(&format!("torrent.{key}.label"), "Linux");
    s.prefs.set_bool(&format!("torrent.{key}.paused"), true);
    let mut core = s.start("first-sight");
    core.handle_alerts(vec![Alert::StateUpdate(vec![status(1, 1, "a", false), status(2, 2, "b", false)])]);
    let ev = core.events();
    assert!(ev.rows && ev.view && ev.sidebar);
    let (a, b) = (TorrentId::from_raw(1), TorrentId::from_raw(2));
    assert_eq!(core.list().extra(a).label, "Linux");
    assert!(core.list().extra(a).user_paused);
    assert_eq!(core.list().extra(b).label, "");
    assert!(!core.list().extra(b).user_paused);
    assert_eq!(core.labels(), ["Linux"]);
    // only at first sight: a label changed meanwhile stays
    core.set_label(&[a], "Other");
    core.handle_alerts(vec![Alert::StateUpdate(vec![status(1, 1, "a", false)])]);
    assert_eq!(core.list().extra(a).label, "Other");
    assert_eq!(core.prefs().get(&format!("torrent.{key}.label")), Some("Other"));
    // Pause marks it, Start clears it
    core.torrent_action(TorrentAction::Pause, &[b]);
    assert!(core.prefs().get_bool(&format!("torrent.{}.paused", hash(2).key_hex()), false));
    core.torrent_action(TorrentAction::Start, &[b]);
    assert!(core.prefs().get(&format!("torrent.{}.paused", hash(2).key_hex())).is_none());
}

/// Recheck of a paused torrent starts it (the engine checks only a running torrent), so its
/// Pause mark goes as with Start; a running torrent's mark is not touched.
#[test]
fn recheck_starts_a_stopped_torrent() {
    let mut core = Setup::new().start("recheck");
    let mut paused = status(4, 4, "d", false);
    paused.flags = TorrentFlags::PAUSED;
    core.handle_alerts(vec![Alert::StateUpdate(vec![paused, status(5, 5, "e", false)])]);
    let (d, e) = (TorrentId::from_raw(4), TorrentId::from_raw(5));
    let key = |n| format!("torrent.{}.paused", hash(n).key_hex());
    core.torrent_action(TorrentAction::Pause, &[d]);
    assert!(core.prefs().get_bool(&key(4), false));
    core.torrent_action(TorrentAction::Recheck, &[d, e]);
    assert!(core.prefs().get(&key(4)).is_none(), "the stopped one was started");
    assert!(!core.list().extra(d).user_paused);
    assert!(!core.list().extra(e).user_paused);
}

#[test]
fn a_removed_torrent_takes_its_preferences_along() {
    let mut s = Setup::new();
    let key = hash(3).key_hex();
    s.prefs.set(&format!("torrent.{key}.label"), "x");
    s.prefs.set_bool(&format!("torrent.{key}.paused"), true);
    let mut core = s.start("removed");
    let id = TorrentId::from_raw(3);
    core.handle_alerts(vec![Alert::StateUpdate(vec![status(3, 3, "c", false)])]);
    core.select(&[id]);
    assert_eq!(core.detail().id, Some(id));
    core.handle_alerts(vec![Alert::TorrentRemoved { id, info_hashes: hash(3) }]);
    assert!(core.list().get(id).is_none());
    assert!(core.prefs().get(&format!("torrent.{key}.label")).is_none());
    assert!(core.prefs().get(&format!("torrent.{key}.paused")).is_none());
    assert_eq!(core.detail().id, None);
    assert!(core.events().view);
}

/// D76: the known tags at start, a torrent's tags at its first sight, the Tags menu's commands,
/// and the torrent's key leaving with it while its tags stay known.
#[test]
fn tags_through_the_preferences_and_the_menu() {
    let mut s = Setup::new();
    let (k1, k2) = (hash(7).key_hex(), hash(8).key_hex());
    s.prefs.set("tags.list", "unused");
    s.prefs.set(&format!("torrent.{k1}.tags"), "tv,Movies");
    let mut core = s.start("tags");
    assert_eq!(core.tags(), ["unused"]);
    core.handle_alerts(vec![Alert::StateUpdate(vec![status(7, 7, "a", false), status(8, 8, "b", false)])]);
    let (a, b) = (TorrentId::from_raw(7), TorrentId::from_raw(8));
    assert_eq!(core.list().tags_of(a), ["Movies", "tv"]);
    assert_eq!(core.tags(), ["Movies", "tv", "unused"]);
    assert_eq!(core.prefs().get("tags.list"), Some("Movies,tv,unused"));
    assert!(core.events().sidebar);

    // Tags ▸'s items one by one, by their place among the known tags
    use crate::tags::TagState;
    let items: Vec<Option<TagState>> = (0..4).map(|i| core.tag_state(&[a, b], i)).collect();
    assert_eq!(items, [Some(TagState::Mixed), Some(TagState::Mixed), Some(TagState::Off), None]);
    assert_eq!(core.tag_state(&[a], 1), Some(TagState::On));
    assert!(core.can_clear_tags(&[a, b]));
    assert!(!core.can_clear_tags(&[b]));
    core.toggle_tag(&[a, b], "tv");
    assert_eq!(core.list().tags_of(b), ["tv"]);
    assert_eq!(core.prefs().get(&format!("torrent.{k2}.tags")), Some("tv"));
    core.toggle_tag(&[a, b], "tv");
    assert!(core.list().tags_of(b).is_empty());
    assert_eq!(core.create_tag(&[b], " new "), Ok("new".to_owned()));
    assert_eq!(core.create_tag(&[], "a,b"), Err(crate::tags::TagError::Invalid));
    assert_eq!(core.list().tags_of(b), ["new"]);
    core.add_tag(&[a], "unused").unwrap();
    core.remove_tag(&[a], "Movies");
    assert_eq!(core.list().tags_of(a), ["unused"]);
    core.clear_tags(&[a]);
    assert!(core.prefs().get(&format!("torrent.{k1}.tags")).is_none());
    // Delete Tag from the sidebar, while the list shows it
    core.show_torrents(crate::model::Filter::Tag("new".into()));
    assert!(core.delete_tag("new"));
    assert!(core.list().tags_of(b).is_empty());
    assert_eq!(core.list().filter(), &crate::model::Filter::Category(crate::status::Category::All));
    assert_eq!(core.prefs().get("tags.list"), Some("Movies,tv,unused"));

    // removed: its key goes, the tags stay known
    core.add_tag(&[b], "tv").unwrap();
    core.handle_alerts(vec![Alert::TorrentRemoved { id: b, info_hashes: hash(8) }]);
    assert!(core.prefs().get(&format!("torrent.{k2}.tags")).is_none());
    assert!(core.tags().contains(&"tv".to_owned()));
}

#[test]
fn only_a_download_seen_running_is_reported_completed() {
    let mut core = Setup::new().start("finished");
    let (dl, seed) = (TorrentId::from_raw(4), TorrentId::from_raw(5));
    core.handle_alerts(vec![Alert::StateUpdate(vec![
        status(4, 4, "download", false),
        status(5, 5, "seed", true),
    ])]);
    core.events();
    core.handle_alerts(vec![Alert::TorrentFinished { id: dl }, Alert::TorrentFinished { id: seed }]);
    let ev = core.events();
    assert_eq!(ev.completed, ["download"]);
    assert!(logged(&core, &tr!(LogFinished, name = "seed")));
    // once
    core.handle_alerts(vec![Alert::TorrentFinished { id: dl }]);
    assert!(core.events().completed.is_empty());
    // without "Show balloon notifications" nothing is reported
    core.prefs_mut().set_bool("ui.balloons", false);
    core.handle_alerts(vec![Alert::StateUpdate(vec![status(6, 6, "quiet", false)])]);
    core.handle_alerts(vec![Alert::TorrentFinished { id: TorrentId::from_raw(6) }]);
    assert!(core.events().completed.is_empty());
}

#[test]
fn add_to_top_of_queue_moves_it_once_added() {
    let mut core = Setup::new().start("top");
    for name in ["one", "two"] {
        match core.add_file(torrent(name)) {
            AddStep::Dialog(r) => assert!(core.finish_add(r, Some(choice())).is_none()),
            other => panic!("{other:?}"),
        }
    }
    pump(&mut core, "two torrents", |c| c.list().len() == 2);
    let AddStep::Dialog(r) = core.add_file(torrent("three")) else { panic!("no dialog") };
    assert!(!r.is_magnet());
    assert_eq!(r.name(), "three");
    let key = r.key.clone();
    core.finish_add(r, Some(AddChoice { top_of_queue: true, label: "L".into(), ..choice() }));
    pump(&mut core, "the third at the top", |c| {
        c.list()
            .ids()
            .filter_map(|id| c.list().get(id))
            .any(|s| s.name == "three" && s.queue_position == Some(0))
    });
    let id = core.list().ids().find(|&id| core.list().get(id).unwrap().name == "three").unwrap();
    assert_eq!(core.list().extra(id).label, "L");
    assert!(logged(&core, &tr!(LogAdded, name = "three")));
    assert!(core.queue_top.is_empty());
    // the same torrent again is refused
    match core.add_file(torrent("three")) {
        AddStep::AlreadyInList(name) => assert_eq!(name, "three"),
        other => panic!("{other:?}"),
    }
    assert!(core.prefs().get(&format!("torrent.{key}.label")).is_some());
}

#[test]
fn a_magnet_waits_for_its_metadata_then_opens_its_dialog() {
    let mut core = Setup::new().start("magnet");
    let hex = "0123456789abcdef0123456789abcdef01234567";
    let step = core.add_url(&format!("  magnet:?xt=urn:btih:{hex}  "));
    assert!(matches!(step, AddStep::Awaiting), "{step:?}");
    assert_eq!(core.prefs().get(&format!("torrent.{hex}.awaiting")), Some("/dl"));
    assert!(core.next_magnet_dialog().is_none());
    let ev = pump(&mut core, "the metadata", |c| !c.awaiting.ready().is_empty());
    assert!(ev.magnet_ready);
    let r = core.next_magnet_dialog().expect("a dialog");
    assert!(r.is_magnet() && r.setup.in_session);
    assert_eq!(r.key, hex);
    // one at a time
    assert!(core.next_magnet_dialog().is_none());
    assert!(core.finish_magnet(r, Some(AddChoice { label: "M".into(), ..choice() })).is_none());
    assert!(core.prefs().get(&format!("torrent.{hex}.awaiting")).is_none());
    assert_eq!(core.prefs().get(&format!("torrent.{hex}.label")), Some("M"));
    pump(&mut core, "the magnet out of upload mode", |c| {
        c.list().ids().filter_map(|id| c.list().get(id)).any(|s| !s.flags.contains(TorrentFlags::UPLOAD_MODE))
    });
    // in the list now: the link again is refused, and text that is no link is an error
    assert!(matches!(core.add_magnet(format!("magnet:?xt=urn:btih:{hex}")), AddStep::AlreadyInList(_)));
    assert!(matches!(core.add_url("ftp://x"), AddStep::Error(_, d) if d == "ftp://x"));
    assert!(matches!(core.add_url("  "), AddStep::Nothing));
}

/// Run Program's "added" program (D67) for magnets through the Add dialog: once the metadata
/// came and the dialog's OK, never before, and never for a cancelled dialog; a `.torrent` added
/// without the dialog runs it at its first status, as before.
#[test]
fn the_added_program_runs_for_a_magnet_after_its_dialogs_ok_only() {
    const PROGRAM: &str = "/nonexistent/rp-added";
    let mut s = Setup::new();
    s.options.gui.run_added_on = true;
    s.options.gui.run_added = format!("{PROGRAM} %N");
    let mut core = s.start("run-added-magnet");
    // the program cannot start: the Logger says so, once per run
    let ran =
        |c: &Core| c.detail().log.iter().filter(|l| l.contains(&format!("cannot start {PROGRAM}"))).count();
    let some_updates = |core: &mut Core| {
        let mut n = 0;
        pump(core, "a few updates", |_| {
            n += 1;
            n > 10
        });
    };
    let (cancelled, ok) =
        ("00000000000000000000000000000000000000aa", "11111111111111111111111111111111111111bb");
    for hex in [cancelled, ok] {
        assert!(matches!(core.add_url(&format!("magnet:?xt=urn:btih:{hex}")), AddStep::Awaiting));
    }
    pump(&mut core, "both metadata", |c| c.awaiting.ready().len() == 2);
    some_updates(&mut core);
    assert_eq!(ran(&core), 0, "not before the dialog");
    // the first dialog (in info-hash order) cancelled: removed, nothing runs
    let r = core.next_magnet_dialog().expect("a dialog");
    assert_eq!(r.key, cancelled);
    let r = core.finish_magnet(r, None).expect("the next dialog");
    assert_eq!(r.key, ok);
    pump(&mut core, "the cancelled one removed", |c| c.list().len() == 1);
    some_updates(&mut core);
    assert_eq!(ran(&core), 0, "neither cancelled nor while a dialog is open");
    // OK: it runs, once
    assert!(core.finish_magnet(r, Some(choice())).is_none());
    pump(&mut core, "the added program", |c| ran(c) == 1);
    some_updates(&mut core);
    assert_eq!(ran(&core), 1);

    // a `.torrent` without the dialog: at once
    let mut o = core.options();
    o.gui.show_add_dialog = false;
    (o.gui.run_added_on, o.gui.run_added) = (true, format!("{PROGRAM} %N"));
    core.apply_options(&o);
    assert!(matches!(core.add_file(torrent("plain")), AddStep::Added));
    pump(&mut core, "the added program for the file", |c| ran(c) == 2);
}

#[test]
fn seeding_only_hours_put_every_torrent_in_upload_mode() {
    let mut s = Setup::new();
    s.options.gui.schedule.enabled = true;
    s.options.gui.schedule.table = [Mode::SeedOnly; crate::scheduler::CELLS];
    s.mock.initial_torrents = 3;
    let mut core = s.start("seed-only");
    pump(&mut core, "the torrents", |c| c.list().len() == 3);
    let ev = core.tick(Instant::now());
    assert_eq!(core.scheduler.mode(), Mode::SeedOnly);
    assert!(ev.status);
    assert!(core.status_bar().net.ends_with(&format!(" | {}", tr!(SchedStatusSeedingOnly))));
    assert!(logged(&core, &tr!(LogScheduler, mode = Mode::SeedOnly.label())));
    let upload_mode = |c: &Core| {
        c.list().len() == 4
            && c.list().ids().all(|id| c.list().get(id).unwrap().flags.contains(TorrentFlags::UPLOAD_MODE))
    };
    // a torrent added now joins in upload mode too
    core.prefs_mut().set_bool("ui.show_add_dialog", false);
    core.add_file(torrent("late"));
    pump(&mut core, "upload mode everywhere", upload_mode);
}

#[test]
fn a_seed_past_its_goal_is_stopped() {
    let mut s = Setup::new();
    s.options.gui.seed_ratio = 150;
    // the goal's box: off, as it is at first, the default goal does nothing
    s.options.gui.seed_limit_upload = true;
    let mut core = s.start("goal");
    let mut st = status(7, 7, "seed", true);
    st.all_time_upload = 300;
    st.all_time_download = 100;
    st.total_wanted_done = 100;
    core.handle_alerts(vec![Alert::StateUpdate(vec![st.clone()])]);
    let line = format!(
        "{} ({})",
        tr!(LogSeedingGoal, name = "seed", what = tr!(SeedingGoalStopped)),
        tr!(SeedingGoalRatio, ratio = "3.000", goal = "1.500")
    );
    assert!(logged(&core, &line), "the Logger says what was reached");
    let stops = |c: &Core| c.detail().log.iter().filter(|l| l.contains(&line)).count();
    assert_eq!(stops(&core), 1);
    // started again by the user, it seeds on: the goal acts on a torrent once
    core.handle_alerts(vec![Alert::StateUpdate(vec![st.clone()])]);
    assert_eq!(stops(&core), 1);
    // a goal changed since acts again
    let key = hash(7).key_hex();
    SeedGoal::store_override(core.prefs_mut(), &key, Some(SeedGoal { ratio_pct: 200, minutes: 0 }));
    core.handle_alerts(vec![Alert::StateUpdate(vec![st.clone()])]);
    assert!(logged(&core, &tr!(SeedingGoalRatio, ratio = "3.000", goal = "2.000")));
    // its own goal, higher, wins
    let mut other = status(8, 8, "own", true);
    other.all_time_upload = 300;
    other.all_time_download = 100;
    let key = hash(8).key_hex();
    SeedGoal::store_override(core.prefs_mut(), &key, Some(SeedGoal { ratio_pct: 500, minutes: 0 }));
    core.handle_alerts(vec![Alert::StateUpdate(vec![other])]);
    assert!(!logged(&core, &tr!(LogSeedingGoal, name = "own", what = tr!(SeedingGoalStopped))));
}

#[test]
fn applied_options_reach_every_torrent_the_ip_filter_and_the_scheduler() {
    let mut s = Setup::new();
    s.mock.initial_torrents = 2;
    let mut core = s.start("options");
    pump(&mut core, "the torrents", |c| c.list().len() == 2);
    let filter = core.dirs().settings.join("ipfilter.dat");
    std::fs::write(&filter, "1.2.3.0 - 1.2.3.255 , 000 , test\n").unwrap();
    // PEX off, the IP filter on, the scheduler's Off hours
    let mut o = core.options();
    assert!(o.gui.pex);
    o.gui.pex = false;
    o.gui.ip_filter = true;
    o.gui.schedule.enabled = true;
    o.gui.schedule.table = [Mode::Off; crate::scheduler::CELLS];
    o.gui.alternate_rows = !o.gui.alternate_rows;
    let ev = core.apply_options(&o);
    assert_eq!(ev.alternate_rows, Some(o.gui.alternate_rows));
    assert!(logged(&core, &tr!(LogIpFilterRules, count = 1, path = filter.display())));
    assert_eq!(core.scheduler.mode(), Mode::Off);
    assert!(core.status_bar().net.ends_with(tr!(SchedStatusOff)));
    assert_eq!(core.options(), o);
    pump(&mut core, "PEX off everywhere", |c| {
        c.list().ids().all(|id| c.list().get(id).unwrap().flags.contains(TorrentFlags::DISABLE_PEX))
    });
    // and back
    o.gui.pex = true;
    o.gui.ip_filter = false;
    o.gui.schedule.enabled = false;
    core.apply_options(&o);
    assert!(logged(&core, tr!(LogIpFilterOff)));
    assert_eq!(core.scheduler.mode(), Mode::Full);
    assert_eq!(core.status_bar().net, tr!(NetNoIncoming));
    pump(&mut core, "PEX on everywhere", |c| {
        c.list().ids().all(|id| !c.list().get(id).unwrap().flags.contains(TorrentFlags::DISABLE_PEX))
    });
    // nothing changed: the filter is not loaded again
    let lines = core.detail().log.len();
    core.apply_options(&o);
    assert_eq!(core.detail().log.len(), lines);
}

#[test]
fn the_typed_tracker_list_reaches_the_engine_but_not_a_server() {
    let (a, b) = ("udp://a.example:6969/announce", "https://b.example/announce");
    // set before the start: the engine has the list before anything is added
    let mut s = Setup::new();
    s.options.gui.trackers_append = true;
    s.options.gui.trackers_list = a.to_owned();
    let mut core = s.start("trackers");
    assert_eq!(core.extra_trackers(), [vec![a.to_owned()]]);
    assert_eq!(core.tracker_list_status(), "");
    // applied: at once, not at the next second; a repeated line is left out
    let mut o = core.options();
    o.gui.trackers_append = true;
    o.gui.trackers_list = format!("{a}\n\n{b}\n{a}");
    core.apply_options(&o);
    assert_eq!(core.extra_trackers(), [vec![a.to_owned()], vec![b.to_owned()]]);
    assert_eq!(core.options().gui.trackers_list, format!("{a}\n\n{b}"));
    // an address that is not https is never fetched, and the page says why
    o.gui.trackers_from_url = true;
    o.gui.trackers_url = "http://lists.example/t.txt".into();
    core.apply_options(&o);
    core.update_tracker_list();
    core.tick(Instant::now());
    assert_eq!(core.tracker_list_status(), tr!(TrackersStatusFailed, error = tr!(TrackersErrHttps)));
    assert_eq!(core.extra_trackers().len(), 2);
    // switched off: new downloads get nothing
    o.gui.trackers_append = false;
    core.apply_options(&o);
    assert!(core.extra_trackers().is_empty());

    // a demo fetches nothing: its list from the web is off, whatever the preferences say
    let mut s = Setup::new();
    s.demo = true;
    s.options.gui.trackers_append = true;
    s.options.gui.trackers_list = a.to_owned();
    s.options.gui.trackers_from_url = true;
    s.options.gui.trackers_url = "https://lists.example/t.txt".into();
    let mut core = s.start("trackers-demo");
    core.update_tracker_list();
    core.tick(Instant::now());
    assert_eq!(core.tracker_list_status(), "");
    assert_eq!(core.extra_trackers(), [vec![a.to_owned()]]);
    assert!(!core.dirs().settings.join(tracker_list::CACHE_FILE).exists());

    // a remote window: the server's own list applies, nothing is kept or sent here
    let mut s = Setup::new();
    s.remote = Some(Remote { label: "nas:8080".into(), whats_new_seen: String::new() });
    s.options.gui.trackers_append = true;
    s.options.gui.trackers_list = a.to_owned();
    let mut core = s.start("trackers-remote");
    let o = core.options();
    core.apply_options(&o);
    core.update_tracker_list();
    core.tick(Instant::now());
    assert!(core.extra_trackers().is_empty() && core.trackers.is_none());
    assert_eq!(core.tracker_list_status(), "");
}

#[test]
fn run_program_is_this_engines_only_and_takes_the_lines_in_force() {
    // (no program is started here: the line names none that exists, and no alert is pumped)
    let line = "/nonexistent/rookparcel-test-program --name=%N";
    let mut s = Setup::new();
    s.options.gui.run_finished_on = true;
    s.options.gui.run_finished = line.to_owned();
    let mut core = s.start("run");
    assert!(core.run.is_some() && core.run_enabled());
    // a line whose box is off is not in force
    let mut o = core.options();
    o.gui.run_finished_on = false;
    assert_eq!(crate::pref_pages::check(&o), Ok(()));
    core.apply_options(&o);
    assert!(core.run.is_some() && !core.run_enabled());
    o.gui.run_added_on = true;
    o.gui.run_added = line.to_owned();
    assert_eq!(crate::pref_pages::check(&o), Ok(()));
    core.apply_options(&o);
    assert!(core.run_enabled());
    assert_eq!(core.options().gui.run_commands(), (line, ""));
    // a line that cannot be split is refused by the Preferences, with its field; one that got
    // here anyway (a hand-edited settings file) is off
    o.gui.run_added = "\"/nonexistent/open quote %N".to_owned();
    let refused = crate::pref_pages::check(&o).unwrap_err();
    assert_eq!(refused.0, crate::pref_pages::RUN_ADDED);
    assert!(!refused.1.is_empty());
    o.gui.run_added = "%N".to_owned();
    assert_eq!(crate::pref_pages::check(&o).unwrap_err().0, crate::pref_pages::RUN_ADDED);
    core.apply_options(&o);
    assert!(!core.run_enabled());
    // ... and is no complaint while its box is off
    o.gui.run_added_on = false;
    assert_eq!(crate::pref_pages::check(&o), Ok(()));

    // a demo's torrents are simulated: nothing is ever started for them
    let mut s = Setup::new();
    s.demo = true;
    s.options.gui.run_added_on = true;
    s.options.gui.run_added = line.to_owned();
    let mut core = s.start("run-demo");
    let o = core.options();
    core.apply_options(&o);
    assert!(core.run.is_none() && !core.run_enabled());

    // a remote window: the server starts its own programs
    let mut s = Setup::new();
    s.remote = Some(Remote { label: "nas:8080".into(), whats_new_seen: String::new() });
    s.options.gui.run_added_on = true;
    s.options.gui.run_added = line.to_owned();
    let mut core = s.start("run-remote");
    let o = core.options();
    core.apply_options(&o);
    assert!(core.run.is_none() && !core.run_enabled());
}

#[test]
fn status_bar_title_and_tray_texts() {
    let mut core = Setup::new().start("status");
    let stats = SessionStats {
        dht_nodes: 42,
        download_rate: 2048,
        upload_rate: 1024,
        has_incoming_connections: true,
        ..SessionStats::default()
    };
    core.handle_alerts(vec![Alert::SessionStats(stats)]);
    let ev = core.events();
    assert!(ev.status);
    let bar = core.status_bar();
    assert_eq!(bar.net, tr!(NetOk));
    assert_eq!(bar.net_icon, crate::icons::network_icon(true));
    assert_eq!(bar.dht, tr!(BarDht, count = 42));
    assert_eq!([bar.down, bar.up], crate::status::bar_rates(&stats, [0, 0]));
    assert_eq!((bar.down_tip, bar.up_tip), (tr!(BarDownTip), tr!(BarUpTip)));
    assert!(!bar.port_taken && bar.update.is_none());
    assert_eq!(core.title(), profile::name_build());
    assert_eq!(
        core.tray_tip(),
        tr!(
            TrayTip,
            version = profile::version(),
            down = fmt::speed_always(2048),
            up = fmt::speed_always(1024)
        )
    );
    // "Show current speed in the title bar"
    let mut o = core.options();
    o.gui.title_speed = true;
    let ev = core.apply_options(&o);
    assert!(ev.title);
    assert_eq!(core.title(), fmt::title_speed(2048, 1024, &profile::name_build()));
    // the Logger's time stamp
    assert_eq!(hms(NOON + 3723, 3600), "[14:02:03]");
    assert!(core.detail().log.iter().all(|l| l.starts_with("[12:00:00] ")));
}

#[test]
fn a_remote_window_names_its_server_and_says_when_it_is_lost() {
    let mut s = Setup::new();
    s.remote = Some(Remote { label: "nas:8080".into(), whats_new_seen: String::new() });
    let mut core = s.start("remote");
    assert_eq!(core.title(), tr!(TitleRemote, version = profile::version(), label = "nas:8080"));
    assert!(core.menu_state(&[TorrentId::from_raw(1)]).is_some_and(|m| !m.can_open_folder));
    core.handle_alerts(vec![Alert::RemoteDisconnected { message: "gone".into() }]);
    let ev = core.events();
    assert!(ev.remote_lost && ev.title);
    assert_eq!(ev.errors, [(tr!(ErrRemoteLost, label = "nas:8080", message = "gone"), String::new())]);
    assert_eq!(core.title(), tr!(TitleDisconnected, version = profile::version(), label = "nas:8080"));
}

#[test]
fn menu_state_and_remove_question_follow_the_selection() {
    let mut core = Setup::new().start("menu");
    let mut a = status(1, 1, "a", true);
    a.download_limit = 50 * 1024;
    a.upload_limit = 1000;
    a.has_metadata = true;
    let mut b = status(2, 2, "b", false);
    b.flags |= TorrentFlags::SEQUENTIAL_DOWNLOAD;
    core.handle_alerts(vec![Alert::StateUpdate(vec![a, b])]);
    let (a, b) = (TorrentId::from_raw(1), TorrentId::from_raw(2));
    assert!(core.menu_state(&[]).is_none());
    let m = core.menu_state(&[a]).unwrap();
    assert!(m.single_done && m.can_super_seed && !m.super_seeding && m.can_open_folder);
    // the download order is for unfinished torrents; Export for those with metadata
    assert!(!m.can_sequential && !m.sequential && !m.first_last && m.can_export);
    let m = core.menu_state(&[b]).unwrap();
    assert!(m.can_sequential && m.sequential && !m.first_last && !m.can_export);
    let m = core.menu_state(&[a, b]).unwrap();
    assert!(m.can_sequential && !m.sequential && m.can_export, "checked only when every one has it");
    assert_eq!((m.download_kib, m.upload_kib), (50, u32::MAX));
    assert_eq!(m.label.as_deref(), Some(""));
    assert!(!m.can_remove_label);
    core.set_label(&[a], "x");
    let m = core.menu_state(&[a, b]).unwrap();
    assert!(!m.single_done && !m.can_super_seed && m.label.is_none() && m.can_remove_label);
    assert_eq!(m.labels, ["x"]);
    // "Confirm when deleting torrents" is on by default; with the data it is always asked
    assert_eq!(core.remove_question(&[a], false).unwrap().0, tr!(AskRemove, name = "a"));
    assert_eq!(core.remove_question(&[a, b], true).unwrap().0, tr!(AskRemoveDataMany, count = 2));
    core.prefs_mut().set_bool("ui.confirm_delete", false);
    assert!(core.remove_question(&[a], false).is_none());
    assert!(core.remove_question(&[a], true).is_some());
}

/// The download order from the Add dialog and the torrent menu, Copy Magnet Link's text and
/// Export .torrent, on the mock engine.
#[test]
fn download_order_magnet_links_and_export() {
    use crate::export::ExportTarget;
    use rookparcel_core::metainfo::{TorrentInfo, parse_magnet_uri};
    let (seq, first_last) = (TorrentFlags::SEQUENTIAL_DOWNLOAD, TorrentFlags::FIRST_LAST_PIECES);
    let mut core = Setup::new().start("order-export");
    let AddStep::Dialog(r) = core.add_file(torrent("Movie")) else { panic!("no dialog") };
    core.finish_add(r, Some(AddChoice { first_last: true, ..choice() }));
    let AddStep::Dialog(r) = core.add_file(torrent("Other")) else { panic!("no dialog") };
    core.finish_add(r, Some(choice()));
    pump(&mut core, "the torrents", |c| c.list().len() == 2);
    let by_name =
        |c: &Core, name: &str| c.list().ids().find(|&id| c.list().get(id).unwrap().name == name).unwrap();
    let (movie, other) = (by_name(&core, "Movie"), by_name(&core, "Other"));
    let flags = move |c: &Core| c.list().get(movie).unwrap().flags;
    assert!(flags(&core).contains(first_last) && !flags(&core).contains(seq), "the Add dialog's choice");
    assert!(!core.list().get(other).unwrap().flags.intersects(seq | first_last), "not remembered");

    // on for all unless every one has it, then off for all
    core.toggle_first_last(&[movie, other]);
    pump(&mut core, "first-last on for both", |c| c.menu_state(&[movie, other]).unwrap().first_last);
    core.toggle_first_last(&[movie, other]);
    pump(&mut core, "first-last off", |c| {
        !c.list().ids().any(|id| c.list().get(id).unwrap().flags.contains(first_last))
    });
    core.toggle_sequential(&[movie]);
    pump(&mut core, "sequential on", |c| flags(c).contains(seq));
    let m = core.menu_state(&[movie]).unwrap();
    assert!(m.sequential && m.can_sequential && m.can_export);
    core.toggle_sequential(&[movie]);
    pump(&mut core, "sequential off", |c| !flags(c).contains(seq));

    // Copy Magnet Link: a line per torrent, in the selection's order
    let text = core.copy_magnets(&[other, movie]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    for (line, id) in lines.iter().zip([other, movie]) {
        let st = core.list().get(id).unwrap();
        let m = parse_magnet_uri(line).unwrap();
        assert_eq!((m.info_hashes, m.name.as_str()), (st.info_hashes, st.name.as_str()));
    }

    // Export .torrent: one to a chosen file, both into a folder
    let dir = temp("order-export-files");
    let file = dir.join("chosen.torrent");
    core.export_torrents(&[movie], ExportTarget::File(file.clone()));
    pump(&mut core, "the export", |c| logged(c, "Exported Movie to"));
    let want = core.list().get(movie).unwrap().info_hashes;
    assert_eq!(TorrentInfo::from_bytes(&std::fs::read(&file).unwrap()).unwrap().info_hashes(), want);
    core.export_torrents(&[movie, other], ExportTarget::Folder(dir.clone()));
    let ev =
        pump(&mut core, "the folder export", |c| logged(c, "Movie.torrent") && logged(c, "Other.torrent"));
    assert!(dir.join("Movie.torrent").exists() && dir.join("Other.torrent").exists());
    assert!(ev.errors.is_empty());
    // a failed export to a chosen file is an error to show
    core.export_torrents(&[movie], ExportTarget::File(dir.join("missing").join("x.torrent")));
    let ev = pump(&mut core, "the failure", |c| logged(c, "Could not export Movie"));
    assert_eq!(ev.errors.len(), 1);
    assert_eq!(ev.errors[0].0, tr!(CannotExport, name = "Movie"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_detail_tabs_show_the_first_selected_torrent() {
    let mut s = Setup::new();
    s.prefs.set_bool(&format!("torrent.{}.paused", hash(2).key_hex()), true);
    let mut core = s.start("detail-torrent");
    core.handle_alerts(vec![Alert::StateUpdate(vec![status(1, 1, "a", false), status(2, 2, "b", false)])]);
    let (a, b) = (TorrentId::from_raw(1), TorrentId::from_raw(2));
    assert!(core.detail_torrent().is_none());
    core.select(&[b, a]);
    let (st, paused) = core.detail_torrent().unwrap();
    assert_eq!((st.name.as_str(), paused), ("b", true));
    core.select(&[a]);
    let (st, paused) = core.detail_torrent().unwrap();
    assert_eq!((st.name.as_str(), paused), ("a", false));
    core.show_tab(Tab::Files);
    assert_eq!(core.tab(), Tab::Files);
    assert!(core.events().detail);
    core.select(&[]);
    assert!(core.detail_torrent().is_none());
}

/// A `.torrent` named `name` holding `files` (path parts, size), one 16 KiB piece.
fn multi_torrent(name: &str, files: &[(&[&str], u64)]) -> Vec<u8> {
    let bstr = |s: &str| format!("{}:{s}", s.len());
    let mut list = String::new();
    for (parts, size) in files {
        let path: String = parts.iter().map(|p| bstr(p)).collect();
        list.push_str(&format!("d6:lengthi{size}e4:pathl{path}ee"));
    }
    let mut b =
        format!("d4:infod5:filesl{list}e4:name{}12:piece lengthi16384e6:pieces20:", bstr(name)).into_bytes();
    b.extend([b'a'; 20]);
    b.extend(b"ee");
    b
}

/// The tree's node named `name`, searched from the top.
fn node_named(core: &Core, name: &str) -> usize {
    let tree = core.detail().file_tree().expect("the tree");
    let mut todo = tree.children(None);
    while let Some(n) = todo.pop() {
        if tree.node(n).unwrap().name == name {
            return n;
        }
        todo.extend(tree.children(Some(n)));
    }
    panic!("no node {name}")
}

/// D84: the Files tab asks for the pieces only while its piece bars are on; the switch is kept.
#[test]
fn piece_bars_ask_for_pieces_only_while_on() {
    let mut core = Setup::new().start("piece-bars");
    let save = temp("piece-bars-save");
    let files: [(&[&str], u64); 2] = [(&["a.bin"], 1000), (&["b.bin"], 3000)];
    let AddStep::Dialog(r) = core.add_file(multi_torrent("Bars", &files)) else { panic!("no dialog") };
    core.finish_add(r, Some(AddChoice { save_path: save.to_string_lossy().into_owned(), ..choice() }));
    pump(&mut core, "the torrent", |c| c.list().len() == 1);
    let id = core.list().ids().next().unwrap();
    // the Files tab first: General would ask for the pieces at the selection
    core.show_tab(Tab::Files);
    core.select(&[id]);
    // off: the files and their progress, never the pieces
    for _ in 0..3 {
        core.tick(Instant::now());
        pump(&mut core, "the files", |c| {
            c.detail().file_tree().is_some() && !c.detail().file_done().is_empty()
        });
    }
    assert!(!core.detail().piece_bars());
    assert!(core.detail().have.is_none(), "no pieces asked for");

    // on: asked for at once, and kept
    assert!(core.set_piece_bars(true));
    assert!(!core.set_piece_bars(true));
    pump(&mut core, "the pieces", |c| c.detail().have.is_some());
    assert_eq!(core.detail().file_piece_runs(1, 4).map(|r| r.len() <= 4), Some(true));
    assert_eq!(core.prefs.get(crate::detail::FILES_PIECE_BARS_KEY), Some("1"));

    // a start with the preference on has them on
    let mut s = Setup::new();
    s.prefs.set_bool(crate::detail::FILES_PIECE_BARS_KEY, true);
    assert!(s.start("piece-bars-again").detail().piece_bars());
    let _ = std::fs::remove_dir_all(save);
}

#[test]
fn the_port_column_is_kept() {
    use crate::detail::{PEER_PORT_COLUMN, PEERS_PORT_KEY, PEERS_SORT_KEY, Tab};
    let mut core = Setup::new().start("port-column");
    assert!(core.detail().peer_port_column(), "on by default");
    assert!(!core.set_peer_port_column(true));
    // sorted by port, then the column turned off: the sort goes, and its preference
    assert!(core.set_sort_of(Tab::Peers, Some((PEER_PORT_COLUMN, true))));
    core.prefs.set(PEERS_SORT_KEY, "9:desc");
    assert!(core.set_peer_port_column(false));
    assert!(!core.detail().peer_port_column());
    assert_eq!(core.detail().sort_of(Tab::Peers), None);
    assert_eq!(core.prefs.get(PEERS_SORT_KEY), None);
    assert_eq!(core.prefs.get(PEERS_PORT_KEY), Some("0"));
    // another sort stays through the switch
    assert!(core.set_sort_of(Tab::Peers, Some((4, true))));
    core.prefs.set(PEERS_SORT_KEY, "4:desc");
    assert!(core.set_peer_port_column(true));
    assert_eq!(core.prefs.get(PEERS_SORT_KEY), Some("4:desc"));
    assert_eq!(core.prefs.get(PEERS_PORT_KEY), Some("1"));

    // a start with the preference off has the column off
    let mut s = Setup::new();
    s.prefs.set_bool(PEERS_PORT_KEY, false);
    assert!(!s.start("port-column-again").detail().peer_port_column());
}

#[test]
fn the_peer_dl_column_is_kept() {
    use crate::detail::{PEER_DL_COLUMN, PEERS_DL_KEY, PEERS_SORT_KEY, Tab};
    let mut core = Setup::new().start("peer-dl-column");
    assert!(core.detail().peer_dl_column(), "on by default");
    assert!(!core.set_peer_dl_column(true));
    // sorted by it, then the column turned off: the sort goes, and its preference
    assert!(core.set_sort_of(Tab::Peers, Some((PEER_DL_COLUMN, true))));
    core.prefs.set(PEERS_SORT_KEY, "10:desc");
    assert!(core.set_peer_dl_column(false));
    assert!(!core.detail().peer_dl_column());
    assert_eq!(core.detail().sort_of(Tab::Peers), None);
    assert_eq!(core.prefs.get(PEERS_SORT_KEY), None);
    assert_eq!(core.prefs.get(PEERS_DL_KEY), Some("0"));
    assert!(core.set_peer_dl_column(true));
    assert_eq!(core.prefs.get(PEERS_DL_KEY), Some("1"));

    // a start with the preference off has the column off
    let mut s = Setup::new();
    s.prefs.set_bool(PEERS_DL_KEY, false);
    assert!(!s.start("peer-dl-column-again").detail().peer_dl_column());
}

#[test]
fn the_files_tree_acts_on_nodes() {
    use rookparcel_core::DownloadPriority;
    let mut core = Setup::new().start("files-tree");
    let save = temp("files-tree-save");
    let files: [(&[&str], u64); 3] =
        [(&["Season 1", "e01.mkv"], 1000), (&["Season 1", "e02.mkv"], 3000), (&["info.nfo"], 5)];
    let AddStep::Dialog(r) = core.add_file(multi_torrent("Show", &files)) else { panic!("no dialog") };
    core.finish_add(r, Some(AddChoice { save_path: save.to_string_lossy().into_owned(), ..choice() }));
    pump(&mut core, "the torrent", |c| c.list().len() == 1);
    let id = core.list().ids().next().unwrap();
    core.select(&[id]);
    core.show_tab(Tab::Files);
    pump(&mut core, "its files", |c| c.detail().file_tree().is_some());
    let prio =
        |c: &Core| -> Vec<u8> { c.detail().files.as_ref().unwrap().iter().map(|f| f.priority.0).collect() };

    // a folder's path, a file's; a node that is not there has none
    let season = node_named(&core, "Season 1");
    let e02 = node_named(&core, "e02.mkv");
    let show = save.join("Show");
    assert_eq!(core.file_node_path(season), Some((save.clone(), show.join("Season 1"))));
    assert_eq!(core.file_node_path(e02), Some((save.clone(), show.join("Season 1").join("e02.mkv"))));
    assert_eq!(core.file_node_path(99), None);

    // the folder's files take the priority
    let under = core.detail().file_tree().unwrap().files_under_nodes(&[season]);
    assert_eq!(under, [0, 1]);
    core.set_file_priority_files(&under, Some(DownloadPriority::DONT_DOWNLOAD));
    pump(&mut core, "the new priorities", |c| prio(c) == [0, 0, 4]);
    // the rows' version maps rows the same way: row 0 is the folder
    core.set_file_priority(&[0], Some(DownloadPriority::NORMAL));
    pump(&mut core, "the folder back to Normal", |c| prio(c) == [4, 4, 4]);
    // Prioritize by File Order takes every file while the filter hides some
    assert!(core.set_file_filter("nfo"));
    core.set_file_priority_files(&[2], None);
    pump(&mut core, "by file order", |c| prio(c) == [7, 5, 3]);
    assert!(core.set_file_filter(""));

    // a folder is never relocated; nor is anything in the plain list by node
    core.relocate_file_node(season, &save.join("elsewhere"));
    assert!(core.set_files_tree(false));
    assert_eq!(core.file_node_path(e02), None);

    // a header's three clicks (D78): Size ascending, descending, the torrent's order; each a redraw
    core.events();
    assert_eq!(core.toggle_file_sort(1), Some((1, false)));
    assert!(core.events().detail);
    assert_eq!(core.toggle_file_sort(1), Some((1, true)));
    assert_eq!(core.detail().file_sort(), Some((1, true)));
    assert_eq!(core.toggle_file_sort(1), None);
    assert!(core.events().detail);
    assert!(core.set_file_sort(Some((3, true))));
    assert!(!core.set_file_sort(Some((3, true))), "unchanged");
    assert!(core.events().detail);
    assert!(!core.events().detail, "nothing new");
}

#[test]
fn a_locked_window_holds_its_popups_and_drops_completions() {
    let mut ev = Events {
        rows: true,
        errors: vec![("error".into(), "detail".into())],
        infos: vec!["info".into()],
        completed: vec!["A torrent".into()],
        magnet_ready: true,
        ..Events::default()
    };
    let held = ev.take_popups();
    // the redraws stay; nothing that opens a window or names a torrent does
    assert!(ev.rows && ev.errors.is_empty() && ev.infos.is_empty() && !ev.magnet_ready);
    assert!(ev.completed.is_empty() && held.completed.is_empty());
    assert_eq!(held.errors, [("error".to_owned(), "detail".to_owned())]);
    assert_eq!(held.infos, ["info"]);
    assert!(held.magnet_ready && !held.rows);
    // what was held comes back with a later batch
    let mut later = Events::default();
    later.merge(held);
    assert!(later.magnet_ready && later.errors.len() == 1);
}

/// The priorities of the files of the torrent named `name`, as the Files tab gets them.
fn file_priorities(core: &mut Core, name: &str) -> Vec<u8> {
    let id = core.list().ids().find(|&id| core.list().get(id).unwrap().name == name).unwrap();
    core.select(&[id]);
    core.show_tab(Tab::Files);
    let prio = |c: &Core| -> Option<Vec<u8>> {
        let files = c.detail().files.as_ref().filter(|_| c.detail().id == Some(id))?;
        Some(files.iter().map(|f| f.priority.0).collect())
    };
    pump(core, "its files", |c| prio(c).is_some());
    prio(core).unwrap()
}

/// D74: a `.torrent` added without the dialog leaves out the files Preferences name; one added
/// through the dialog keeps what the user ticked, an excluded file ticked back included.
#[test]
fn excluded_files_are_left_out_of_adds_without_the_dialog() {
    let mut s = Setup::new();
    s.prefs.set_bool("ui.show_add_dialog", false);
    s.prefs.set_bool("files.exclude", true);
    s.prefs.set("files.exclude_names", "*.nfo; Thumbs.db");
    let mut core = s.start("exclude-file");
    let files: [(&[&str], u64); 3] =
        [(&["Season 1", "e01.mkv"], 1000), (&["Season 1", "thumbs.db"], 30), (&["info.NFO"], 5)];
    assert!(matches!(core.add_file(multi_torrent("Show", &files)), AddStep::Added));
    pump(&mut core, "the torrent", |c| c.list().len() == 1);
    assert_eq!(file_priorities(&mut core, "Show"), [4, 0, 0]);

    // the dialog: its tree starts them unchecked, and the user's choice is what is added
    core.prefs_mut().set_bool("ui.show_add_dialog", true);
    let AddStep::Dialog(r) = core.add_file(multi_torrent("Other", &files)) else { panic!("no dialog") };
    assert_eq!(r.setup.exclude, "*.nfo; Thumbs.db");
    let mut tree = crate::add::FileTree::for_add(&r.ti, &r.setup);
    assert_eq!(tree.sizes(), (1000, 1035));
    tree.set_all(true);
    core.finish_add(r, Some(AddChoice { file_priorities: tree.file_priorities(), ..choice() }));
    pump(&mut core, "the second torrent", |c| c.list().len() == 2);
    assert_eq!(file_priorities(&mut core, "Other"), [4, 4, 4]);

    // the option off: nothing is left out
    core.prefs_mut().set_bool("ui.show_add_dialog", false);
    core.prefs_mut().set_bool("files.exclude", false);
    core.add_file(multi_torrent("Third", &files));
    pump(&mut core, "the third torrent", |c| c.list().len() == 3);
    assert_eq!(file_priorities(&mut core, "Third"), [4, 4, 4]);
}

/// D74: a magnet added without the dialog gets its files left out once its metadata came; one
/// waiting for the dialog does not (its dialog's tree does it).
#[test]
fn a_magnet_without_the_dialog_leaves_out_excluded_files_once_its_metadata_came() {
    let mut s = Setup::new();
    s.prefs.set_bool("ui.show_add_dialog", false);
    s.prefs.set_bool("files.exclude", true);
    // the simulated engine names a magnet's files "Part 01.mkv", "Part 02.mkv"...
    s.prefs.set("files.exclude_names", "part 01.*");
    let mut core = s.start("exclude-magnet");
    let hex = "00112233445566778899aabbccddeeff00112233";
    assert!(matches!(core.add_magnet(format!("magnet:?xt=urn:btih:{hex}&dn=Show")), AddStep::Added));
    assert!(!core.excluded.is_empty());
    pump(&mut core, "the metadata and the files left out", |c| {
        c.excluded.is_empty()
            && c.list()
                .ids()
                .filter_map(|id| c.list().get(id))
                .any(|s| s.has_metadata && s.total_wanted < s.total)
    });
    let prio = file_priorities(&mut core, "Show");
    assert!(prio.len() > 1 && prio[0] == 0 && prio[1..].iter().all(|&p| p == 4), "{prio:?}");

    // through the dialog: nothing waits here
    core.prefs_mut().set_bool("ui.show_add_dialog", true);
    let step = core.add_magnet("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".into());
    assert!(matches!(step, AddStep::Awaiting));
    assert!(core.excluded.is_empty());
}

/// D75: the IP filter comes from the file or from the kept copy of the list from the web, which
/// a start loads before any fetch; another address leaves the copy, unused, for its own address.
#[test]
fn the_ip_filter_comes_from_the_file_or_the_kept_list() {
    use crate::ip_filter_list::{CACHE_FILE, INFO_FILE};
    let url = "https://lists.example/level1.gz";
    let now = rookparcel_core::util::time::unix_now();
    let mut s = Setup::new();
    s.files = vec![
        (CACHE_FILE, b"1.2.3.0 - 1.2.3.255 , 0 , a\n5.0.0.0/8\nx:6.6.6.6-6.6.6.7\n".to_vec()),
        (INFO_FILE, format!("url={url}\nfetched={now}\nrules=3\n").into_bytes()),
        ("ipfilter.dat", b"9.9.9.9\n".to_vec()),
    ];
    for (k, v) in [("ipfilter.enable", "1"), ("ipfilter.from_url", "1"), ("ipfilter.url", url)] {
        s.prefs.set(k, v);
    }
    s.options = Options::load(&s.prefs, "/dl");
    let mut core = s.start("ip-list");
    let dir = core.dirs().settings.clone();
    let cache = dir.join(CACHE_FILE);
    assert!(logged(&core, &tr!(LogIpFilterRules, count = 3, path = cache.display())));
    assert_eq!(core.ip_filter_status(), tr!(IpFilterStatusOk, count = 3, time = fmt::date_time(now)));
    let list = core.ip_filter_list().unwrap();
    assert_eq!(list.status_for(true, "https://other.example/x"), tr!(TrackersStatusNone));
    assert_eq!(list.status_for(false, url), "");

    // the file instead
    let mut o = core.options();
    o.gui.ip_filter_from_url = false;
    core.apply_options(&o);
    assert!(logged(&core, &tr!(LogIpFilterRules, count = 1, path = dir.join("ipfilter.dat").display())));
    assert_eq!(core.ip_filter_status(), "");
    // back to the address: the kept copy again
    o.gui.ip_filter_from_url = true;
    core.apply_options(&o);
    let loads = core.detail().log.iter().filter(|l| l.contains(&cache.display().to_string())).count();
    assert_eq!(loads, 2);
    // another address: nothing is loaded until its list comes, as the Logger says; the copy of
    // the old one stays, unused, until a list of the new one is saved (F2)
    let other = "https://other.example/list.p2p";
    o.gui.ip_filter_url = other.into();
    core.apply_options(&o);
    assert!(cache.exists() && std::fs::read_to_string(dir.join(INFO_FILE)).unwrap().contains(url));
    assert_eq!(core.ip_filter_status(), tr!(TrackersStatusNone));
    assert!(logged(&core, &tr!(LogIpFilterError, path = other, error = tr!(TrackersStatusNone))));
    // back: the copy again
    o.gui.ip_filter_url = url.into();
    core.apply_options(&o);
    let loads = core.detail().log.iter().filter(|l| l.contains(&cache.display().to_string())).count();
    assert_eq!(loads, 3);
    // off
    o.gui.ip_filter = false;
    core.apply_options(&o);
    assert!(logged(&core, tr!(LogIpFilterOff)));

    // a remote window keeps no list: its server has its own filter
    let mut s = Setup::new();
    s.remote = Some(Remote { label: "server:1".into(), whats_new_seen: String::new() });
    let core = s.start("ip-list-remote");
    assert!(core.ip_filter_list().is_none() && core.ip_filter_status().is_empty());
}

/// Peer countries (D82), off by default. Only the off paths: switched on, a `GeoIp` publishes
/// its table process-wide, which `geoip`'s own test drives alone (it would race this one).
#[test]
fn peer_countries_stay_off_until_asked_for() {
    let mut core = Setup::new().start("geoip-off");
    assert!(!core.resolve_countries());
    // Preferences without the box: still off
    let o = core.options();
    assert!(!o.gui.resolve_country);
    core.apply_options(&o);
    assert!(!core.resolve_countries());
    core.events();
    // the menu's Resolve Countries, off again: the option is stored
    let ev = core.set_resolve_countries(false);
    assert!(!ev.detail, "nothing changed");
    assert_eq!(core.prefs().get("peers.resolve_country"), Some("0"));
    assert!(!core.gui_options().resolve_country);
    // ticks fetch nothing while off
    core.tick(Instant::now());
    assert!(!core.resolve_countries());

    // a remote window has its own (lookups are local), off too; a demo's as well
    let mut s = Setup::new();
    s.remote = Some(Remote { label: "server:1".into(), whats_new_seen: String::new() });
    assert!(!s.start("geoip-remote").resolve_countries());
    let mut s = Setup::new();
    s.demo = true;
    assert!(!s.start("geoip-demo").resolve_countries());
}

#[test]
fn a_new_country_table_is_a_change() {
    let a = Arc::new(crate::geoip::CountryTable::demo());
    let b = Arc::new(crate::geoip::CountryTable::demo());
    assert!(!table_changed(None, None));
    assert!(table_changed(None, Some(&a)) && table_changed(Some(&a), None));
    assert!(!table_changed(Some(&a), Some(&a.clone())));
    assert!(table_changed(Some(&a), Some(&b)), "a newer list of the same content");
}

/// D93: a fake `.torrent` added without the dialog is held (stopped, in upload mode, marked,
/// logged); Start opens its reasons instead of starting it; Download Anyway lets it go with a
/// warning left, which Clear takes off. Through the dialog, a torrent is only marked.
#[test]
fn a_fake_torrent_is_held_until_the_review_lets_it_go() {
    use crate::fake_check::Level;
    use crate::fake_hold::Choice;
    let mut s = Setup::new();
    s.prefs.set_bool("ui.show_add_dialog", false);
    let mut core = s.start("fake-hold");
    let fake = multi_torrent("Film 2024 1080p WEB-DL", &[(&["Film.2024.1080p.WEB-DL.mp4.exe"], 16_000)]);
    assert!(matches!(core.add_file(fake), AddStep::Added));
    let held = |c: &Core| {
        c.list().ids().find(|&id| {
            c.list().extra(id).fake == Some(Level::Hold)
                && c.list()
                    .get(id)
                    .is_some_and(|s| s.flags.contains(TorrentFlags::PAUSED | TorrentFlags::UPLOAD_MODE))
        })
    };
    let ev = pump(&mut core, "the held torrent", |c| held(c).is_some());
    assert!(ev.sidebar);
    let id = held(&core).unwrap();
    assert_eq!(core.list().suspicious(), 1);
    assert!(logged(&core, "Held “Film 2024 1080p WEB-DL”"), "{:?}", core.detail().log);
    assert!(core.suspicious(id).is_some());
    assert!(core.prefs().entries().any(|(k, v)| k.ends_with(".fake") && v.starts_with("hold:")));

    // Start: the reasons, not a start (Start All, several torrents: it stays held)
    core.torrent_action(TorrentAction::Start, &[id]);
    assert_eq!(core.events().review, Some(id));
    let r = core.review(id).unwrap();
    assert!(r.held && r.choices.iter().any(|c| c.0 == Choice::Anyway));
    core.choose(id, Choice::Anyway);
    pump(&mut core, "the torrent let go", |c| {
        c.list()
            .get(id)
            .is_some_and(|s| !s.flags.intersects(TorrentFlags::PAUSED | TorrentFlags::UPLOAD_MODE))
    });
    assert_eq!(core.list().extra(id).fake, Some(Level::Warn));
    core.torrent_action(TorrentAction::Start, &[id]);
    assert_eq!(core.events().review, None, "a marked torrent starts as any");
    core.choose(id, Choice::Clear);
    assert_eq!(core.list().extra(id).fake, None);
    assert!(core.review(id).is_none());
    assert!(!core.prefs().entries().any(|(k, _)| k.ends_with(".fake")));

    // through the dialog: added as chosen, only marked
    core.prefs_mut().set_bool("ui.show_add_dialog", true);
    let other = multi_torrent("Film 2023 1080p WEB-DL", &[(&["Film.2023.1080p.WEB-DL.mp4.exe"], 16_000)]);
    let AddStep::Dialog(r) = core.add_file(other) else { panic!("no dialog") };
    assert!(r.setup.fake_check);
    core.finish_add(r, Some(choice()));
    let marked = |c: &Core| c.list().ids().find(|&i| i != id && c.list().extra(i).fake == Some(Level::Warn));
    pump(&mut core, "the marked torrent", |c| marked(c).is_some());
    let other = marked(&core).unwrap();
    assert!(!core.list().get(other).unwrap().flags.contains(TorrentFlags::UPLOAD_MODE));
}

/// D93: a magnet added without the dialog waits in upload mode for its file list; found clean,
/// it leaves upload mode and is not marked.
#[test]
fn a_magnet_waits_for_the_check_in_upload_mode() {
    let mut s = Setup::new();
    s.prefs.set_bool("ui.show_add_dialog", false);
    let mut core = s.start("fake-magnet");
    let hex = "00112233445566778899aabbccddeeff00112233";
    assert!(matches!(core.add_magnet(format!("magnet:?xt=urn:btih:{hex}&dn=Show")), AddStep::Added));
    pump(&mut core, "the magnet in upload mode", |c| {
        c.list().ids().filter_map(|id| c.list().get(id)).any(|s| s.flags.contains(TorrentFlags::UPLOAD_MODE))
    });
    pump(&mut core, "the magnet let go", |c| {
        c.list()
            .ids()
            .filter_map(|id| c.list().get(id))
            .any(|s| s.has_metadata && !s.flags.contains(TorrentFlags::UPLOAD_MODE))
    });
    assert!(core.list().ids().all(|id| core.list().extra(id).fake.is_none()));
    assert!(core.checks.is_empty());
}

#[test]
fn the_status_bar_menu_sets_the_global_limit() {
    let mut core = Setup::new().start("bar-limit");
    let m = core.limit_menu(true);
    assert!(m.enabled && m.choices[0].checked && m.choices[0].bytes == 0);
    let ev = core.set_global_limit(true, 500 * 1024);
    assert!(ev.status);
    assert_eq!(core.options().settings.download_rate_limit, 500 * 1024);
    assert_eq!(core.options().settings.upload_rate_limit, 0);
    assert!(core.limit_menu(true).choices.iter().any(|c| c.checked && c.bytes == 500 * 1024));
    assert!(core.limit_menu(false).choices[0].checked);
    let bar = core.status_bar();
    assert!(bar.down.contains("(limit 500 kB/s)"), "{}", bar.down);
    assert_eq!(bar.up, crate::status::bar_rates(core.stats(), [0, 0])[1]);
    // in the preferences, as Preferences' OK leaves it
    assert_eq!(crate::limits::configured(core.prefs(), true), 500 * 1024);
    core.set_global_limit(true, 0);
    assert_eq!(core.status_bar().down, crate::status::bar_rates(core.stats(), [0, 0])[0]);
}

#[test]
fn the_scheduler_greys_the_limit_menu_and_shows_its_limit() {
    let mut s = Setup::new();
    s.options.gui.schedule.enabled = true;
    s.options.gui.schedule.table = [Mode::Limited; crate::scheduler::CELLS];
    s.options.gui.schedule.limited_down_kib = 300;
    let mut core = s.start("bar-limit-sched");
    core.tick(Instant::now());
    assert_eq!(core.scheduler.mode(), Mode::Limited);
    let m = core.limit_menu(true);
    assert!(!m.enabled && m.note.is_some());
    assert_eq!(core.limit_in_force(true), 300 * 1024);
    assert!(core.status_bar().down.contains("(limit 300 kB/s)"));
}

/// The General tab's Comment line (issue #21): the `.torrent`'s comment on one line, read once
/// the torrent is selected; none for a torrent without one.
#[test]
fn the_general_tab_shows_the_torrent_comment() {
    let mut core = Setup::new().start("general-comment");
    let mut with_comment = torrent("Commented");
    // the comment sits outside the info dictionary: before its closing `e`
    with_comment.pop();
    with_comment.extend(b"7:comment21:first line\r\n  second e");
    for bytes in [with_comment, torrent("Plain")] {
        let AddStep::Dialog(r) = core.add_file(bytes) else { panic!("no dialog") };
        core.finish_add(r, Some(choice()));
    }
    pump(&mut core, "the torrents", |c| c.list().len() == 2);
    let by_name =
        |c: &Core, name: &str| c.list().ids().find(|&id| c.list().get(id).unwrap().name == name).unwrap();
    let (commented, plain) = (by_name(&core, "Commented"), by_name(&core, "Plain"));
    assert_eq!(core.detail_comment(), None, "nothing selected");
    core.select(&[commented]);
    assert_eq!(core.detail_comment(), Some((tr!(GenComment), "first line second".to_owned())));
    core.select(&[plain]);
    assert_eq!(core.detail_comment(), None);
}

/// What's New (D105): held from the start until the window takes it, with what is new since the
/// version that last wrote the settings; a first start (empty settings) and a demo hold nothing;
/// a remote window holds what the server's user has seen.
#[test]
fn whats_new_is_held_for_the_window() {
    let mut s = Setup::new();
    s.prefs.set(crate::guard::VERSION_KEY, "1.3.14");
    let mut core = s.start("whats-new");
    let news = core.take_whats_new().expect("held");
    assert_eq!(
        news.iter().map(|e| e.since).collect::<Vec<_>>(),
        ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16", "1.3.15"]
    );
    assert!(core.take_whats_new().is_none(), "taken once");
    core.whats_new_seen();
    assert_eq!(core.prefs().get(crate::whats_new::SEEN_KEY), Some(crate::whats_new::current()));

    assert!(Setup::new().start("whats-new-first").take_whats_new().is_none(), "a first start");
    let mut s = Setup::new();
    s.prefs.set(crate::guard::VERSION_KEY, "1.3.14");
    s.demo = true;
    assert!(s.start("whats-new-demo").take_whats_new().is_none(), "a demo");

    let mut s = Setup::new();
    s.remote = Some(Remote { label: "nas:8080".into(), whats_new_seen: "1.3.15".into() });
    let mut core = s.start("whats-new-remote");
    let news = core.take_whats_new().expect("held");
    assert_eq!(
        news.iter().map(|e| e.since).collect::<Vec<_>>(),
        ["1.3.74", "1.3.62", "1.3.60", "1.3.54", "1.3.47", "1.3.28", "1.3.16"]
    );
    // the server keeps it, not this window's settings
    core.whats_new_seen();
    assert_eq!(core.prefs().get(crate::whats_new::SEEN_KEY), None);
}

/// Issue #42: a list left unused by a filter that is off is said at start, a list's lines that
/// are not rules are counted, and a blocked address is logged once per period, then summed up.
#[test]
fn the_logger_says_whether_the_ip_filter_is_used_and_whom_it_blocked() {
    use rookparcel_core::BlockReason;
    // off and no list: nothing to say
    let core = Setup::new().start("ipf-none");
    let none = tr!(LogIpFilterUnused, path = core.dirs().settings.join("ipfilter.dat").display());
    assert!(!logged(&core, &none));
    drop(core);
    // off with a list
    let mut s = Setup::new();
    s.files = vec![("ipfilter.dat", b"9.9.9.9\nnot a rule\n<html>\n".to_vec())];
    let mut core = s.start("ipf-unused");
    let file = core.dirs().settings.join("ipfilter.dat");
    assert!(logged(&core, &tr!(LogIpFilterUnused, path = file.display())));
    // on: the rules, then the lines skipped
    let mut o = core.options();
    o.gui.ip_filter = true;
    core.apply_options(&o);
    assert!(logged(&core, &tr!(LogIpFilterRules, count = 1, path = file.display())));
    assert!(logged(&core, &tr!(LogIpFilterSkipped, path = file.display(), count = 2)));
    // the same address on two ports is one line; the port filter keeps its own line
    let blocked = |addr: &str, reason| Alert::PeerBlocked { id: None, addr: addr.parse().unwrap(), reason };
    let port = blocked("8.8.8.8:1", BlockReason::PortFilter);
    let port_line = port.message();
    core.handle_alerts(vec![
        blocked("9.9.9.9:6881", BlockReason::IpFilter),
        blocked("9.9.9.9:51413", BlockReason::IpFilter),
        port,
    ]);
    let first = tr!(LogIpFilterBlocked, addr = "9.9.9.9");
    assert_eq!(core.detail().log.iter().filter(|l| l.ends_with(&first)).count(), 1);
    assert!(logged(&core, &port_line));
    let summary = tr!(LogIpFilterBlockedSummary, minutes = 60, count = 1);
    core.tick(Instant::now());
    assert!(!logged(&core, &summary), "the period is not over");
    core.tick(Instant::now() + Duration::from_secs(61 * 60));
    assert!(logged(&core, &summary));
    // a shorter period from Advanced ends the one under way
    core.handle_alerts(vec![blocked("9.9.9.8:1", BlockReason::IpFilter)]);
    o.settings.ip_filter_log_minutes = 5;
    core.apply_options(&o);
    assert!(logged(&core, &tr!(LogIpFilterBlockedSummary, minutes = 1, count = 1)));
}

/// D116: the torrent menu's When This Download Completes through `Core`: the menu's state, the
/// status bar, the countdown with other torrents still downloading, and the next start's line.
#[test]
fn one_torrents_auto_shutdown_acts_and_is_told_at_the_next_start() {
    use crate::auto_shutdown::{Action, Step};
    let mut core = Setup::new().start("when-done");
    let st = |id: u64, name: &str, done: bool| TorrentStatus {
        total_wanted: 10,
        ..status(id, id as u8, name, done)
    };
    core.handle_alerts(vec![Alert::StateUpdate(vec![st(1, "a", false), st(2, "b", false)])]);
    let (a, b) = (TorrentId::from_raw(1), TorrentId::from_raw(2));
    assert!(core.menu_state(&[a]).unwrap().can_shutdown && !core.menu_state(&[a, b]).unwrap().can_shutdown);
    core.set_torrent_shutdown(a, Some(Action::ShutDown));
    assert_eq!(core.menu_state(&[a]).unwrap().shutdown, Some(Action::ShutDown));
    assert_eq!(core.menu_state(&[b]).unwrap().shutdown, None);
    let text = core.torrent_shutdown_text().unwrap();
    assert!(core.status_bar().net.ends_with(&format!(" | {text}")));
    assert!(logged(&core, &text));
    let t0 = Instant::now();
    assert_eq!(core.tick(t0).auto_shutdown, None);
    core.handle_alerts(vec![Alert::StateUpdate(vec![st(1, "a", true)])]);
    assert_eq!(core.tick(t0).auto_shutdown, Some(Step::Start(30)));
    let ev = core.tick(t0 + Duration::from_secs(30));
    assert!(ev.quit && ev.power_after_exit == Some(Power::ShutDown));
    assert_eq!(core.status_bar().net, tr!(NetNoIncoming), "Disabled again");
    let mut s = Setup::new();
    s.prefs = core.prefs().clone();
    let core = s.start("when-done-next");
    assert!(logged(&core, &tr!(LogShutdownLast, time = fmt::date_time(NOON), what = text)));
    assert!(core.prefs().get(crate::auto_shutdown::LAST_KEY).is_none(), "said once");
}

#[test]
fn batch_review_52_files_keeps_overrides_and_held_torrents() {
    use crate::batch::{Filter, Status};
    let mut core = Setup::new().start("batch-52");
    let dir = temp("batch-52-input");
    let folder = dir.join("destination");
    let mut names: Vec<_> = (0..48).map(|i| format!("distribution-{i}")).collect();
    names.extend(["Film.mp4.exe", "distribution-0", "already-added", "invalid"].map(str::to_owned));
    let AddStep::Dialog(r) = core.add_file(torrent("already-added")) else { panic!() };
    core.finish_add(r, Some(AddChoice { label: "original".into(), ..choice() }));
    pump(&mut core, "existing torrent", |c| c.list().len() == 1);
    let paths: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let path = dir.join(format!("{i}.torrent"));
            std::fs::write(&path, if name == "invalid" { vec![1] } else { torrent(name) }).unwrap();
            path
        })
        .collect();
    let mut batch = core.load_batch(paths);
    assert_eq!(batch.visible(Filter::All).len(), 52);
    assert_eq!(batch.visible(Filter::Ready).len(), 48);
    assert_eq!(batch.visible(Filter::Held), [48]);
    assert_eq!(batch.visible(Filter::Skipped), [49, 50, 51]);
    assert_eq!(batch.rows[49].status, Status::Duplicate);
    assert_eq!(batch.rows[50].status, Status::Existing);
    assert_eq!(batch.rows[51].status, Status::Invalid);
    batch.set_checked(51, true);
    assert_eq!(batch.selected().len(), 49);
    batch.set_checked(5, false);
    assert_eq!(batch.selected().len(), 48);
    batch.set_checked(5, true);
    let mut edit = batch.choice(0);
    edit.label = "Archive".into();
    batch.edit(0, edit);
    batch.defaults.label = "Archive".into();
    batch.edit(0, batch.choice(0));
    batch.defaults.label = "Live".into();
    batch.defaults.save_path = folder.to_string_lossy().into_owned();
    assert_eq!(batch.choice(0).label, "Archive");
    assert_eq!(batch.choice(0).save_path, batch.defaults.save_path);
    assert!(!folder.exists());
    assert_eq!(core.list().len(), 1);
    batch.edit(1, batch.choice(1));
    assert!(!batch.rows[1].custom());
    assert!(!batch.skips_hash_check(false));
    assert_eq!(batch.choice(1).label, "Live");
    assert!(core.submit_batch(batch).is_empty());
    pump(&mut core, "49 new torrents", |c| c.list().len() == 50);
    for id in core.list().ids() {
        let st = core.list().get(id).unwrap();
        let label = match st.name.as_str() {
            "already-added" => "original",
            "distribution-0" => "Archive",
            _ => "Live",
        };
        assert_eq!(core.list().extra(id).label, label);
        assert_eq!(core.checks.is_held(id), st.name == "Film.mp4.exe");
    }
    drop(core);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn batch_cancel_and_changed_input_do_not_apply_stale_choices() {
    let mut core = Setup::new().start("batch-stale");
    let dir = temp("batch-stale-input");
    let paths = vec![dir.join("a.torrent"), dir.join("b.torrent")];
    for (i, p) in paths.iter().enumerate() {
        std::fs::write(p, torrent(&i.to_string())).unwrap();
    }
    let mut batch = core.load_batch(paths.clone());
    batch.defaults.save_path = dir.join("cancelled").to_string_lossy().into_owned();
    let mut choice = batch.choice(1);
    choice.start = false;
    choice.skip_hash_check = true;
    batch.edit(1, choice);
    assert!(batch.rows[1].custom());
    assert!(batch.skips_hash_check(false));
    batch.set_checked(1, false);
    assert!(!batch.skips_hash_check(false));
    assert!(batch.skips_hash_check(true));
    batch.set_checked(1, true);
    batch.reset(1);
    assert!(!batch.rows[1].custom());
    assert!(!batch.skips_hash_check(false));
    drop(batch);
    assert!(!dir.join("cancelled").exists());
    let mut batch = core.load_batch(paths.clone());
    assert!(!batch.defaults.skip_hash_check);
    batch.defaults.save_path = dir.to_string_lossy().into_owned();
    std::fs::write(&paths[0], torrent("replacement")).unwrap();
    assert_eq!(core.submit_batch(batch).len(), 1);
    pump(&mut core, "unchanged file", |c| c.list().len() == 1);
    assert_eq!(core.list().get(core.ids()[0]).unwrap().name, "1");
    drop(core);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn batch_pref_inherits_once_and_then_is_independent() {
    let mut prefs = Prefs::default();
    assert!(Options::load(&prefs, "").gui.show_batch_dialog);
    crate::add::remember_dialog(&mut prefs, (500, 400), true);
    let g = Options::load(&prefs, "").gui;
    assert!(!g.show_add_dialog && g.show_batch_dialog);
    let mut old = Prefs::from_text("ui.show_add_dialog=0\n");
    let mut g = Options::load(&old, "").gui;
    assert!(!g.show_batch_dialog);
    for single in [true, false] {
        for batch in [false, true] {
            g.show_add_dialog = single;
            g.show_batch_dialog = batch;
            g.store(&mut old);
            let got = Options::load(&old, "").gui;
            assert_eq!((got.show_add_dialog, got.show_batch_dialog), (single, batch));
        }
    }
}

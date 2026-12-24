//! µTorrent 2.2.1's Options > Auto Shutdown: quit the client, put the computer on standby,
//! hibernate it or shut it down once the downloads, or everything, have completed.
//!
//! The choice lasts for this run only (µTorrent did not keep it either): every start is
//! Disabled. After it has acted, it is Disabled again.
//!
//! What still counts as work, per torrent ([`is_busy`]):
//!
//! * "Downloads complete": every started torrent (running, forced or queued) that has not
//!   finished downloading, including one that is checking, fetching its metadata, or held by the
//!   scheduler (session turned off, or Seeding only). A stopped or paused torrent, or one with an
//!   error, waits for the user and does not count. A torrent whose wanted files are all done is
//!   finished, even with skipped files left.
//! * "Everything completes": also every started torrent that has finished, that is every seed
//!   still seeding or queued to seed; such a torrent completes when the seeding goal stops it
//!   (Preferences > Queueing). A seed with no goal, or force-started, seeds on and holds the
//!   shutdown back, as in µTorrent.
//! * In both: a torrent whose files are being moved.
//! * One torrent ([`When::Torrent`], the torrent menu's Advanced > When This Download Completes,
//!   D116): until its wanted files are all there, checked and moved. The other torrents do not
//!   count, and neither a stop nor an error counts as done: it waits, still chosen, until the
//!   torrent goes on and completes. Chosen during a check that finds the torrent complete, it
//!   does nothing: nothing was downloaded. Removing the torrent turns Auto Shutdown off.
//!
//! There is one choice: a torrent's replaces the Options menu's, and the other way round.
//!
//! [`AutoShutdown`] only acts after it has seen work while the mode was set, so choosing it with
//! nothing left to do waits for the next download rather than shutting down at once. When the
//! work is done it counts down ([`COUNTDOWN`]); the frontend shows the countdown with a Cancel
//! button, and new work during the countdown calls it off until that work is done too.

use std::time::{Duration, Instant};

use rookparcel_core::{TorrentFlags, TorrentId, TorrentState, TorrentStatus};

use crate::prefs::Prefs;
use crate::{fmt, lang, tr};

/// What to do once the work is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Quit Rookparcel, as File > Exit.
    Quit,
    Standby,
    Hibernate,
    /// Shut down and power off the computer.
    ShutDown,
}

impl Action {
    /// The items of When This Download Completes, after Disabled.
    pub const ALL: [Action; 4] = [Action::Quit, Action::Standby, Action::Hibernate, Action::ShutDown];

    /// Its name in the Web UI's messages.
    pub fn id(self) -> &'static str {
        match self {
            Action::Quit => "quit",
            Action::Standby => "standby",
            Action::Hibernate => "hibernate",
            Action::ShutDown => "shutdown",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id)
    }

    /// Its text there, with its access key.
    pub fn label(self) -> &'static str {
        match self {
            Action::Quit => tr!(ShutdownQuit),
            Action::Standby => tr!(ShutdownStandby),
            Action::Hibernate => tr!(ShutdownHibernate),
            Action::ShutDown => tr!(ShutdownShutDown),
        }
    }

    /// The power actions need the OS; nox only quits.
    pub fn is_power(self) -> bool {
        self != Action::Quit
    }

    /// The Logger's word for it: "quitting", "standby", "hibernating", "shutting down".
    pub fn doing(self) -> &'static str {
        match self {
            Action::Quit => tr!(ShutdownWhatQuit),
            Action::Standby => tr!(ShutdownWhatStandby),
            Action::Hibernate => tr!(ShutdownWhatHibernate),
            Action::ShutDown => tr!(ShutdownWhatShutDown),
        }
    }
}

/// When the work is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    /// No torrent is downloading any more.
    Downloads,
    /// No torrent is downloading or seeding any more.
    Everything,
    /// This torrent has completed, whatever the others do.
    Torrent(TorrentId),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mode {
    pub action: Action,
    pub when: When,
}

impl Mode {
    pub const fn new(action: Action, when: When) -> Mode {
        Mode { action, when }
    }

    /// The submenu's items in order; `None` is Disabled.
    pub const MENU: [Option<Mode>; 9] = [
        None,
        Some(Mode::new(Action::Quit, When::Downloads)),
        Some(Mode::new(Action::Quit, When::Everything)),
        Some(Mode::new(Action::Standby, When::Downloads)),
        Some(Mode::new(Action::Standby, When::Everything)),
        Some(Mode::new(Action::Hibernate, When::Downloads)),
        Some(Mode::new(Action::Hibernate, When::Everything)),
        Some(Mode::new(Action::ShutDown, When::Downloads)),
        Some(Mode::new(Action::ShutDown, When::Everything)),
    ];

    /// The menu text (with its access key) of a [`Mode::MENU`] item; a torrent's action.
    pub fn label(mode: Option<Mode>) -> &'static str {
        let Some(m) = mode else { return tr!(ShutdownDisabled) };
        match (m.action, m.when) {
            (Action::Quit, When::Downloads) => tr!(ShutdownQuitDownloads),
            (Action::Quit, When::Everything) => tr!(ShutdownQuitEverything),
            (Action::Standby, When::Downloads) => tr!(ShutdownStandbyDownloads),
            (Action::Standby, When::Everything) => tr!(ShutdownStandbyEverything),
            (Action::Hibernate, When::Downloads) => tr!(ShutdownHibernateDownloads),
            (Action::Hibernate, When::Everything) => tr!(ShutdownHibernateEverything),
            (Action::ShutDown, When::Downloads) => tr!(ShutdownShutDownDownloads),
            (Action::ShutDown, When::Everything) => tr!(ShutdownShutDownEverything),
            (action, When::Torrent(_)) => action.label(),
        }
    }
}

/// How long a row shows its state, then the choice, in turn (D118). A little under two of the
/// frontends' one-second ticks, so that a late tick does not make it three.
const FACE_TIME: Duration = Duration::from_millis(1900);

/// What the chosen torrent's row shows now, in its state icon and its Status column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    /// Its state, as any other row.
    State,
    /// The power icon and "Shut Down when done".
    Choice,
    /// Both at once, for a system with animations turned off: nothing takes turns.
    Both,
}

/// The mark on the chosen torrent's row (D118).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mark {
    /// "Shut Down when done".
    pub text: String,
    pub face: Face,
}

/// "Shut Down when done": [`ShutdownWhenDone`](crate::lang::en) without its torrent.
pub fn when_done(action: Action) -> String {
    let text = tr!(ShutdownWhenDone, action = lang::plain(action.label()), name = "");
    // what is left of the name: a colon (Latin, full-width, Ethiopic, Khmer, Armenian)
    text.trim_matches(|c: char| c.is_whitespace() || ":：፦៖՝".contains(c)).to_owned()
}

/// The longest torrent name shown in a menu, the status bar or the countdown, in characters.
const MAX_NAME: usize = 50;

/// `name` on one line, its middle left out when it is long (its end often tells two apart).
fn short_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if chars.len() <= MAX_NAME {
        return chars.into_iter().collect();
    }
    let tail = MAX_NAME / 3;
    let head = MAX_NAME - 1 - tail;
    chars[..head].iter().chain(&['…']).chain(&chars[chars.len() - tail..]).collect()
}

/// How long the countdown before the action runs.
pub const COUNTDOWN: Duration = Duration::from_secs(30);

/// Whether a torrent's download has completed: every wanted file there, checked and in its
/// place. Nothing wanted (every file deselected) is no completed download.
fn has_completed(st: &TorrentStatus) -> bool {
    st.is_finished
        && st.total_wanted > 0
        && st.error.is_empty()
        && !st.moving_storage
        && !matches!(
            st.state,
            TorrentState::CheckingFiles
                | TorrentState::CheckingResumeData
                | TorrentState::DownloadingMetadata
        )
}

/// Whether nobody knows yet if its download has completed: its files are being checked, or it
/// has never started (the engine leaves such a torrent in `CheckingResumeData`).
fn is_checking(st: &TorrentStatus) -> bool {
    matches!(st.state, TorrentState::CheckingFiles | TorrentState::CheckingResumeData)
}

/// Whether this torrent still has work that `when` waits for (see the module notes).
pub fn is_busy(st: &TorrentStatus, when: When) -> bool {
    if let When::Torrent(id) = when {
        return st.id == id && !has_completed(st);
    }
    if st.moving_storage {
        return true;
    }
    if !st.error.is_empty() {
        return false;
    }
    // running, forced, or queued: libtorrent's PAUSED alone, without AUTO_MANAGED, is the
    // user's Stop or Pause
    let started = !st.flags.contains(TorrentFlags::PAUSED) || st.flags.contains(TorrentFlags::AUTO_MANAGED);
    if !started {
        return false;
    }
    match when {
        When::Everything | When::Torrent(_) => true,
        When::Downloads => {
            !st.is_finished
                || matches!(
                    st.state,
                    TorrentState::CheckingFiles
                        | TorrentState::CheckingResumeData
                        | TorrentState::DownloadingMetadata
                )
        }
    }
}

/// Whether any of these torrents is busy.
pub fn any_busy<'a>(when: When, list: impl IntoIterator<Item = &'a TorrentStatus>) -> bool {
    list.into_iter().any(|st| is_busy(st, when))
}

/// What the frontend does after an [`AutoShutdown::update`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Nothing to do (disabled, still working, or not armed yet).
    Wait,
    /// The work is done: show the countdown, this many seconds.
    Start(u32),
    /// The countdown goes on: this many seconds left.
    Tick(u32),
    /// New work came during the countdown: close it and wait again.
    Abort,
    /// The countdown has run out: do it. The mode is Disabled again.
    Act(Action),
    /// The chosen torrent was removed: the mode is Disabled ([`AutoShutdown::gone_text`] for the
    /// Logger), and a countdown closes.
    Gone,
}

/// The chosen mode and where it stands.
#[derive(Clone, Debug)]
pub struct AutoShutdown {
    mode: Option<Mode>,
    /// Work has been seen since the mode was chosen.
    armed: bool,
    deadline: Option<Instant>,
    countdown: Duration,
    /// What the last [`Step::Act`] acted on, in words ([`AutoShutdown::remember`]).
    acted: Option<String>,
    /// The chosen torrent's name; it stays after the mode has gone, for the last texts.
    name: String,
    /// Whether its row shows the choice now rather than its state, and since when (`None`: not
    /// shown yet).
    choice_shown: bool,
    shown_since: Option<Instant>,
}

impl Default for AutoShutdown {
    fn default() -> AutoShutdown {
        AutoShutdown::new(COUNTDOWN)
    }
}

impl AutoShutdown {
    /// Disabled, with a countdown of this length (zero acts as soon as the work is done).
    pub fn new(countdown: Duration) -> AutoShutdown {
        AutoShutdown {
            mode: None,
            armed: false,
            deadline: None,
            countdown,
            acted: None,
            name: String::new(),
            choice_shown: true,
            shown_since: None,
        }
    }

    pub fn mode(&self) -> Option<Mode> {
        self.mode
    }

    /// A new choice (from the menu, or `None` from the countdown's Cancel): it waits for work
    /// again, and any countdown is over.
    pub fn set_mode(&mut self, mode: Option<Mode>) {
        self.mode = mode;
        self.armed = false;
        self.deadline = None;
        // the row shows a new choice first
        self.choice_shown = true;
        self.shown_since = None;
    }

    /// A choice in the torrent menu's When This Download Completes for `st`. `None` (Disabled)
    /// leaves a choice made elsewhere alone. Returns whether anything changed.
    pub fn set_for_torrent(&mut self, st: &TorrentStatus, action: Option<Action>) -> bool {
        match action {
            Some(action) => {
                let seen = self.armed && self.action_for(st.id).is_some();
                self.set_mode(Some(Mode::new(action, When::Torrent(st.id))));
                // the menu offers it for an unfinished download only: one that completes before
                // the next look still counts. A complete one being checked looks unfinished too:
                // `check` waits until it is seen downloading
                self.armed = seen || !is_checking(st);
                self.name = st.name.clone();
                true
            }
            None if self.action_for(st.id).is_some() => {
                self.set_mode(None);
                true
            }
            None => false,
        }
    }

    /// The chosen torrent and what is done after it.
    pub fn torrent(&self) -> Option<(TorrentId, Action)> {
        match self.mode? {
            Mode { action, when: When::Torrent(id) } => Some((id, action)),
            _ => None,
        }
    }

    /// The mark for the chosen torrent's row now (D118): asked once a second, it takes turns
    /// between the choice and the state. `still`: the system has animations turned off.
    pub fn mark(&mut self, now: Instant, still: bool) -> Option<(TorrentId, Mark)> {
        let (id, action) = self.torrent()?;
        let since = *self.shown_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= FACE_TIME {
            self.choice_shown = !self.choice_shown;
            self.shown_since = Some(now);
        }
        let face = match (still, self.choice_shown) {
            (true, _) => Face::Both,
            (false, true) => Face::Choice,
            (false, false) => Face::State,
        };
        Some((id, Mark { text: when_done(action), face }))
    }

    /// The seconds the countdown shows now, while there is one.
    pub fn seconds_left(&self, now: Instant) -> Option<u32> {
        self.deadline.map(|d| secs_left(d, now))
    }

    /// What is chosen for this torrent, for the menu's mark.
    pub fn action_for(&self, id: TorrentId) -> Option<Action> {
        self.mode.filter(|m| m.when == When::Torrent(id)).map(|m| m.action)
    }

    /// Whether the menu offers the choice for these selected torrents: a single one whose
    /// download has not completed, or that has the choice (to turn it off).
    pub fn offered(&self, selected: &[&TorrentStatus]) -> bool {
        matches!(selected, [st] if !st.is_finished || self.action_for(st.id).is_some())
    }

    /// The choice in words, for the status bar and the Logger: the Options menu's text, or
    /// "Shut Down when done: ubuntu.iso".
    pub fn text(&self) -> Option<String> {
        self.mode.map(|m| self.describe(m))
    }

    /// The Options menu's extra item while a torrent is chosen, as [`AutoShutdown::text`].
    pub fn torrent_text(&self) -> Option<String> {
        self.mode.filter(|m| matches!(m.when, When::Torrent(_))).map(|m| self.describe(m))
    }

    fn describe(&self, m: Mode) -> String {
        let label = lang::plain(Mode::label(Some(m)));
        match m.when {
            When::Torrent(_) => tr!(ShutdownWhenDone, action = label, name = short_name(&self.name)),
            _ => label,
        }
    }

    /// The Logger's line for [`Step::Gone`].
    pub fn gone_text(&self) -> String {
        tr!(LogShutdownGone, name = self.name)
    }

    /// The countdown's text: what completed, then what happens in how long (`0:30`).
    /// `locked`: the windows are locked (D69), so it does not name the torrent.
    pub fn countdown_text(&self, secs: u32, locked: bool) -> String {
        let Some(mode) = self.mode else { return String::new() };
        let done = match mode.when {
            When::Downloads => tr!(ShutdownDownloadsDone).to_owned(),
            When::Everything => tr!(ShutdownEverythingDone).to_owned(),
            When::Torrent(_) if locked => tr!(ShutdownTorrentDone).to_owned(),
            When::Torrent(_) => tr!(LogFinished, name = short_name(&self.name)),
        };
        let time = format!("{}:{:02}", secs / 60, secs % 60);
        let what = match mode.action {
            Action::Quit => tr!(ShutdownWillQuit, time),
            Action::Standby => tr!(ShutdownWillStandby, time),
            Action::Hibernate => tr!(ShutdownWillHibernate, time),
            Action::ShutDown => tr!(ShutdownWillShutDown, time),
        };
        format!("{done}\n{what}")
    }

    pub fn counting_down(&self) -> bool {
        self.deadline.is_some()
    }

    /// Looks at every torrent (the whole list, not just the ones in the last status update).
    pub fn check<'a>(&mut self, list: impl IntoIterator<Item = &'a TorrentStatus>, now: Instant) -> Step {
        let Some(m) = self.mode else { return Step::Wait };
        let When::Torrent(id) = m.when else { return self.update(any_busy(m.when, list), now) };
        let Some(st) = list.into_iter().find(|st| st.id == id) else {
            self.set_mode(None);
            return Step::Gone;
        };
        // a magnet's name comes with its metadata
        if self.name != st.name && !st.name.is_empty() {
            self.name.clone_from(&st.name);
        }
        if !self.armed && is_checking(st) {
            return Step::Wait;
        }
        self.update(is_busy(st, m.when), now)
    }

    /// One step, with `busy` already worked out (for frontends that know of more work, such
    /// as moves they have started themselves).
    pub fn update(&mut self, busy: bool, now: Instant) -> Step {
        let Some(m) = self.mode else { return Step::Wait };
        if busy {
            self.armed = true;
            return if self.deadline.take().is_some() { Step::Abort } else { Step::Wait };
        }
        if !self.armed {
            return Step::Wait;
        }
        let deadline = match self.deadline {
            Some(d) => d,
            None => {
                let d = now + self.countdown;
                self.deadline = Some(d);
                if now < d {
                    return Step::Start(secs_left(d, now));
                }
                d
            }
        };
        if now >= deadline {
            self.acted = Some(self.describe(m));
            self.set_mode(None);
            return Step::Act(m.action);
        }
        Step::Tick(secs_left(deadline, now))
    }
}

/// The preferences key of what ended the last run: `<unix time> <what, in words>`.
pub const LAST_KEY: &str = "ui.auto_shutdown_last";

impl AutoShutdown {
    /// Notes in `prefs` that Auto Shutdown ends this run (`unix`: now), for the next start's
    /// Logger: this run's goes with it. The exit saves the preferences.
    pub fn remember(&mut self, prefs: &mut Prefs, unix: i64) {
        if let Some(what) = self.acted.take() {
            prefs.set(LAST_KEY, format!("{unix} {what}"));
        }
    }
}

/// The Logger's line at start when Auto Shutdown ended the last run, once: it is taken out of
/// `prefs`.
pub fn last_run_line(prefs: &mut Prefs) -> Option<String> {
    let last = prefs.get(LAST_KEY)?.to_owned();
    prefs.remove(LAST_KEY);
    let (unix, what) = last.split_once(' ')?;
    Some(tr!(LogShutdownLast, time = fmt::date_time(unix.parse().ok()?), what))
}

/// Whole seconds left, rounded up (a countdown shows 30 first and 1 last).
fn secs_left(deadline: Instant, now: Instant) -> u32 {
    let left = deadline.saturating_duration_since(now);
    (left.as_millis().div_ceil(1000)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(flags: TorrentFlags, state: TorrentState, finished: bool) -> TorrentStatus {
        TorrentStatus { flags, state, is_finished: finished, ..TorrentStatus::default() }
    }

    const AM: TorrentFlags = TorrentFlags::AUTO_MANAGED;
    const P: TorrentFlags = TorrentFlags::PAUSED;

    #[test]
    fn the_chosen_row_takes_turns() {
        let s = TorrentStatus { id: TorrentId::from_raw(7), ..st(AM, TorrentState::Downloading, false) };
        let mut a = AutoShutdown::default();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        assert_eq!(a.mark(t, false), None);
        a.set_for_torrent(&s, Some(Action::ShutDown));
        let mut face =
            |ms, still| a.mark(at(ms), still).map(|(id, m)| (id.to_raw(), m.face, m.text)).unwrap();
        let text = "Shut Down when done".to_owned();
        assert_eq!(face(0, false), (7, Face::Choice, text.clone()), "the choice first");
        assert_eq!(face(1000, false).1, Face::Choice);
        assert_eq!(face(1990, false).1, Face::State);
        assert_eq!(face(3000, false).1, Face::State);
        assert_eq!(face(4010, false).1, Face::Choice);
        assert_eq!(face(4020, true), (7, Face::Both, text), "animations off");
        a.set_mode(Some(Mode::new(Action::Quit, When::Downloads)));
        assert_eq!(a.mark(at(5000), false), None, "the Options menu's choice is no torrent's");
    }

    #[test]
    fn what_counts_as_work() {
        use TorrentState::*;
        use When::*;
        let none = TorrentFlags::empty();
        // (status, busy for Downloads, busy for Everything)
        let cases = [
            (st(AM, Downloading, false), true, true),
            (st(none, Downloading, false), true, true), // [F] Downloading
            (st(AM | P, Downloading, false), true, true), // Queued
            (st(AM, DownloadingMetadata, false), true, true), // magnet
            (st(AM, CheckingFiles, true), true, true),  // checking a seed
            (st(AM | P, CheckingResumeData, false), true, true), // Queued for checking
            (st(P, Downloading, false), false, false),  // Stopped / Paused
            (st(P, CheckingFiles, false), false, false), // stopped while checking
            (st(AM, Seeding, true), false, true),       // Seeding
            (st(none, Seeding, true), false, true),     // [F] Seeding
            (st(AM | P, Seeding, true), false, true),   // Queued Seed
            (st(P, Seeding, true), false, false),       // Finished
            (st(AM, Downloading, true), false, true),   // skipped files left
        ];
        for (i, (s, dl, all)) in cases.iter().enumerate() {
            assert_eq!(is_busy(s, Downloads), *dl, "case {i} downloads: {s:?}");
            assert_eq!(is_busy(s, Everything), *all, "case {i} everything: {s:?}");
        }
        let error = TorrentStatus { error: "disk full".into(), ..st(AM, Downloading, false) };
        assert!(!is_busy(&error, Downloads) && !is_busy(&error, Everything));
        let moving = TorrentStatus { moving_storage: true, ..st(P, Seeding, true) };
        assert!(is_busy(&moving, Downloads) && is_busy(&moving, Everything));
        // upload mode (the scheduler's Seeding only) leaves the download unfinished
        let held = st(AM | TorrentFlags::UPLOAD_MODE, Downloading, false);
        assert!(is_busy(&held, Downloads));

        let list = [st(AM, Seeding, true), st(P, Downloading, false)];
        assert!(!any_busy(Downloads, &list));
        assert!(any_busy(Everything, &list));
        assert!(!any_busy(Everything, &[]));
    }

    #[test]
    fn the_menu_lists_every_mode_once() {
        let labels: Vec<&str> = Mode::MENU.iter().map(|&m| Mode::label(m)).collect();
        assert_eq!(labels[0], "&Disabled");
        assert_eq!(labels[1], "&Quit When Downloads Complete");
        assert_eq!(labels[8], "Shut Down When Everything &Completes");
        let mut keys: Vec<char> = labels
            .iter()
            .map(|l| l.chars().skip_while(|&c| c != '&').nth(1).unwrap().to_ascii_lowercase())
            .collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 9, "access keys are distinct: {labels:?}");
        assert!(!Action::Quit.is_power() && Action::ShutDown.is_power());
    }

    #[test]
    fn it_waits_for_work_then_counts_down_and_acts_once() {
        let t0 = Instant::now();
        let s = |secs: u64| t0 + Duration::from_secs(secs);
        let mut a = AutoShutdown::default();
        assert_eq!(a.update(false, t0), Step::Wait, "disabled");
        assert_eq!(a.update(true, t0), Step::Wait);

        a.set_mode(Some(Mode::new(Action::ShutDown, When::Downloads)));
        // chosen with nothing to do: no shutdown until something has run
        assert_eq!(a.update(false, s(1)), Step::Wait);
        assert_eq!(a.update(false, s(100)), Step::Wait);
        assert!(!a.counting_down());
        assert_eq!(a.update(true, s(101)), Step::Wait);
        assert_eq!(a.update(true, s(102)), Step::Wait);
        assert_eq!(a.update(false, s(110)), Step::Start(30));
        assert!(a.counting_down());
        assert_eq!(a.update(false, s(111)), Step::Tick(29));
        assert_eq!(a.update(false, s(110) + Duration::from_millis(29_500)), Step::Tick(1));
        assert_eq!(a.update(false, s(140)), Step::Act(Action::ShutDown));
        // done: disabled again, nothing more
        assert_eq!(a.mode(), None);
        assert!(!a.counting_down());
        assert_eq!(a.update(true, s(141)), Step::Wait);
        assert_eq!(a.update(false, s(200)), Step::Wait);
    }

    #[test]
    fn new_work_calls_the_countdown_off_and_cancel_disables() {
        let t0 = Instant::now();
        let s = |secs: u64| t0 + Duration::from_secs(secs);
        let mut a = AutoShutdown::default();
        a.set_mode(Some(Mode::new(Action::Quit, When::Everything)));
        a.update(true, s(0));
        assert_eq!(a.update(false, s(1)), Step::Start(30));
        assert_eq!(a.update(true, s(5)), Step::Abort, "an RSS download arrived");
        assert_eq!(a.update(true, s(6)), Step::Wait);
        assert_eq!(a.update(false, s(50)), Step::Start(30), "a full countdown again");
        assert_eq!(a.update(false, s(79)), Step::Tick(1));
        // Cancel in the countdown
        a.set_mode(None);
        assert_eq!(a.update(false, s(90)), Step::Wait);
        assert_eq!(a.mode(), None);

        // choosing again re-arms from scratch
        a.set_mode(Some(Mode::new(Action::Quit, When::Downloads)));
        assert_eq!(a.update(false, s(91)), Step::Wait);
    }

    #[test]
    fn check_reads_the_whole_list_for_the_mode() {
        let t0 = Instant::now();
        let seeding = [st(AM, TorrentState::Seeding, true)];
        let downloading = [st(AM, TorrentState::Downloading, false)];
        let mut a = AutoShutdown::new(Duration::ZERO);
        assert_eq!(a.check(&downloading, t0), Step::Wait, "disabled");
        a.set_mode(Some(Mode::new(Action::Quit, When::Downloads)));
        assert_eq!(a.check(&downloading, t0), Step::Wait);
        // no countdown (nox): acts on the first look with the downloads done
        assert_eq!(a.check(&seeding, t0), Step::Act(Action::Quit));

        let mut a = AutoShutdown::new(Duration::ZERO);
        a.set_mode(Some(Mode::new(Action::Quit, When::Everything)));
        assert_eq!(a.check(&downloading, t0), Step::Wait);
        assert_eq!(a.check(&seeding, t0), Step::Wait, "still seeding");
        assert_eq!(a.check(&[], t0), Step::Act(Action::Quit));
    }

    /// A seed being checked looks unfinished, and so does a torrent that has never started.
    #[test]
    fn a_check_alone_is_no_download() {
        let t0 = Instant::now();
        for state in [TorrentState::CheckingFiles, TorrentState::CheckingResumeData] {
            let checking = [TorrentStatus { state, ..one(1, false) }];
            let choose = |a: &mut AutoShutdown, st| a.set_for_torrent(st, Some(Action::ShutDown));
            // the check finds everything: nothing was downloaded
            let mut a = AutoShutdown::new(Duration::ZERO);
            assert!(a.offered(&[&checking[0]]) && choose(&mut a, &checking[0]));
            assert_eq!(a.check(&checking, t0), Step::Wait);
            assert_eq!(a.check(&[one(1, true)], t0), Step::Wait);

            // it finds pieces missing: the download counts
            let mut a = AutoShutdown::new(Duration::ZERO);
            choose(&mut a, &checking[0]);
            assert_eq!(a.check(&checking, t0), Step::Wait);
            assert_eq!(a.check(&[one(1, false)], t0), Step::Wait);
            assert_eq!(a.check(&[one(1, true)], t0), Step::Act(Action::ShutDown));

            // another action during a later check: the download seen before still counts
            let mut a = AutoShutdown::new(Duration::ZERO);
            choose(&mut a, &one(1, false));
            assert!(a.set_for_torrent(&checking[0], Some(Action::Quit)));
            assert_eq!(a.check(&checking, t0), Step::Wait);
            assert_eq!(a.check(&[one(1, true)], t0), Step::Act(Action::Quit));
        }
    }

    fn one(id: u64, done: bool) -> TorrentStatus {
        TorrentStatus {
            id: TorrentId::from_raw(id),
            name: format!("t{id}"),
            total_wanted: 10,
            ..st(AM, if done { TorrentState::Seeding } else { TorrentState::Downloading }, done)
        }
    }

    /// D116: only the chosen torrent counts, and only its completion.
    #[test]
    fn one_torrent_is_waited_for_alone() {
        let t0 = Instant::now();
        let s = |secs: u64| t0 + Duration::from_secs(secs);
        let mut a = AutoShutdown::default();
        assert!(a.set_for_torrent(&one(1, false), Some(Action::ShutDown)));
        assert_eq!(a.action_for(TorrentId::from_raw(1)), Some(Action::ShutDown));
        assert_eq!(a.action_for(TorrentId::from_raw(2)), None);
        assert_eq!(a.text().as_deref(), Some("Shut Down when done: t1"));
        assert_eq!(a.check(&[one(1, false), one(2, true)], s(1)), Step::Wait);
        // none of these is a completed download
        let not_done = [
            TorrentStatus { flags: P, ..one(1, false) },
            TorrentStatus { error: "disk full".into(), ..one(1, false) },
            TorrentStatus { error: "disk full".into(), ..one(1, true) },
            TorrentStatus { state: TorrentState::CheckingFiles, ..one(1, true) },
            TorrentStatus { moving_storage: true, ..one(1, true) },
            TorrentStatus { total_wanted: 0, ..one(1, true) },
        ];
        for st in not_done {
            assert_eq!(a.check(&[st.clone(), one(2, false)], s(2)), Step::Wait, "{st:?}");
        }
        // done, with another still downloading; seeding on or stopped by its goal
        assert_eq!(a.check(&[one(1, true), one(2, false)], s(3)), Step::Start(30));
        assert_eq!(
            a.countdown_text(30, false),
            "t1: finished downloading\nThe computer will shut down in 0:30."
        );
        assert!(!a.countdown_text(30, true).contains("t1"), "locked: no name");
        let stopped = TorrentStatus { flags: P, ..one(1, true) };
        assert_eq!(a.check(std::slice::from_ref(&stopped), s(4)), Step::Tick(29));
        let moving = TorrentStatus { moving_storage: true, ..one(1, true) };
        assert_eq!(a.check(&[moving], s(5)), Step::Abort, "moved after it finished");
        assert_eq!(a.check(std::slice::from_ref(&stopped), s(6)), Step::Start(30));
        assert_eq!(a.check(&[stopped], s(36)), Step::Act(Action::ShutDown));
        assert_eq!(a.mode(), None);
    }

    #[test]
    fn a_removed_torrent_never_shuts_down() {
        let t0 = Instant::now();
        let mut a = AutoShutdown::default();
        a.set_for_torrent(&one(1, false), Some(Action::ShutDown));
        assert_eq!(a.check(&[one(2, true)], t0), Step::Gone);
        assert_eq!(a.mode(), None);
        assert!(a.gone_text().contains("t1"));
        assert_eq!(a.check(&[], t0 + Duration::from_secs(60)), Step::Wait);
        // removed during the countdown too
        a.set_for_torrent(&one(1, false), Some(Action::Quit));
        assert_eq!(a.check(&[one(1, true)], t0), Step::Start(30));
        assert_eq!(a.check(&[], t0 + Duration::from_secs(31)), Step::Gone);
        assert!(!a.counting_down());
    }

    #[test]
    fn there_is_one_choice() {
        let mut a = AutoShutdown::default();
        let (t1, t2) = (one(1, false), one(2, false));
        a.set_mode(Some(Mode::new(Action::Quit, When::Downloads)));
        assert_eq!(a.torrent_text(), None);
        assert!(!a.set_for_torrent(&t1, None), "a torrent's Disabled leaves the Options menu's choice");
        assert!(a.mode().is_some());
        a.set_for_torrent(&t1, Some(Action::Quit));
        assert!(!Mode::MENU.contains(&a.mode()), "no Options item is the chosen one");
        assert!(a.torrent_text().is_some());
        a.set_for_torrent(&t2, Some(Action::Standby));
        assert_eq!(a.action_for(t1.id), None, "one torrent at a time");
        assert!(a.set_for_torrent(&t2, None));
        assert_eq!(a.mode(), None);
        // offered for one unfinished torrent, or the chosen one
        assert!(a.offered(&[&t1]) && !a.offered(&[&t1, &t2]) && !a.offered(&[]));
        assert!(!a.offered(&[&one(1, true)]));
        a.set_for_torrent(&t1, Some(Action::Quit));
        assert!(a.offered(&[&one(1, true)]));
    }

    #[test]
    fn the_next_start_says_what_ended_the_last_run_once() {
        let t0 = Instant::now();
        let mut prefs = Prefs::default();
        let mut a = AutoShutdown::new(Duration::ZERO);
        a.set_for_torrent(&one(1, false), Some(Action::ShutDown));
        a.remember(&mut prefs, 0);
        assert!(prefs.get(LAST_KEY).is_none(), "it has not acted");
        assert_eq!(a.check(&[one(1, true)], t0), Step::Act(Action::ShutDown));
        a.remember(&mut prefs, 1_700_000_000);
        let mut again = Prefs::from_text(&prefs.to_text());
        let line = last_run_line(&mut again).unwrap();
        assert!(line.contains("Shut Down when done: t1"), "{line}");
        assert_eq!(last_run_line(&mut again), None);
    }

    #[test]
    fn long_names_are_shortened() {
        let long = format!("{}\n{}", "a".repeat(80), "é".repeat(80));
        let s = short_name(&long);
        assert_eq!(s.chars().count(), MAX_NAME);
        assert!(s.starts_with("aaa") && s.contains('…') && s.ends_with('é'));
        assert_eq!(short_name("a\nb"), "a b");
    }
}

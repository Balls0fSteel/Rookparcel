//! File > Export/Import > Import Backup (D109): a window of pages in the Setup Guide's style
//! (Back, Next, Cancel; Import on the last), on `frontend::backup::wizard`:
//!
//! 1. Where the backup is (`wizard::sources`): a file, or another computer or system, which
//!    first gets a page on how to export there (`Source::guide`, with More Help while
//!    `backup::guide::url` is known). Next, or Choose the Backup, opens the zip in an open panel;
//!    a worker reads and checks it (`wizard::open_zip`).
//! 2. A refused backup: its report, read-only, with Copy Report; the import goes no further
//!    (Back picks another). A message (the file cannot be read) is an alert.
//! 3. What the backup is (`Opened::about`), with its warnings and Copy Report: Next accepts them.
//! 4. Only when its folders need it (`wizard::needs_paths`): a row per folder, the backup's,
//!    this Mac's (a field with Browse, prefilled) and how many settings and torrents use it.
//!    Next checks them (`wizard::check_paths`) and moves the backup's paths
//!    (`backup::paths::apply`, on a copy, so Back and Next again start from the backup).
//! 5. How: add its torrents, a new profile (named here), or replace this profile; Import asks
//!    `wizard::confirm`'s question, then does it: the torrents added as File > Import adds its
//!    own, the new profile made and started as File > Profiles starts one, or the replacement
//!    staged and the application restarted (`super::restart_after_quit`).
//!
//! Test aids as the Setup Guide's: `ROOKPARCEL_TEST_ACCEPT=N` presses Next every N seconds (and
//! answers the question), `ROOKPARCEL_TEST_PICK` answers the open panels (`dialogs`).

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, Message};
use objc2_app_kit::{
    NSBox, NSBoxType, NSButton, NSFont, NSScrollView, NSStackView, NSTextField, NSView, NSWindow,
};
use objc2_foundation::NSSize;
use rookparcel_frontend::app::{Os, dirs_for};
use rookparcel_frontend::backup::paths::{self as bpaths, Root};
use rookparcel_frontend::backup::wizard::{self, Opened, Refusal, Source, Target};
use rookparcel_frontend::backup::{Backup, Gui, Layout};
use rookparcel_frontend::{profile, tr};

use crate::app::{apply, peek, with_core};
use crate::dialogs::{self, Observer, cmd};
use crate::paths;
use crate::ui::{self as cui, layout, ns};

const BACK: u8 = 1;
const NEXT: u8 = 2;
const CANCEL: u8 = 3;
const CLOSED: u8 = 4;
/// Choose the Backup.
const CHOOSE: u8 = 5;
/// More Help.
const MORE: u8 = 6;
const COPY: u8 = 7;
/// `ROOKPARCEL_TEST_ACCEPT`: Next.
const TEST: u8 = 8;
/// A choice of the last page: the name field follows it.
const HOW: u8 = 9;
/// A folder row's Browse: this plus the row (the rows past the last action have none).
const BROWSE: u8 = 16;
const LAST_ACTION: u8 = 63;

/// The widest a page's text wraps at.
const TEXT_WIDTH: f64 = 540.0;
/// How far a choice's note moves in.
const INDENT: f64 = 20.0;

/// The last page's choices, in order.
const ADD: usize = 0;
const NEW: usize = 1;
const REPLACE: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Page {
    Source,
    Guide(Source),
    Refused(String),
    Opened,
    Paths,
    How,
}

struct Wizard {
    id: u16,
    window: Retained<NSWindow>,
    /// The page's place.
    body: Retained<NSView>,
    back: Retained<NSButton>,
    next: Retained<NSButton>,
    page: RefCell<Page>,
    /// The pages before this one, for Back.
    history: RefCell<Vec<Page>>,
    sources: Vec<Source>,
    /// The first page's choice and the last page's.
    source: Cell<usize>,
    how: Cell<usize>,
    /// The shown page's radio buttons.
    radios: RefCell<Vec<Retained<NSButton>>>,
    /// The backup read, its folders and the folders page's answers (as typed).
    opened: RefCell<Option<Opened>>,
    roots: RefCell<Vec<Root>>,
    answers: RefCell<Vec<String>>,
    fields: RefCell<Vec<Retained<NSTextField>>>,
    /// The backup with its paths moved to this Mac's: what the last page imports.
    ready: RefCell<Option<Backup>>,
    name: RefCell<String>,
    name_field: RefCell<Option<Retained<NSTextField>>>,
    /// What Copy Report copies on the shown page.
    report: RefCell<String>,
    /// A zip is being read: the buttons wait.
    busy: Cell<bool>,
    observer: RefCell<Option<Observer>>,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Wizard>>> = const { RefCell::new(None) };
}

fn open_wizard() -> Option<Rc<Wizard>> {
    OPEN.with(|o| o.borrow().clone())
}

/// File > Export/Import > Import Backup.
pub fn open() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if !super::enabled() {
        return;
    }
    if let Some(w) = open_wizard() {
        w.window.makeKeyAndOrderFront(None);
        return;
    }
    let id = dialogs::new_id();
    let body = NSView::new(mtm);
    cui::auto(&body);
    layout::min_width(&body, TEXT_WIDTH);
    layout::activate(&[body.heightAnchor().constraintGreaterThanOrEqualToConstant(320.0)]);
    let cancel = cui::button_tr(tr!(BtnCancel), cmd(id, CANCEL), mtm);
    cancel.setKeyEquivalent(&ns("\u{1b}"));
    let back = cui::button_tr(tr!(GuideBack), cmd(id, BACK), mtm);
    let next = cui::button_tr(tr!(GuideNext), cmd(id, NEXT), mtm);
    next.setKeyEquivalent(&ns("\r"));
    let spacer = layout::spacer(mtm);
    let buttons = layout::hstack(&[&cancel, &spacer, &back, &next], mtm);
    let separator = NSBox::new(mtm);
    separator.setBoxType(NSBoxType::Separator);
    cui::auto(&separator);
    let views: [&NSView; 3] = [&body, &separator, &buttons];
    let root = dialogs::column(&views, mtm);
    root.setSpacing(12.0);
    let window = dialogs::window(
        &cui::text(tr!(ImportBackupTitle)),
        &root,
        Some(NSSize::new(600.0, 420.0)),
        false,
        mtm,
    );
    let w = Rc::new(Wizard {
        id,
        window: window.clone(),
        body,
        back,
        next,
        page: RefCell::new(Page::Source),
        history: RefCell::new(Vec::new()),
        sources: wizard::sources(false, false),
        source: Cell::new(0),
        how: Cell::new(ADD),
        radios: RefCell::new(Vec::new()),
        opened: RefCell::new(None),
        roots: RefCell::new(Vec::new()),
        answers: RefCell::new(Vec::new()),
        fields: RefCell::new(Vec::new()),
        ready: RefCell::new(None),
        name: RefCell::new(String::new()),
        name_field: RefCell::new(None),
        report: RefCell::new(String::new()),
        busy: Cell::new(false),
        observer: RefCell::new(None),
    });
    *w.observer.borrow_mut() = Some(dialogs::on_close(&window, id, CLOSED));
    let handler = w.clone();
    dialogs::set_handler(id, move |act| handler.act(act));
    OPEN.with(|o| *o.borrow_mut() = Some(w.clone()));
    w.show(Page::Source, mtm);
    dialogs::test_accept(id, TEST);
    window.center();
    window.makeKeyAndOrderFront(None);
    crate::mac::lifecycle::activate(mtm);
}

/// `view` as an `NSView`.
fn v<T: AsRef<NSView>>(view: &T) -> &NSView {
    view.as_ref()
}

/// A wrapping label at the page's width (`indent` less).
fn text(s: &str, indent: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = cui::wrapping_label(s, mtm);
    l.setPreferredMaxLayoutWidth(TEXT_WIDTH - indent);
    l
}

/// A page's heading.
fn heading(s: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = text(&cui::text(s), 0.0, mtm);
    l.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize() + 3.0)));
    l
}

/// A choice's note, grey and moved in.
fn note(s: &str, mtm: MainThreadMarker) -> Retained<NSStackView> {
    let l = cui::note(s, mtm);
    l.setPreferredMaxLayoutWidth(TEXT_WIDTH - INDENT);
    let row = layout::hstack(&[&l], mtm);
    layout::insets(&row, 0.0, INDENT, 0.0, 0.0);
    row
}

fn radio(title: &str, on: bool, act: u8, id: u16, mtm: MainThreadMarker) -> Retained<NSButton> {
    // SAFETY: the target and action are set right after through `wire`; nil for now.
    let r = unsafe { NSButton::radioButtonWithTitle_target_action(&ns(&cui::text(title)), None, None, mtm) };
    cui::target::wire(&r, cmd(id, act), mtm);
    cui::auto(&r);
    cui::set_checked(&r, on);
    r
}

/// The keys of the torrents in the list (`InfoHashes::key_hex`), as File > Import tells them.
fn known_keys() -> HashSet<String> {
    peek(|c| c.torrent_keys()).unwrap_or_default()
}

impl Wizard {
    fn act(self: &Rc<Self>, act: u8) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        if self.busy.get() && !matches!(act, CANCEL | CLOSED) {
            // a zip is being read: the test's Next comes again later
            if act == TEST {
                dialogs::test_accept(self.id, TEST);
            }
            return;
        }
        match act {
            BACK => self.go_back(mtm),
            NEXT => self.go_next(mtm),
            CANCEL => self.window.close(),
            CLOSED => self.closed(),
            CHOOSE => self.choose_zip(mtm),
            MORE => {
                if let Some(url) = rookparcel_frontend::backup::guide::url() {
                    crate::mac::about::open_url(&url);
                }
            }
            COPY => super::copy(&self.report.borrow()),
            HOW => self.follow_how(),
            TEST => {
                if self.next.isEnabled() {
                    eprintln!("ROOKPARCEL_TEST_ACCEPT: Import Backup, Next on {:?}", self.page.borrow());
                    self.go_next(mtm);
                    dialogs::test_accept(self.id, TEST);
                }
            }
            a if (BROWSE..=LAST_ACTION).contains(&a) => self.browse(usize::from(a - BROWSE), mtm),
            _ => {}
        }
    }

    /// The shown page's answers, kept for Back and Next.
    fn remember(&self) {
        let radios = self.radios.borrow();
        let chosen = radios.iter().position(|r| cui::checked(r));
        match &*self.page.borrow() {
            Page::Source => self.source.set(chosen.unwrap_or(0)),
            Page::How => {
                self.how.set(chosen.unwrap_or(ADD));
                if let Some(f) = &*self.name_field.borrow() {
                    *self.name.borrow_mut() = cui::value(f);
                }
            }
            Page::Paths => {
                *self.answers.borrow_mut() = self.fields.borrow().iter().map(|f| cui::value(f)).collect();
            }
            _ => {}
        }
    }

    /// Shows `page` (the one shown goes into the history when `push`).
    fn go(&self, page: Page, push: bool, mtm: MainThreadMarker) {
        self.remember();
        let old = self.page.replace(page.clone());
        if push {
            self.history.borrow_mut().push(old);
        }
        self.show(page, mtm);
    }

    fn go_back(&self, mtm: MainThreadMarker) {
        let Some(page) = self.history.borrow_mut().pop() else { return };
        self.remember();
        *self.page.borrow_mut() = page.clone();
        self.show(page, mtm);
    }

    fn go_next(self: &Rc<Self>, mtm: MainThreadMarker) {
        self.remember();
        let page = self.page.borrow().clone();
        match page {
            Page::Source => {
                let source = self.sources.get(self.source.get()).copied().unwrap_or(Source::File);
                if source.guide().is_some() {
                    self.go(Page::Guide(source), true, mtm);
                } else {
                    self.choose_zip(mtm);
                }
            }
            Page::Guide(_) => self.choose_zip(mtm),
            Page::Refused(_) => {}
            Page::Opened => {
                let roots = self.roots.borrow().clone();
                if wizard::needs_paths(&roots) {
                    self.go(Page::Paths, true, mtm);
                } else {
                    *self.ready.borrow_mut() = self.opened.borrow().as_ref().map(|o| o.backup.clone());
                    self.go(Page::How, true, mtm);
                }
            }
            Page::Paths => {
                let roots = self.roots.borrow().clone();
                let answers = self.answers.borrow().clone();
                match wizard::check_paths(&roots, &answers, false) {
                    Err(message) => self.warn(&message, mtm),
                    Ok(mapping) => {
                        let mut b = match self.opened.borrow().as_ref() {
                            Some(o) => o.backup.clone(),
                            None => return,
                        };
                        bpaths::apply(&mut b, &mapping, false);
                        *self.ready.borrow_mut() = Some(b);
                        self.go(Page::How, true, mtm);
                    }
                }
            }
            Page::How => self.import(mtm),
        }
    }

    fn warn(&self, message: &str, mtm: MainThreadMarker) {
        cui::sheet(Some(&self.window), cui::Style::Warning, message, "", &[], |_| {}, mtm);
    }

    /// Choose the Backup: the open panel, then a worker reads the zip.
    fn choose_zip(&self, mtm: MainThreadMarker) {
        let pick = cui::Pick {
            files: true,
            extensions: vec!["zip"],
            message: cui::text(tr!(ImportOpenTitle)),
            ..cui::Pick::default()
        };
        dialogs::open_panel(
            Some(&self.window),
            pick,
            |paths| {
                if let Some(path) = paths.into_iter().next() {
                    read_zip(path);
                }
            },
            mtm,
        );
    }

    fn set_busy(&self, on: bool) {
        self.busy.set(on);
        self.back.setEnabled(!on && !self.history.borrow().is_empty());
        self.next.setEnabled(!on && !matches!(&*self.page.borrow(), Page::Refused(_)));
    }

    /// The zip was read (`read_zip`).
    fn opened_zip(&self, result: Result<Opened, Refusal>, mtm: MainThreadMarker) {
        self.set_busy(false);
        match result {
            Ok(opened) => {
                let roots = opened.roots(false);
                *self.answers.borrow_mut() = wizard::path_rows(&roots).into_iter().map(|r| r.to).collect();
                *self.roots.borrow_mut() = roots;
                *self.opened.borrow_mut() = Some(opened);
                *self.ready.borrow_mut() = None;
                self.go(Page::Opened, true, mtm);
            }
            Err(Refusal::Report(report)) => self.go(Page::Refused(report), true, mtm),
            Err(Refusal::Message(message)) => {
                cui::sheet(Some(&self.window), cui::Style::Error, &message, "", &[], |_| {}, mtm)
            }
        }
    }

    /// Puts `page`'s view in the window and sets the buttons for it.
    fn show(&self, page: Page, mtm: MainThreadMarker) {
        self.radios.borrow_mut().clear();
        self.fields.borrow_mut().clear();
        *self.name_field.borrow_mut() = None;
        self.report.borrow_mut().clear();
        let view = self.page_view(&page, mtm);
        for old in self.body.subviews().iter() {
            old.removeFromSuperview();
        }
        self.body.addSubview(&view);
        layout::activate(&[
            view.topAnchor().constraintEqualToAnchor(&self.body.topAnchor()),
            view.leadingAnchor().constraintEqualToAnchor(&self.body.leadingAnchor()),
            view.trailingAnchor().constraintEqualToAnchor(&self.body.trailingAnchor()),
            self.body.bottomAnchor().constraintGreaterThanOrEqualToAnchor(&view.bottomAnchor()),
        ]);
        self.back.setEnabled(!self.history.borrow().is_empty());
        self.next.setEnabled(!matches!(page, Page::Refused(_)));
        let next = if page == Page::How { tr!(ImportGo) } else { tr!(GuideNext) };
        self.next.setTitle(&ns(&cui::text(next)));
        self.follow_how();
        // a page taller than the window makes it grow
        if let Some(content) = self.window.contentView() {
            let (fit, now) = (content.fittingSize(), content.frame().size);
            if fit.width > now.width || fit.height > now.height {
                self.window.setContentSize(NSSize::new(fit.width.max(now.width), fit.height.max(now.height)));
            }
        }
    }

    fn page_view(&self, page: &Page, mtm: MainThreadMarker) -> Retained<NSView> {
        let mut views: Vec<Retained<NSView>> = Vec::new();
        let mut push = |view: &NSView| views.push(view.retain());
        match page {
            Page::Source => {
                push(v(&heading(tr!(ImportFromWhere), mtm)));
                // the radio buttons and their notes in one stack: AppKit groups a superview's
                let mut group: Vec<Retained<NSView>> = Vec::new();
                let mut radios = Vec::new();
                for (i, s) in self.sources.iter().enumerate() {
                    let r = radio(s.text(), i == self.source.get(), dialogs::NOTHING, self.id, mtm);
                    group.push(v(&r).retain());
                    radios.push(r);
                    if let Some(n) = s.note() {
                        group.push(Retained::into_super(note(n, mtm)));
                    }
                }
                *self.radios.borrow_mut() = radios;
                let refs: Vec<&NSView> = group.iter().map(|g| &**g).collect();
                push(v(&layout::vstack(&refs, mtm)));
            }
            Page::Guide(source) => {
                push(v(&heading(source.text(), mtm)));
                push(v(&text(source.guide().unwrap_or_default(), 0.0, mtm)));
                let choose = cui::button_tr(tr!(ImportChooseZip), cmd(self.id, CHOOSE), mtm);
                let mut row: Vec<Retained<NSView>> = vec![Retained::into_super(Retained::into_super(choose))];
                if rookparcel_frontend::backup::guide::url().is_some() {
                    let more = cui::button_tr(tr!(ImportGuideMore), cmd(self.id, MORE), mtm);
                    row.push(Retained::into_super(Retained::into_super(more)));
                }
                let refs: Vec<&NSView> = row.iter().map(|r| &**r).collect();
                push(v(&layout::hstack(&refs, mtm)));
            }
            Page::Refused(report) => {
                push(v(&heading(tr!(ImportBackupTitle), mtm)));
                self.report_rows(report, &mut push, mtm);
            }
            Page::Opened => {
                push(v(&heading(tr!(ImportBackupTitle), mtm)));
                let opened = self.opened.borrow();
                if let Some(o) = opened.as_ref() {
                    push(v(&text(&o.about(), 0.0, mtm)));
                    if let Some(w) = o.warnings() {
                        self.report_rows(&w, &mut push, mtm);
                    }
                }
            }
            Page::Paths => {
                push(v(&text(tr!(ImportPathsIntro), 0.0, mtm)));
                push(v(&self.paths_view(mtm)));
            }
            Page::How => {
                push(v(&heading(tr!(ImportHow), mtm)));
                let how = self.how.get();
                let add = radio(tr!(ImportAddOnly), how == ADD, HOW, self.id, mtm);
                let new = radio(tr!(ImportNewProfile), how == NEW, HOW, self.id, mtm);
                let replace = radio(tr!(ImportReplace), how == REPLACE, HOW, self.id, mtm);
                // never over the real profile from the simulated engine
                replace.setEnabled(!crate::app::is_demo());
                let prompt = cui::label(&cui::text(tr!(ProfileNewPrompt)), mtm);
                let name = cui::field(&self.name.borrow(), "", mtm);
                cui::accessible_name(&name, tr!(ProfileNewPrompt));
                layout::min_width(&name, 200.0);
                let name_row = layout::hstack(&[&prompt, &name], mtm);
                layout::insets(&name_row, 0.0, INDENT, 0.0, 0.0);
                let (n1, n2, n3) = (
                    note(tr!(ImportAddOnlyNote), mtm),
                    note(tr!(ImportNewProfileNote), mtm),
                    note(tr!(ImportReplaceNote), mtm),
                );
                let group: [&NSView; 7] = [&add, &n1, &new, &n2, &name_row, &replace, &n3];
                let s = layout::vstack(&group, mtm);
                push(v(&s));
                *self.radios.borrow_mut() = vec![add, new, replace];
                *self.name_field.borrow_mut() = Some(name);
            }
        }
        let refs: Vec<&NSView> = views.iter().map(|v| &**v).collect();
        let stack = layout::vstack(&refs, mtm);
        stack.setSpacing(layout::SPACING + 4.0);
        // the report's and the folders' scroll views take the page's width
        for view in &views {
            if view.downcast_ref::<NSScrollView>().is_some() {
                layout::activate(&[
                    view.leadingAnchor().constraintEqualToAnchor(&stack.leadingAnchor()),
                    view.trailingAnchor().constraintEqualToAnchor(&stack.trailingAnchor()),
                ]);
            }
        }
        Retained::into_super(stack)
    }

    /// A report, read-only, then Copy Report.
    fn report_rows(&self, report: &str, push: &mut impl FnMut(&NSView), mtm: MainThreadMarker) {
        *self.report.borrow_mut() = report.to_owned();
        push(v(&super::report_view(report, 220.0, mtm)));
        push(v(&cui::button_tr(tr!(ImportCopyReport), cmd(self.id, COPY), mtm)));
    }

    /// The folders page's rows in a scroll view.
    fn paths_view(&self, mtm: MainThreadMarker) -> Retained<NSScrollView> {
        let roots = self.roots.borrow();
        let rows = wizard::path_rows(&roots);
        let answers = self.answers.borrow();
        let bold = |s: &str| {
            let l = cui::label(&cui::text(s), mtm);
            l.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::smallSystemFontSize())));
            l
        };
        let (h_from, h_to, h_uses) =
            (bold(tr!(ImportPathsFrom)), bold(tr!(ImportPathsTo)), bold(tr!(ImportPathsUses)));
        let mut cells: Vec<Vec<Retained<NSView>>> = Vec::new();
        let mut fields = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let from = cui::wrapping_label(&row.from, mtm);
            from.setSelectable(true);
            from.setPreferredMaxLayoutWidth(200.0);
            let from_cell: Retained<NSView> = match row.note {
                Some(n) => {
                    let l = cui::note(n, mtm);
                    l.setPreferredMaxLayoutWidth(200.0);
                    Retained::into_super(layout::vstack(&[&from, &l], mtm))
                }
                None => Retained::into_super(Retained::into_super(from)),
            };
            let value = answers.get(i).cloned().unwrap_or_else(|| row.to.clone());
            let field = cui::field(&value, "", mtm);
            cui::accessible_name(&field, &format!("{} {}", tr!(ImportPathsTo), row.from));
            layout::min_width(&field, 200.0);
            let mut to: Vec<Retained<NSView>> =
                vec![Retained::into_super(Retained::into_super(field.clone()))];
            if let Ok(act) = u8::try_from(i) {
                if act <= LAST_ACTION - BROWSE {
                    let b = cui::button_tr(tr!(ImportPathsBrowse), cmd(self.id, BROWSE + act), mtm);
                    to.push(Retained::into_super(Retained::into_super(b)));
                }
            }
            let to_refs: Vec<&NSView> = to.iter().map(|t| &**t).collect();
            let to_cell = Retained::into_super(layout::hstack(&to_refs, mtm));
            let uses = cui::label(&row.uses.to_string(), mtm);
            cui::align_right(&uses);
            fields.push(field);
            cells.push(vec![from_cell, to_cell, Retained::into_super(Retained::into_super(uses))]);
        }
        *self.fields.borrow_mut() = fields;
        let mut grid_rows: Vec<Vec<Option<&NSView>>> =
            vec![vec![Some(v(&h_from)), Some(v(&h_to)), Some(v(&h_uses))]];
        grid_rows.extend(cells.iter().map(|r| r.iter().map(|c| Some(&**c)).collect()));
        let grid = layout::grid(&grid_rows, mtm);
        grid.setRowSpacing(10.0);
        let stack = layout::vstack(&[&grid], mtm);
        layout::insets(&stack, 6.0, 6.0, 6.0, 6.0);
        let scroll = NSScrollView::new(mtm);
        cui::auto(&scroll);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setDocumentView(Some(&stack));
        let clip = scroll.contentView();
        layout::activate(&[
            stack.topAnchor().constraintEqualToAnchor(&clip.topAnchor()),
            stack.leadingAnchor().constraintEqualToAnchor(&clip.leadingAnchor()),
            stack.trailingAnchor().constraintEqualToAnchor(&clip.trailingAnchor()),
            scroll.heightAnchor().constraintGreaterThanOrEqualToConstant(240.0),
        ]);
        scroll
    }

    /// The name field is for a new profile only.
    fn follow_how(&self) {
        let radios = self.radios.borrow();
        if let (Some(field), Some(new)) = (&*self.name_field.borrow(), radios.get(NEW)) {
            field.setEnabled(cui::checked(new));
        }
    }

    /// A folder row's Browse.
    fn browse(&self, row: usize, mtm: MainThreadMarker) {
        let Some(field) = self.fields.borrow().get(row).cloned() else { return };
        let now = PathBuf::from(cui::value(&field).trim());
        let pick = cui::Pick {
            folders: true,
            start: Some(now).filter(|p| p.is_dir()),
            message: cui::text(tr!(ImportPathsTo)),
            ..cui::Pick::default()
        };
        dialogs::open_panel(
            Some(&self.window),
            pick,
            move |paths| {
                if let Some(p) = paths.first() {
                    field.setStringValue(&ns(&p.to_string_lossy()));
                }
            },
            mtm,
        );
    }

    /// Import: the target, its question, then the import.
    fn import(&self, mtm: MainThreadMarker) {
        let target = match self.how.get() {
            NEW => {
                let names = crate::app::profile_names();
                let exists = |n: &str| names.iter().any(|m| m.as_deref() == Some(n));
                match wizard::check_profile_name(&self.name.borrow(), exists) {
                    Ok(name) => Target::NewProfile(name),
                    Err(message) => {
                        self.warn(&message, mtm);
                        if let Some(f) = &*self.name_field.borrow() {
                            self.window.makeFirstResponder(Some(f));
                        }
                        return;
                    }
                }
            }
            REPLACE => Target::Replace,
            _ => Target::Add,
        };
        let Some(question) = self.ready.borrow().as_ref().map(|b| {
            let known = known_keys();
            wizard::confirm(b, &target, |k| known.contains(k))
        }) else {
            return;
        };
        let (message, detail) = question.split_once("\n\n").unwrap_or((&question, ""));
        let style = if target == Target::Replace { cui::Style::Warning } else { cui::Style::Info };
        crate::profiles::confirm(Some(&self.window), style, message, detail, move |ok| {
            if ok {
                // once the question's sheet has gone
                crate::mainq::on_main(move || {
                    if let (Some(w), Some(mtm)) = (open_wizard(), MainThreadMarker::new()) {
                        w.finish(target, mtm);
                    }
                });
            }
        });
    }

    /// The import itself.
    fn finish(&self, target: Target, mtm: MainThreadMarker) {
        let Some(b) = self.ready.borrow_mut().take() else { return };
        match target {
            Target::Add => {
                let summary = with_core(|c| c.import_backup(&b));
                apply(with_core(|c| c.events()));
                self.window.close();
                if let Some(summary) = summary {
                    dialogs::tell(None, cui::Style::Info, &summary, "", mtm);
                }
            }
            Target::NewProfile(name) => {
                let portable = profile::current().portable_root.clone();
                let dirs = dirs_for(paths::GUI, Os::current(), Some(&name), portable.as_deref(), |k| {
                    std::env::var_os(k)
                });
                let layout = Layout::from_dirs(Gui::Mac, &dirs, portable, Some(name.clone()));
                match wizard::new_profile(&b, &layout) {
                    Ok(text) => {
                        self.window.close();
                        dialogs::tell(None, cui::Style::Info, &text, "", mtm);
                        crate::profiles::start_profile(Some(&name));
                    }
                    Err(e) => {
                        *self.ready.borrow_mut() = Some(b);
                        cui::sheet(Some(&self.window), cui::Style::Error, &e, "", &[], |_| {}, mtm);
                    }
                }
            }
            Target::Replace => match wizard::replace(&b, &super::this_layout(), super::now()) {
                Ok(()) => {
                    self.window.close();
                    super::restart_after_quit();
                }
                Err(e) => {
                    *self.ready.borrow_mut() = Some(b);
                    cui::sheet(Some(&self.window), cui::Style::Error, &e, "", &[], |_| {}, mtm);
                }
            },
        }
    }

    fn closed(&self) {
        if let Some(o) = self.observer.borrow_mut().take() {
            dialogs::forget(&o);
        }
        dialogs::retire(self.id);
        OPEN.with(|o| o.borrow_mut().take());
    }
}

/// Reads and checks the zip on a worker; the wizard goes on with it.
fn read_zip(path: PathBuf) {
    if let Some(w) = open_wizard() {
        w.set_busy(true);
    }
    std::thread::spawn(move || {
        let result = wizard::open_zip(&path);
        crate::mainq::on_main(move || {
            if let (Some(w), Some(mtm)) = (open_wizard(), MainThreadMarker::new()) {
                w.opened_zip(result, mtm);
            }
        });
    });
}

//! The category list on the left, µTorrent 2.2.1's tree as a flat list: Torrents, Downloading,
//! Completed, Active and Inactive with their counts, then the Labels: "No Label" and every
//! label in use, then the Tags (D76): "No Tag" and every known tag, then the Feeds (all feeds'
//! items, then each feed's), as the Win32 tree shows them. The Tags heading has a New Tag
//! button at its end, the selected tag's row a Delete Tag button, as its right-click menu.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use rookparcel_frontend::icons::{UiIcon, category_icon};
use rookparcel_frontend::lang;
use rookparcel_frontend::model::{Filter, TorrentList};
use rookparcel_frontend::rss::FeedId;
use rookparcel_frontend::status::Category;
use rookparcel_frontend::tr;

/// The window action (`win.`) that deletes the tag named by its string parameter, after
/// asking (D76): the selected tag row's button and Delete key.
pub const DELETE_TAG_ACTION: &str = "tag-delete-named";

/// What a row shows in the main list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Torrents(Filter),
    /// A feed's items (`None`: every feed's), µTorrent's way of listing them.
    Feed(Option<FeedId>),
}

/// Called for a right click on a feed row (after it was picked): the feed (`None`: the Feeds
/// row), the widget and where.
pub type FeedMenu = Rc<dyn Fn(Option<FeedId>, &gtk::Widget, f64, f64)>;

/// Called for a right click on the Tags group (D76): the tag of the row (picked first; `None`
/// for the Tags heading and No Tag), the widget and where.
pub type TagMenu = Rc<dyn Fn(Option<String>, &gtk::Widget, f64, f64)>;

pub struct Sidebar {
    pub widget: gtk::ListBox,
    /// What each row picks, by row index (`None` for the Labels and Tags headings).
    rows: RefCell<Vec<(Option<Pick>, gtk::Label)>>,
    /// The Tags heading's row index.
    tags_heading: Cell<usize>,
    /// The tag rows' delete buttons, shown while their row is selected.
    delete_buttons: RefCell<Vec<(gtk::ListBoxRow, gtk::Button)>>,
    /// The labels, tags and feeds the rows were built for.
    labels: RefCell<Vec<String>>,
    tags: RefCell<Vec<String>>,
    feeds: RefCell<Vec<(FeedId, String)>>,
    /// The Suspicious row is there (under Torrents, while the fake download check held or
    /// marked any torrent, D93).
    suspicious: Cell<bool>,
    /// The row picked last.
    current: RefCell<Pick>,
    /// Rows are being rebuilt: their selection changes are not the user's.
    rebuilding: Cell<bool>,
}

impl Sidebar {
    /// `on_select` gets what each row the user picks shows; `feed_menu` the right clicks on the
    /// Feeds rows, `tag_menu` those on the Tags group.
    pub fn new(on_select: impl Fn(Pick) + 'static, feed_menu: FeedMenu, tag_menu: TagMenu) -> Rc<Sidebar> {
        let widget = gtk::ListBox::new();
        widget.set_selection_mode(gtk::SelectionMode::Single);
        widget.add_css_class("navigation-sidebar");
        let sidebar = Rc::new(Sidebar {
            widget,
            rows: RefCell::default(),
            tags_heading: Cell::new(usize::MAX),
            delete_buttons: RefCell::default(),
            labels: RefCell::default(),
            tags: RefCell::default(),
            feeds: RefCell::default(),
            suspicious: Cell::new(false),
            current: RefCell::new(Pick::Torrents(Filter::default())),
            rebuilding: Cell::new(false),
        });
        let weak = Rc::downgrade(&sidebar);
        sidebar.widget.connect_row_selected(move |_, row| {
            let Some(s) = weak.upgrade() else { return };
            s.show_delete_button(row);
            let Some(row) = row else { return };
            if s.rebuilding.get() {
                return;
            }
            let pick = s.rows.borrow().get(row.index() as usize).and_then(|(p, _)| p.clone());
            if let Some(p) = pick {
                *s.current.borrow_mut() = p.clone();
                on_select(p);
            }
        });
        let click = gtk::GestureClick::new();
        click.set_button(3);
        let weak = Rc::downgrade(&sidebar);
        click.connect_pressed(move |g, _, x, y| {
            let Some(s) = weak.upgrade() else { return };
            let Some(row) = s.widget.row_at_y(y as i32) else { return };
            let index = row.index() as usize;
            let pick = s.rows.borrow().get(index).and_then(|(p, _)| p.clone());
            let Some(w) = g.widget() else { return };
            match pick {
                Some(Pick::Feed(feed)) => {
                    s.widget.select_row(Some(&row));
                    feed_menu(feed, &w, x, y);
                }
                Some(Pick::Torrents(Filter::Tag(tag))) => {
                    s.widget.select_row(Some(&row));
                    tag_menu((!tag.is_empty()).then_some(tag), &w, x, y);
                }
                None if index == s.tags_heading.get() => tag_menu(None, &w, x, y),
                _ => {}
            }
        });
        sidebar.widget.add_controller(click);
        // Delete on a selected tag row is its Delete Tag (the torrent list's Delete is off while
        // the list has the focus)
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(&sidebar);
        keys.connect_key_pressed(move |_, key, _, state| {
            use gtk::gdk::{Key, ModifierType};
            let modifiers = ModifierType::CONTROL_MASK
                | ModifierType::SHIFT_MASK
                | ModifierType::ALT_MASK
                | ModifierType::SUPER_MASK;
            let Some(s) = weak.upgrade() else { return gtk::glib::Propagation::Proceed };
            if state.intersects(modifiers) || !matches!(key, Key::Delete | Key::KP_Delete) {
                return gtk::glib::Propagation::Proceed;
            }
            let Some(row) = s.widget.selected_row() else { return gtk::glib::Propagation::Proceed };
            let tag = s.rows.borrow().get(row.index() as usize).and_then(|(p, _)| deletable_tag(p.as_ref()));
            let Some(tag) = tag else { return gtk::glib::Propagation::Proceed };
            let _ = s.widget.activate_action(&format!("win.{DELETE_TAG_ACTION}"), Some(&tag.to_variant()));
            gtk::glib::Propagation::Stop
        });
        sidebar.widget.add_controller(keys);
        sidebar.rebuild(&[], &[], &[], false);
        sidebar
    }

    /// Shows the delete button of `selected`'s row only.
    fn show_delete_button(&self, selected: Option<&gtk::ListBoxRow>) {
        for (row, button) in self.delete_buttons.borrow().iter() {
            button.set_visible(Some(row) == selected);
        }
    }

    /// What the list shows now.
    pub fn current(&self) -> Pick {
        self.current.borrow().clone()
    }

    /// Updates the counts; rebuilds the rows when the labels in use, the known tags or the
    /// feeds changed.
    pub fn update(&self, list: &TorrentList, feeds: &[(FeedId, String)]) {
        let labels = list.labels();
        let names: Vec<String> = labels.iter().map(|(l, _)| l.clone()).collect();
        let tags = list.tag_counts();
        let suspicious = list.suspicious() > 0;
        let changed = *self.labels.borrow() != names
            || *self.feeds.borrow() != feeds
            || self.suspicious.get() != suspicious
            || !self.tags.borrow().iter().eq(tags.iter().map(|(t, _)| t));
        if changed {
            let tag_names: Vec<String> = tags.iter().map(|(t, _)| t.clone()).collect();
            self.rebuild(&names, &tag_names, feeds, suspicious);
        }
        let labelled: usize = labels.iter().map(|(_, n)| n).sum();
        for (pick, label) in self.rows.borrow().iter() {
            let text = match pick {
                Some(Pick::Torrents(Filter::Category(c))) => format!("{} ({})", c.label(), list.count(*c)),
                Some(Pick::Torrents(Filter::Label(l))) if l.is_empty() => {
                    format!("{} ({})", tr!(CatNoLabel), list.len() - labelled)
                }
                Some(Pick::Torrents(Filter::Label(l))) => {
                    let n = labels.iter().find(|(x, _)| x == l).map_or(0, |(_, n)| *n);
                    format!("{l} ({n})")
                }
                Some(Pick::Torrents(Filter::Tag(t))) if t.is_empty() => {
                    format!("{} ({})", tr!(CatNoTag), list.untagged())
                }
                Some(Pick::Torrents(Filter::Tag(t))) => {
                    let n = tags.iter().find(|(x, _)| x == t).map_or(0, |(_, n)| *n);
                    format!("{t} ({n})")
                }
                Some(Pick::Torrents(Filter::Suspicious)) => {
                    format!("{} ({})", tr!(CatSuspicious), list.suspicious())
                }
                _ => continue,
            };
            if label.text() != text {
                label.set_text(&text);
            }
        }
    }

    /// `suspicious`: the Suspicious row under the categories (D93).
    fn rebuild(&self, labels: &[String], tags: &[String], feeds: &[(FeedId, String)], suspicious: bool) {
        self.rebuilding.set(true);
        while let Some(row) = self.widget.row_at_index(0) {
            self.widget.remove(&row);
        }
        // the Tags group (D76): after the categories (and Suspicious), the Labels heading, No
        // Label and the labels
        let tags_heading = Category::ALL.len() + usize::from(suspicious) + 2 + labels.len();
        let mut rows = Vec::new();
        let mut delete_buttons = Vec::new();
        let mut add = |pick: Option<Pick>, text: &str, icon: UiIcon, indent: bool, heading: bool| {
            let label = gtk::Label::new(Some(text));
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let content = crate::icons::with_icon(icon, &label);
            if indent {
                content.set_margin_start(14);
            }
            // the Tags heading's New Tag... (it only makes the tag) and a tag's Delete Tag at the
            // row's end
            let row = gtk::ListBoxRow::new();
            let button = if rows.len() == tags_heading {
                let b = row_button("list-add-symbolic", tr!(MenuNewTag));
                b.set_action_name(Some("win.tag-create"));
                Some(b)
            } else if let Some(tag) = deletable_tag(pick.as_ref()) {
                let b = row_button("user-trash-symbolic", tr!(MenuDeleteTag));
                b.set_action_name(Some(&format!("win.{DELETE_TAG_ACTION}")));
                b.set_action_target_value(Some(&tag.to_variant()));
                b.set_visible(false);
                delete_buttons.push((row.clone(), b.clone()));
                Some(b)
            } else {
                None
            };
            if let Some(b) = button {
                label.set_hexpand(true);
                content.append(&b);
            }
            row.set_child(Some(&content));
            if heading {
                label.add_css_class("heading");
                content.set_margin_top(8);
            }
            if pick.is_none() {
                row.set_selectable(false);
                row.set_activatable(false);
            }
            self.widget.append(&row);
            rows.push((pick, label));
        };
        for (i, c) in Category::ALL.iter().enumerate() {
            add(Some(Pick::Torrents(Filter::Category(*c))), c.label(), category_icon(*c), i > 0, false);
        }
        // the torrents the fake download check held or marked (D93), while there are any; no
        // symbol of the set says warning: Skip's stands in, as in the Win32 tree
        if suspicious {
            let text = format!("{} (0)", tr!(CatSuspicious));
            add(Some(Pick::Torrents(Filter::Suspicious)), &text, UiIcon::Suspicious, true, false);
        }
        add(None, tr!(CatLabels), UiIcon::Labels, false, true);
        let no_label = Some(Pick::Torrents(Filter::Label(String::new())));
        add(no_label, tr!(CatNoLabel), UiIcon::NoLabel, true, false);
        for l in labels {
            add(Some(Pick::Torrents(Filter::Label(l.clone()))), l, UiIcon::Labels, true, false);
        }
        // the Tags group: no symbol of its own yet, the Labels' stand in
        add(None, tr!(CatTags), UiIcon::Labels, false, true);
        let no_tag = Some(Pick::Torrents(Filter::Tag(String::new())));
        add(no_tag, tr!(CatNoTag), UiIcon::NoLabel, true, false);
        for t in tags {
            add(Some(Pick::Torrents(Filter::Tag(t.clone()))), t, UiIcon::Labels, true, false);
        }
        // the Feeds row lists every feed's items, as the Win32 tree's Feeds node
        add(Some(Pick::Feed(None)), tr!(CatFeeds), UiIcon::Feeds, false, true);
        for (id, name) in feeds {
            add(Some(Pick::Feed(Some(*id))), name, UiIcon::Feeds, true, false);
        }
        let current = self.current.borrow().clone();
        let index = rows.iter().position(|(p, _)| p.as_ref() == Some(&current));
        if index.is_none() {
            // what was shown went away
            *self.current.borrow_mut() = Pick::Torrents(Filter::default());
        }
        *self.rows.borrow_mut() = rows;
        *self.delete_buttons.borrow_mut() = delete_buttons;
        *self.labels.borrow_mut() = labels.to_vec();
        *self.tags.borrow_mut() = tags.to_vec();
        self.tags_heading.set(tags_heading);
        *self.feeds.borrow_mut() = feeds.to_vec();
        self.suspicious.set(suspicious);
        self.widget.select_row(self.widget.row_at_index(index.unwrap_or(0) as i32).as_ref());
        self.show_delete_button(self.widget.selected_row().as_ref());
        self.rebuilding.set(false);
    }
}

/// The tag a row's Delete Tag deletes: a tag's row, not No Tag's or another row's.
fn deletable_tag(pick: Option<&Pick>) -> Option<String> {
    match pick {
        Some(Pick::Torrents(Filter::Tag(tag))) if !tag.is_empty() => Some(tag.clone()),
        _ => None,
    }
}

/// A small flat button with `icon` (symbolic: it follows the theme's colours) at a row's end,
/// its tooltip `text`, a menu item's.
fn row_button(icon: &str, text: &str) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("flat");
    b.add_css_class("pa-row-button");
    b.set_valign(gtk::Align::Center);
    b.set_halign(gtk::Align::End);
    b.set_focus_on_click(false);
    b.set_tooltip_text(Some(&tip(text)));
    b
}

/// A menu item's text as a button's tooltip: no mnemonic and no "..." (the button acts at once
/// or opens what the item opens).
fn tip(text: &str) -> String {
    let plain = lang::plain(text);
    plain.trim_end().trim_end_matches("...").trim_end_matches('\u{2026}').trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// D76: only a tag's row has a Delete Tag button and key; No Tag, a label and the
    /// categories do not.
    #[test]
    fn only_a_tag_row_is_deletable() {
        let tag = Pick::Torrents(Filter::Tag("linux".into()));
        assert_eq!(deletable_tag(Some(&tag)).as_deref(), Some("linux"));
        assert_eq!(deletable_tag(Some(&Pick::Torrents(Filter::Tag(String::new())))), None);
        assert_eq!(deletable_tag(Some(&Pick::Torrents(Filter::Label("linux".into())))), None);
        assert_eq!(deletable_tag(Some(&Pick::Torrents(Filter::default()))), None);
        assert_eq!(deletable_tag(Some(&Pick::Feed(None))), None);
        assert_eq!(deletable_tag(None), None);
    }

    /// The buttons' tooltips are their menu items' texts without the mnemonic and the "...".
    #[test]
    fn the_buttons_tips_are_the_menu_texts() {
        assert_eq!(tip("&New Tag..."), "New Tag");
        assert_eq!(tip("&Delete Tag"), "Delete Tag");
        assert_eq!(tip("新建标签(&N)..."), "新建标签");
        assert_eq!(tip("Nouvelle étiquette\u{2026}"), "Nouvelle étiquette");
        assert_eq!(tip("R&&B"), "R&B");
    }
}

//! Help > Donate: open a provider directly or read the project's donation page.

use gtk::gio;
use gtk::prelude::*;
use rookparcel_frontend::lang::{self, gtk_mnemonic};
use rookparcel_frontend::{tr, update};

/// Shows the window over `parent`.
pub fn show(parent: &impl IsA<gtk::Window>) {
    let window = gtk::Window::builder()
        .title(lang::plain(tr!(MenuDonate)))
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .build();
    crate::app::lock_key(&window);
    let text = gtk::Label::builder()
        .label(tr!(DonateText))
        .wrap(true)
        .max_width_chars(60)
        .xalign(0.0)
        .selectable(false)
        .build();
    let methods = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    methods.set_homogeneous(true);
    for (name, url) in update::DONATION_METHODS {
        methods.append(&link_button(&window, name, url));
    }
    let open = link_button(&window, tr!(DonateOpen), update::DONATE_URL);
    let close = gtk::Button::with_mnemonic(&gtk_mnemonic(tr!(BtnClose)));
    close.connect_clicked({
        let window = window.downgrade();
        move |_| {
            if let Some(w) = window.upgrade() {
                w.close();
            }
        }
    });
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&open);
    buttons.append(&close);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 14);
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.append(&text);
    body.append(&methods);
    body.append(&buttons);
    window.set_child(Some(&body));
    window.set_default_widget(Some(&open));
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(gtk::NamedAction::new("window.close")),
    ));
    window.add_controller(keys);
    window.present();
    open.grab_focus();
}

fn link_button(window: &gtk::Window, label: &str, url: &'static str) -> gtk::Button {
    let button = gtk::Button::with_mnemonic(&gtk_mnemonic(label));
    let window = window.downgrade();
    button.connect_clicked(move |_| {
        let Some(w) = window.upgrade() else { return };
        gtk::UriLauncher::new(url).launch(w.transient_for().as_ref(), None::<&gio::Cancellable>, |r| {
            if let Err(e) = r {
                eprintln!("cannot open the link: {e}");
            }
        });
        w.close();
    });
    button
}

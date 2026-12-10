use gtk::{gdk, glib, prelude::*};

/// Keep the same two read-only operations for document text and the page field.
pub(super) fn attach<W: IsA<gtk::Widget> + Clone>(
    widget: &W,
    selection: impl Fn(&W) -> Option<String> + Clone + 'static,
    select_all: impl Fn(&W) + Clone + 'static,
) {
    let weak = widget.downgrade();
    let show = move |x: i32, y: i32, pointer: bool| {
        let Some(anchor) = weak.upgrade() else { return };
        let selected = selection(&anchor);
        let menu = gtk::Popover::builder().has_arrow(false).build();
        menu.add_css_class("text-menu");
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 2);
        rows.set_focusable(pointer);
        rows.set_width_request(230);
        let copy = row(&rows, "Copy");
        copy.set_sensitive(selected.is_some());
        let clipboard = anchor.clipboard();
        let popup = menu.downgrade();
        copy.connect_clicked(move |_| {
            if let Some(text) = &selected {
                clipboard.set_text(text);
            }
            if let Some(p) = popup.upgrade() {
                p.popdown();
            }
        });
        let all = row(&rows, "Select All");
        let popup = menu.downgrade();
        let target = anchor.downgrade();
        let select_all = select_all.clone();
        all.connect_clicked(move |_| {
            if let Some(p) = popup.upgrade() {
                p.popdown();
            }
            if let Some(w) = target.upgrade() {
                select_all(&w);
            }
        });
        if let Some(window) = anchor.root().and_downcast::<gtk::ApplicationWindow>()
            && let Some(find) = window.lookup_action("find").filter(|a| a.is_enabled())
        {
            let button = row(&rows, "Find");
            let popup = menu.downgrade();
            button.connect_clicked(move |_| {
                if let Some(p) = popup.upgrade() {
                    p.popdown();
                }
                let find = find.clone();
                glib::idle_add_local_once(move || find.activate(None));
            });
            let source = row(&rows, "View Source");
            let popup = menu.downgrade();
            let window = window.downgrade();
            source.connect_clicked(move |_| {
                if let Some(p) = popup.upgrade() {
                    p.popdown();
                }
                if let Some(w) = window.upgrade() {
                    glib::idle_add_local_once(move || {
                        let _ = gtk::prelude::WidgetExt::activate_action(&w, "doc.source", None);
                    });
                }
            });
        }
        menu.set_child(Some(&rows));
        menu.set_parent(&anchor);
        let gap = if pointer { 8 } else { 0 };
        menu.set_pointing_to(Some(&gdk::Rectangle::new(
            x - gap,
            y - gap,
            2 * gap + 1,
            2 * gap + 1,
        )));
        menu.connect_closed(|p| p.unparent());
        menu.popup();
        if pointer {
            rows.grab_focus();
        }
    };
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .build();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pointer = show.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        pointer(x as i32, y as i32, true);
    });
    widget.add_controller(click);
    let hold = gtk::GestureLongPress::new();
    hold.set_touch_only(true);
    hold.set_propagation_phase(gtk::PropagationPhase::Capture);
    let touch = show.clone();
    hold.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        touch(x as i32, y as i32, true);
    });
    widget.add_controller(hold);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |_, key, _, mods| {
        if key == gdk::Key::Menu
            || (key == gdk::Key::F10 && mods.contains(gdk::ModifierType::SHIFT_MASK))
        {
            show(8, 8, false);
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    widget.add_controller(keys);
}

fn row(rows: &gtk::Box, name: &str) -> gtk::Button {
    let button = gtk::Button::with_label(name);
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_xalign(0.);
    }
    rows.append(&button);
    button
}

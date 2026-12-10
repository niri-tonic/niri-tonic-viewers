use gtk::{gdk, glib, prelude::*};

/// Keep the same two read-only operations for document text and the page field.
pub(super) fn attach<W: IsA<gtk::Widget> + Clone>(
    widget: &W,
    selection: impl Fn(&W) -> Option<String> + Clone + 'static,
    select_all: impl Fn(&W) + Clone + 'static,
) {
    attach_inner(widget, selection, select_all, None);
}

pub(super) fn attach_pdf<W: IsA<gtk::Widget> + Clone>(
    widget: &W,
    selection: impl Fn(&W) -> Option<String> + Clone + 'static,
    select_all: impl Fn(&W) + Clone + 'static,
    has_text: impl Fn() -> bool + 'static,
) {
    attach_inner(
        widget,
        selection,
        select_all,
        Some(std::rc::Rc::new(has_text)),
    );
}

fn attach_inner<W: IsA<gtk::Widget> + Clone>(
    widget: &W,
    selection: impl Fn(&W) -> Option<String> + Clone + 'static,
    select_all: impl Fn(&W) + Clone + 'static,
    pdf_text: Option<std::rc::Rc<dyn Fn() -> bool>>,
) {
    let weak = widget.downgrade();
    let show = move |x: i32, y: i32, pointer: bool, event: Option<gdk::Event>| {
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
        all.set_sensitive(pdf_text.as_ref().is_none_or(|has_text| has_text()));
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
        }
        if let Some(window) = anchor.root().and_downcast::<gtk::ApplicationWindow>() {
            if let Some(zoom) = window.lookup_action("pdf-zoom")
                && pdf_text.is_some()
            {
                let category = gtk::Expander::builder()
                    .label("Zoom")
                    .css_classes(["zoom-category"])
                    .build();
                let choices = gtk::Box::new(gtk::Orientation::Vertical, 2);
                let mut first = None;
                for (value, name) in super::pdf::ZOOM {
                    let b = gtk::CheckButton::with_label(name);
                    b.set_group(first.as_ref());
                    first.get_or_insert_with(|| b.clone());
                    zoom.bind_property("state", &b, "active")
                        .transform_to(move |_, state: glib::Variant| {
                            state.get::<u32>().map(|v| v == value)
                        })
                        .sync_create()
                        .build();
                    let popup = menu.downgrade();
                    let zoom = zoom.clone();
                    b.connect_activate(move |_| {
                        zoom.activate(Some(&value.to_variant()));
                        if let Some(p) = popup.upgrade() {
                            p.popdown();
                        }
                    });
                    choices.append(&b);
                }
                category.set_child(Some(&choices));
                rows.append(&category);
            } else if window.lookup_action("pdf-zoom").is_none()
                && window.lookup_action("find").is_some_and(|a| a.is_enabled())
            {
                let source = row(&rows, "View Source");
                let popup = menu.downgrade();
                let window = window.downgrade();
                source.connect_clicked(move |_| {
                    if let Some(p) = popup.upgrade() {
                        p.popdown();
                    }
                    if let Some(w) = window.upgrade() {
                        glib::idle_add_local_once(move || {
                            let _ =
                                gtk::prelude::WidgetExt::activate_action(&w, "doc.source", None);
                        });
                    }
                });
            }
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
        if pointer {
            guard_pointer_hover(&menu, event);
        }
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
        pointer(x as i32, y as i32, true, gesture.current_event());
    });
    widget.add_controller(click);
    let hold = gtk::GestureLongPress::new();
    hold.set_touch_only(true);
    hold.set_propagation_phase(gtk::PropagationPhase::Capture);
    let touch = show.clone();
    hold.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        touch(x as i32, y as i32, true, gesture.current_event());
    });
    widget.add_controller(hold);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |_, key, _, mods| {
        if key == gdk::Key::Menu
            || (key == gdk::Key::F10 && mods.contains(gdk::ModifierType::SHIFT_MASK))
        {
            show(8, 8, false, None);
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    widget.add_controller(keys);
}

// Compare physical positions in the same surface space. A popup can flip
// while mapping, sending enter/motion events without the pointer moving.
fn surface_point(
    mut surface: gdk::Surface,
    mut x: f64,
    mut y: f64,
) -> Option<(gdk::Surface, f64, f64)> {
    while let Ok(popup) = surface.clone().dynamic_cast::<gdk::Popup>() {
        x += f64::from(popup.position_x());
        y += f64::from(popup.position_y());
        surface = popup.parent()?;
    }
    Some((surface, x, y))
}

fn guard_pointer_hover(menu: &gtk::Popover, event: Option<gdk::Event>) {
    menu.add_css_class("pointer-pending");
    let origin = event.and_then(|e| {
        let (x, y) = e.position()?;
        surface_point(e.surface()?, x, y)
    });
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = menu.downgrade();
    // In particular, do NOT arm on enter: Niri can deliver a crossing while
    // placing the new popup even though the mouse has stayed on the click.
    motion.connect_motion(move |controller, _, _| {
        if let Some(e) = controller
            .current_event()
            .filter(|e| e.event_type() == gdk::EventType::MotionNotify)
            && let Some((x, y)) = e.position()
            && let Some((surface, x, y)) = e.surface().and_then(|s| surface_point(s, x, y))
            && origin.as_ref().is_none_or(|(s, ox, oy)| {
                s == &surface && ((x - ox).abs() > 2. || (y - oy).abs() > 2.)
            })
            && let Some(p) = weak.upgrade()
        {
            p.remove_css_class("pointer-pending");
        }
    });
    menu.add_controller(motion);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = menu.downgrade();
    keys.connect_key_pressed(move |_, _, _, _| {
        if let Some(p) = weak.upgrade() {
            p.remove_css_class("pointer-pending");
        }
        glib::Propagation::Proceed
    });
    menu.add_controller(keys);
}

fn row(rows: &gtk::Box, name: &str) -> gtk::Button {
    let button = gtk::Button::with_label(name);
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_xalign(0.);
    }
    rows.append(&button);
    button
}

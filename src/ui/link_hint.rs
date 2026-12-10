use crate::viewers::markdown::LinkHint;
use gtk::{gdk, glib, pango, prelude::*};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Default)]
struct Hover {
    index: Option<usize>,
    timer: Option<glib::SourceId>,
    popup: Option<gtk::Popover>,
}

impl Hover {
    fn clear(&mut self) {
        self.index = None;
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        if let Some(popup) = self.popup.take() {
            popup.unparent();
        }
    }
}

pub(super) fn attach(label: &gtk::Label, hints: Vec<LinkHint>) {
    if hints.is_empty() {
        return;
    }
    // GTK's native pointer delay is fixed. Keep its keyboard tooltip and
    // use a local, non-interactive popup for pointer hover only.
    label.connect_query_tooltip(|w, _, _, keyboard, _| {
        if !keyboard {
            w.stop_signal_emission_by_name("query-tooltip");
        }
        false
    });
    let hover = Rc::new(RefCell::new(Hover::default()));
    let controller = gtk::EventControllerMotion::new();
    controller.set_name(Some("markdown-link-hover"));
    let state = hover.clone();
    controller.connect_motion(move |motion, x, y| {
        let Some(label) = motion.widget().and_downcast::<gtk::Label>() else {
            return;
        };
        let (ox, oy) = label.layout_offsets();
        let scale = f64::from(pango::SCALE);
        let (inside, index, _) = label.layout().xy_to_index(
            ((x - f64::from(ox)) * scale) as i32,
            ((y - f64::from(oy)) * scale) as i32,
        );
        let next = if inside {
            hints
                .iter()
                .position(|h| h.range.contains(&(index as usize)))
        } else {
            None
        };
        let mut current = state.borrow_mut();
        if current.index == next {
            return;
        }
        current.clear();
        let Some(i) = next else {
            return;
        };
        current.index = next;
        let text = hints[i].text.clone();
        let anchor = label.downgrade();
        let state = Rc::downgrade(&state);
        current.timer = Some(glib::timeout_add_local_once(
            Duration::from_millis(250),
            move || {
                let Some(state) = state.upgrade() else {
                    return;
                };
                state.borrow_mut().timer.take();
                let Some(label) = anchor.upgrade().filter(|w| w.is_mapped()) else {
                    return;
                };
                let content = gtk::Label::builder()
                    .label(&text)
                    .wrap(true)
                    .wrap_mode(pango::WrapMode::WordChar)
                    .max_width_chars(64)
                    .build();
                let popup = gtk::Popover::builder()
                    .child(&content)
                    .css_classes(["link-hint"])
                    .accessible_role(gtk::AccessibleRole::Tooltip)
                    .autohide(false)
                    .has_arrow(false)
                    .can_target(false)
                    .focusable(false)
                    .position(gtk::PositionType::Bottom)
                    .build();
                popup.set_parent(&label);
                popup.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32 + 10, 1, 1)));
                popup.popup();
                state.borrow_mut().popup = Some(popup);
            },
        ));
    });
    let state = hover.clone();
    controller.connect_leave(move |_| state.borrow_mut().clear());
    label.add_controller(controller);
    label.connect_unmap(move |_| hover.borrow_mut().clear());
}

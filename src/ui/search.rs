use gtk::{gdk, gio, glib, graphene, pango, prelude::*};
use std::{cell::RefCell, ops::Range, rc::Rc};

/// One action and at most one transient find window per viewer window.
pub(super) struct Search {
    action: gio::SimpleAction,
    dialog: glib::WeakRef<gtk::Window>,
    labels: RefCell<Vec<gtk::Label>>,
}

impl Search {
    pub fn install(parent: &gtk::ApplicationWindow) -> Rc<Self> {
        let action = gio::SimpleAction::new("find", None);
        action.set_enabled(false);
        parent.add_action(&action);
        let search = Rc::new(Self {
            action,
            dialog: Default::default(),
            labels: Default::default(),
        });
        let weak = Rc::downgrade(&search);
        let parent = parent.downgrade();
        search.action.connect_activate(move |_, _| {
            if let (Some(s), Some(w)) = (weak.upgrade(), parent.upgrade()) {
                if let Some(dialog) = s.dialog.upgrade() {
                    dialog.close();
                } else {
                    s.open(&w);
                }
            }
        });
        search
    }

    pub fn set_document(&self, labels: &[gtk::Label]) {
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.close();
        }
        self.labels.replace(labels.to_vec());
        self.action.set_enabled(!labels.is_empty());
    }

    fn open(self: &Rc<Self>, parent: &gtk::ApplicationWindow) {
        let dialog = gtk::Window::builder()
            .title("Find")
            .transient_for(parent)
            .modal(true)
            .destroy_with_parent(true)
            .decorated(false)
            .resizable(false)
            .default_width(440)
            .css_classes(["dialog-window"])
            .build();
        self.dialog.set(Some(&dialog));
        let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
        body.add_css_class("dialog-body");
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let title = gtk::Label::builder()
            .label("Find in document")
            .hexpand(true)
            .xalign(0.)
            .build();
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.add_css_class("close-control");
        close.set_tooltip_text(Some("Close search"));
        let handle = gtk::WindowHandle::builder()
            .child(&title)
            .hexpand(true)
            .build();
        handle.set_cursor_from_name(Some("grab"));
        header.append(&handle);
        header.append(&close);
        body.append(&header);
        let entry = gtk::Entry::builder()
            .placeholder_text("Search text")
            .hexpand(true)
            .build();
        entry.update_property(&[gtk::accessible::Property::Label("Find in document")]);
        body.append(&entry);
        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let status = gtk::Label::builder()
            .hexpand(true)
            .xalign(0.)
            .css_classes(["muted"])
            .build();
        let prev = gtk::Button::with_label("Previous");
        let next = gtk::Button::with_label("Next");
        footer.append(&status);
        footer.append(&prev);
        footer.append(&next);
        body.append(&footer);
        dialog.set_child(Some(&body));

        let matches = Rc::new(RefCell::new(Matches {
            empty_query: true,
            ..Matches::default()
        }));
        // The callbacks share the index; none holds a strong reference to its own button.
        let update = {
            let (matches, status, prev, next) = (
                matches.clone(),
                status.downgrade(),
                prev.downgrade(),
                next.downgrade(),
            );
            move || {
                let m = matches.borrow();
                if let (Some(status), Some(prev), Some(next)) =
                    (status.upgrade(), prev.upgrade(), next.upgrade())
                {
                    status.set_text(&m.status());
                    prev.set_sensitive(m.hits.len() > 1);
                    next.set_sensitive(m.hits.len() > 1);
                }
            }
        };
        update();
        let step = {
            let matches = matches.clone();
            let update = update.clone();
            move |forward| {
                matches.borrow_mut().step(forward);
                update();
            }
        };
        let search = Rc::downgrade(self);
        entry.connect_changed({
            let matches = matches.clone();
            move |e| {
                if let Some(s) = search.upgrade() {
                    matches.borrow_mut().query(&s.labels.borrow(), &e.text());
                    update();
                }
            }
        });
        prev.connect_clicked({
            let step = step.clone();
            move |_| step(false)
        });
        next.connect_clicked({
            let step = step.clone();
            move |_| step(true)
        });
        entry.connect_activate({
            let step = step.clone();
            move |_| step(true)
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = dialog.downgrade();
        keys.connect_key_pressed(move |_, key, _, mods| {
            if key == gdk::Key::Escape
                || (key == gdk::Key::f && mods.contains(gdk::ModifierType::CONTROL_MASK))
            {
                if let Some(w) = weak.upgrade() {
                    w.close();
                }
            } else if key == gdk::Key::Return && mods.contains(gdk::ModifierType::SHIFT_MASK) {
                step(false);
            } else {
                return glib::Propagation::Proceed;
            }
            glib::Propagation::Stop
        });
        dialog.add_controller(keys);
        let weak = dialog.downgrade();
        close.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close()
            }
        });
        let weak = Rc::downgrade(self);
        dialog.connect_close_request(move |_| {
            matches.borrow_mut().unhighlight();
            if let Some(s) = weak.upgrade() {
                s.dialog.set(None);
            }
            glib::Propagation::Proceed
        });
        dialog.present();
        entry.grab_focus();
    }
}

#[derive(Default)]
struct Matches {
    hits: Vec<(gtk::Label, Range<usize>)>,
    current: usize,
    empty_query: bool,
}
impl Matches {
    fn query(&mut self, labels: &[gtk::Label], query: &str) {
        self.unhighlight();
        self.hits.clear();
        self.current = 0;
        self.empty_query = query.is_empty();
        if self.empty_query {
            return;
        }
        if let Ok(pattern) = regex::RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()
        {
            for label in labels {
                let text = label.text();
                self.hits
                    .extend(pattern.find_iter(&text).map(|m| (label.clone(), m.range())));
            }
        }
        self.highlight();
    }
    fn status(&self) -> String {
        if self.empty_query {
            String::new()
        } else if self.hits.is_empty() {
            "No matches".into()
        } else {
            format!("{} / {}", self.current + 1, self.hits.len())
        }
    }
    fn step(&mut self, forward: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        self.unhighlight();
        self.current = (self.current + if forward { 1 } else { n - 1 }) % n;
        self.highlight();
    }
    fn unhighlight(&self) {
        if let Some((label, _)) = self.hits.get(self.current) {
            label.set_attributes(None);
        }
    }
    fn highlight(&self) {
        let Some((label, range)) = self.hits.get(self.current) else {
            return;
        };
        let attrs = pango::AttrList::new();
        for mut attr in [
            pango::AttrColor::new_background(0xebeb, 0xcbcb, 0x8b8b),
            pango::AttrColor::new_foreground(0x2e2e, 0x3434, 0x4040),
        ] {
            attr.set_start_index(range.start as u32);
            attr.set_end_index(range.end as u32);
            attrs.insert(attr);
        }
        label.set_attributes(Some(&attrs));
        let rect = label.layout().index_to_pos(range.start as i32);
        let (x, y) = label.layout_offsets();
        let point = graphene::Point::new(
            (x + rect.x() / pango::SCALE) as f32,
            (y + rect.y() / pango::SCALE) as f32,
        );
        let mut ancestor = label.parent();
        while let Some(w) = ancestor {
            if let Some(scroll) = w.downcast_ref::<gtk::ScrolledWindow>()
                && let Some(p) = label.compute_point(scroll, &point)
            {
                for (adj, pos, size) in [
                    (scroll.hadjustment(), p.x(), 12),
                    (scroll.vadjustment(), p.y(), rect.height() / pango::SCALE),
                ] {
                    let start = adj.value() + f64::from(pos);
                    adj.clamp_page(start - 4., start + f64::from(size) + 4.);
                }
            }
            ancestor = w.parent();
        }
    }
}

use gtk::{gdk, gio, glib, graphene, pango, prelude::*};
use std::{borrow::Cow, cell::RefCell, ops::Range, rc::Rc};

/// One searchable section of a document (a rendered label or a PDF page).
pub(super) trait Target {
    fn content(&self) -> Cow<'_, str>;
    fn mark(&self, range: Option<Range<usize>>);
}

/// One action and at most one transient find window per viewer window.
pub(super) struct Search {
    action: gio::SimpleAction,
    dialog: glib::WeakRef<gtk::Window>,
    targets: RefCell<Vec<Rc<dyn Target>>>,
    query: RefCell<String>,
    matches: Rc<RefCell<Matches>>,
}

impl Search {
    pub fn install(parent: &gtk::ApplicationWindow) -> Rc<Self> {
        let action = gio::SimpleAction::new("find", None);
        action.set_enabled(false);
        parent.add_action(&action);
        let search = Rc::new(Self {
            action,
            dialog: Default::default(),
            targets: Default::default(),
            query: Default::default(),
            matches: Rc::new(RefCell::new(Matches {
                empty_query: true,
                ..Matches::default()
            })),
        });
        for (name, forward) in [("find-next", true), ("find-prev", false)] {
            let navigate = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(&search);
            navigate.connect_activate(move |_, _| {
                if let Some(s) = weak.upgrade()
                    && s.action.is_enabled()
                {
                    if s.query.borrow().is_empty() {
                        s.action.activate(None);
                    } else {
                        s.matches.borrow_mut().step(forward);
                    }
                }
            });
            parent.add_action(&navigate);
        }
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
        self.set_targets(
            labels
                .iter()
                .map(|l| Rc::new(l.clone()) as Rc<dyn Target>)
                .collect(),
        );
    }
    pub fn set_targets(&self, targets: Vec<Rc<dyn Target>>) {
        if let Some(dialog) = self.dialog.upgrade() {
            dialog.close();
        }
        self.targets.replace(targets);
        self.clear_highlight();
        self.query.borrow_mut().clear();
        *self.matches.borrow_mut() = Matches {
            empty_query: true,
            ..Matches::default()
        };
        self.action.set_enabled(true);
    }
    pub fn unset_document(&self) {
        self.set_document(&[]);
        self.action.set_enabled(false);
    }
    pub fn clear_highlight(&self) {
        self.matches.borrow_mut().unhighlight();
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

        let matches = self.matches.clone();
        entry.set_text(&self.query.borrow());
        matches.borrow_mut().highlight();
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
                    s.query.replace(e.text().into());
                    matches.borrow_mut().query(&s.targets.borrow(), &e.text());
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
        let parent = parent.downgrade();
        keys.connect_key_pressed(move |_, key, _, mods| {
            let mods = mods.intersection(gtk::accelerator_get_default_mod_mask());
            if key == gdk::Key::s
                && mods == gdk::ModifierType::CONTROL_MASK
                && parent
                    .upgrade()
                    .is_some_and(|w| w.lookup_action("reader-zoom").is_none())
            {
                if let Some(w) = weak.upgrade() {
                    w.close();
                }
                if let Some(w) = parent.upgrade() {
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "doc.source", None);
                }
                return glib::Propagation::Stop;
            }
            if (key == gdk::Key::F4 && mods == gdk::ModifierType::ALT_MASK)
                || (key.to_lower() == gdk::Key::q
                    && mods == (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK))
            {
                if let Some(w) = parent.upgrade() {
                    w.close();
                }
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::Escape
                || (key == gdk::Key::f && mods.contains(gdk::ModifierType::CONTROL_MASK))
            {
                if let Some(w) = weak.upgrade() {
                    w.close();
                }
            } else if key == gdk::Key::n && mods == gdk::ModifierType::CONTROL_MASK {
                step(true);
            } else if (key == gdk::Key::p && mods == gdk::ModifierType::CONTROL_MASK)
                || (key == gdk::Key::Return && mods.contains(gdk::ModifierType::SHIFT_MASK))
            {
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
    hits: Vec<(Rc<dyn Target>, Range<usize>)>,
    current: usize,
    empty_query: bool,
    previous_paint: Option<Rc<dyn Target>>,
}
impl Matches {
    fn query(&mut self, targets: &[Rc<dyn Target>], query: &str) {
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
            for target in targets {
                let text = target.content();
                self.hits.extend(
                    pattern
                        .find_iter(&text)
                        .map(|m| (target.clone(), m.range())),
                );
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
    fn unhighlight(&mut self) {
        if let Some(target) = self.previous_paint.take() {
            target.mark(None);
        }
    }
    fn highlight(&mut self) {
        self.unhighlight();
        let Some((target, range)) = self.hits.get(self.current) else {
            return;
        };
        self.previous_paint = Some(target.clone());
        target.mark(Some(range.clone()));
    }
}

impl Target for gtk::Label {
    fn content(&self) -> Cow<'_, str> {
        Cow::Owned(self.text().to_string())
    }
    fn mark(&self, range: Option<Range<usize>>) {
        let label = self;
        super::article_frames::highlight(label, "markdown-match", range.clone());
        let Some(range) = range else {
            return;
        };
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

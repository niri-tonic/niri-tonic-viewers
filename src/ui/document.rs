use super::{Panes, scroll, search::Search, selectable_label, text_menu};
use crate::viewers::markdown::SourceMap;
use gtk::{gdk, gio, glib, graphene, pango, prelude::*};
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

#[derive(Clone, Default, PartialEq)]
enum Selection {
    #[default]
    Native,
    All,
    Drag(Range<usize>),
}

pub(super) struct Document {
    source: String,
    map: SourceMap,
    labels: Vec<gtk::Label>,
    offsets: Vec<usize>,
    raw: gtk::Label,
    stack: gtk::Stack,
    search: Rc<Search>,
    selection: RefCell<Selection>,
}

pub(super) fn dismiss_on_click(window: &gtk::ApplicationWindow, ui: &Rc<Panes>) {
    let press = gtk::GestureClick::builder()
        .button(gdk::BUTTON_PRIMARY)
        .build();
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    press.connect_pressed(move |gesture, _, x, y| {
        let Some(window) = gesture.widget().and_downcast::<gtk::ApplicationWindow>() else {
            return;
        };
        // A menu click must keep its selection until Copy has run.
        if gesture.current_event().and_then(|e| e.surface()) != window.surface() {
            return;
        }
        let Some(doc) = weak.upgrade().and_then(|ui| ui.document.borrow().upgrade()) else {
            return;
        };
        if !matches!(*doc.selection.borrow(), Selection::Native) {
            doc.clear();
        } else {
            let target = window.pick(x, y, gtk::PickFlags::DEFAULT);
            for label in doc.labels.iter().chain([&doc.raw]) {
                if label.selection_bounds().is_some() && target.as_ref() != Some(label.upcast_ref())
                {
                    label.select_region(0, 0);
                }
            }
        }
    });
    window.add_controller(press);
}

pub(super) fn keyboard(window: &gtk::ApplicationWindow) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let parent = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, mods| {
        if mods.intersection(gtk::accelerator_get_default_mod_mask())
            != gdk::ModifierType::CONTROL_MASK
        {
            return glib::Propagation::Proceed;
        }
        let Some(window) = parent.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if matches!(key, gdk::Key::a | gdk::Key::c)
            && gtk::prelude::GtkWindowExt::focus(&window).is_some_and(|w| w.is::<gtk::Editable>())
        {
            return glib::Propagation::Proceed;
        }
        let action = match key {
            gdk::Key::s => "doc.source",
            gdk::Key::a => "doc.select-all",
            gdk::Key::c => {
                // Inspector values retain their own ordinary copy behavior.
                if gtk::prelude::GtkWindowExt::focus(&window)
                    .and_downcast::<gtk::Label>()
                    .is_some_and(|l| {
                        !l.has_css_class("article")
                            && !l.has_css_class("markdown-cell")
                            && !l.has_css_class("markdown-source")
                            && l.selection_bounds().is_some()
                    })
                {
                    return glib::Propagation::Proceed;
                }
                "doc.copy"
            }
            _ => return glib::Propagation::Proceed,
        };
        gtk::prelude::WidgetExt::activate_action(&window, action, None)
            .is_ok()
            .into()
    });
    window.add_controller(keys);
}

pub(super) fn view(
    pane: gtk::ScrolledWindow,
    labels: Vec<gtk::Label>,
    offsets: Vec<usize>,
    source: String,
    map: SourceMap,
    ui: &Rc<Panes>,
) -> gtk::Widget {
    let stack = gtk::Stack::builder()
        .vexpand(true)
        .focusable(true)
        .hhomogeneous(false)
        .vhomogeneous(false)
        .build();
    stack.add_named(&pane, Some("rendered"));
    let raw = selectable_label(&source, "markdown-source");
    raw.set_valign(gtk::Align::Start);
    raw.set_yalign(0.);
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.set_valign(gtk::Align::Start);
    close.set_tooltip_text(Some("Close source view (Ctrl+S)"));
    close.set_action_name(Some("doc.source"));
    let raw_page = gtk::Overlay::new();
    raw_page.set_child(Some(&raw));
    let source_scroll = scroll(&raw_page);
    source_scroll.set_hexpand(true);
    body.append(&source_scroll);
    body.append(&close);
    stack.add_named(&body, Some("source"));
    stack.set_visible_child_name("rendered");
    let doc = Rc::new(Document {
        source,
        map,
        labels,
        offsets,
        raw,
        stack: stack.clone(),
        search: ui.search.clone(),
        selection: Default::default(),
    });
    ui.document.replace(Rc::downgrade(&doc));
    doc.search.set_document(&doc.labels);
    if doc.labels.is_empty() {
        let weak = Rc::downgrade(&doc);
        let all = weak.clone();
        text_menu::attach(
            &pane,
            move |_| weak.upgrade()?.selected(None),
            move |_| {
                if let Some(d) = all.upgrade() {
                    d.toggle_all()
                }
            },
        );
    }
    for label in doc.labels.iter().chain([&doc.raw]) {
        let weak = Rc::downgrade(&doc);
        let all = weak.clone();
        text_menu::attach(
            label,
            move |_| weak.upgrade()?.selected(None),
            move |_| {
                if let Some(d) = all.upgrade() {
                    d.toggle_all()
                }
            },
        );
        let weak = Rc::downgrade(&doc);
        label.connect_copy_clipboard(move |l| {
            l.stop_signal_emission_by_name("copy-clipboard");
            if let Some(text) = weak.upgrade().and_then(|d| d.selected(Some(l))) {
                l.clipboard().set_text(&text);
            }
        });
    }
    doc.drag(&pane);
    let group = gio::SimpleActionGroup::new();
    for name in ["source", "select-all", "copy"] {
        let action = gio::SimpleAction::new(name, None);
        let doc = doc.clone();
        action.connect_activate(move |_, _| match name {
            "source" => doc.toggle_view(),
            "select-all" => doc.toggle_all(),
            _ => {
                if let Some(text) = doc.selected(None) {
                    doc.stack.clipboard().set_text(&text)
                }
            }
        });
        group.add_action(&action);
    }
    if let Some(root) = ui.workspace.root().and_downcast::<gtk::ApplicationWindow>() {
        root.insert_action_group("doc", Some(&group));
    }
    stack.upcast()
}

fn bytes(label: &gtk::Label) -> Option<Range<usize>> {
    let (a, b) = label.selection_bounds()?;
    let text = label.text();
    let index = |i: i32| {
        text.char_indices()
            .nth(i as usize)
            .map_or(text.len(), |(n, _)| n)
    };
    Some(index(a)..index(b))
}

impl Document {
    fn raw_visible(&self) -> bool {
        self.stack.visible_child_name().as_deref() == Some("source")
    }
    fn toggle_view(&self) {
        // Keep GtkStack from moving focus into a selectable label on page
        // change: GTK would select that label's text on keyboard focus.
        self.stack.grab_focus();
        if self.raw_visible() {
            self.stack.set_visible_child_name("rendered");
            self.search.set_document(&self.labels);
        } else {
            self.stack.set_visible_child_name("source");
            self.search.set_document(std::slice::from_ref(&self.raw));
        }
        self.clear();
    }
    fn selected(&self, local: Option<&gtk::Label>) -> Option<String> {
        if self.raw_visible() {
            return bytes(&self.raw).map(|r| self.source[r].to_owned());
        }
        let range = match &*self.selection.borrow() {
            Selection::All => return Some(self.source.clone()),
            Selection::Drag(r) => r.clone(),
            Selection::Native => self
                .labels
                .iter()
                .zip(&self.offsets)
                .filter(|(l, _)| local.is_none_or(|target| *l == target))
                .find_map(|(l, base)| bytes(l).map(|r| base + r.start..base + r.end))?,
        };
        self.map.slice(range).map(|r| self.source[r].to_owned())
    }
    fn clear(&self) {
        self.search.clear_highlight();
        self.selection.replace(Selection::Native);
        for l in &self.labels {
            super::article_frames::highlight(l, "markdown-selection", None);
            if l.selection_bounds().is_some() {
                l.select_region(0, 0);
            }
        }
        self.raw.select_region(0, 0);
    }
    fn toggle_all(&self) {
        self.stack.grab_focus();
        if self.raw_visible() {
            let was_all = bytes(&self.raw) == Some(0..self.source.len());
            if was_all {
                self.raw.select_region(0, 0);
            } else {
                self.raw.select_region(0, -1);
            }
        } else if matches!(*self.selection.borrow(), Selection::All) {
            self.clear();
        } else {
            self.paint(Selection::All);
        }
    }
    fn paint(&self, selection: Selection) {
        if *self.selection.borrow() == selection {
            return;
        }
        self.search.clear_highlight();
        for (l, base) in self.labels.iter().zip(&self.offsets) {
            let len = l.text().len();
            let r = match &selection {
                Selection::All => 0..len,
                Selection::Drag(r) => {
                    r.start.saturating_sub(*base).min(len)..r.end.saturating_sub(*base).min(len)
                }
                Selection::Native => 0..0,
            };
            if l.selection_bounds().is_some() {
                l.select_region(0, 0);
            }
            super::article_frames::highlight(l, "markdown-selection", (!r.is_empty()).then_some(r));
        }
        self.selection.replace(selection);
    }
    fn hit(&self, pane: &gtk::ScrolledWindow, x: f64, y: f64) -> Option<(usize, usize)> {
        let point = graphene::Point::new(x as f32, y as f32);
        // Also resolve gaps between widgets, including row padding and rules.
        let mut closest = None;
        for (i, (l, base)) in self.labels.iter().zip(&self.offsets).enumerate() {
            let Some(p) = pane.compute_point(l, &point) else {
                continue;
            };
            let dx = (-p.x()).max(p.x() - l.width() as f32).max(0.);
            let dy = (-p.y()).max(p.y() - l.height() as f32).max(0.);
            let distance = dx * dx + dy * dy;
            if closest.as_ref().is_some_and(|(best, _)| *best <= distance) {
                continue;
            }
            let (ox, oy) = l.layout_offsets();
            let (_, idx, trailing) = l.layout().xy_to_index(
                ((p.x() - ox as f32) * pango::SCALE as f32) as i32,
                ((p.y() - oy as f32) * pango::SCALE as f32) as i32,
            );
            let text = l.text();
            let idx = (idx as usize).min(text.len());
            let end = text[idx..]
                .char_indices()
                .nth(trailing as usize)
                .map_or(text.len(), |(n, _)| idx + n);
            closest = Some((distance, (i, base + end)));
            if distance == 0. {
                break;
            }
        }
        closest.map(|(_, index)| index)
    }
    fn drag(self: &Rc<Self>, pane: &gtk::ScrolledWindow) {
        // Observe pointer events in capture: a GTK label claims its own gesture
        // on press, before an ancestor GestureDrag would see cross-cell motion.
        let input = gtk::EventControllerLegacy::new();
        input.set_propagation_phase(gtk::PropagationPhase::Capture);
        let anchor = Rc::new(Cell::new(None::<(usize, usize)>));
        let pointer = Rc::new(Cell::new(None::<(f64, f64)>));
        let tick = Rc::new(RefCell::new(None::<gtk::TickCallbackId>));
        pane.connect_unmap({
            let tick = tick.clone();
            let anchor = anchor.clone();
            move |_| {
                anchor.set(None);
                if let Some(id) = tick.borrow_mut().take() {
                    id.remove();
                }
            }
        });
        let weak = Rc::downgrade(self);
        input.connect_event(move |controller, event| {
            use gdk::EventType::{ButtonPress, ButtonRelease, GrabBroken, MotionNotify};
            let kind = event.event_type();
            if let Some(b) = event.downcast_ref::<gdk::ButtonEvent>()
                && b.button() != gdk::BUTTON_PRIMARY
            {
                return glib::Propagation::Proceed;
            }
            if matches!(kind, ButtonRelease | GrabBroken)
                || (kind == MotionNotify
                    && !event
                        .modifier_state()
                        .contains(gdk::ModifierType::BUTTON1_MASK))
            {
                anchor.set(None);
                pointer.set(None);
                if let Some(id) = tick.borrow_mut().take() {
                    id.remove();
                }
                return glib::Propagation::Proceed;
            }
            if !matches!(kind, ButtonPress | MotionNotify)
                || (kind == MotionNotify && anchor.get().is_none())
            {
                return glib::Propagation::Proceed;
            }
            let (Some(doc), Some(pane), Some((x, y))) = (
                weak.upgrade(),
                controller.widget().and_downcast::<gtk::ScrolledWindow>(),
                event.position(),
            ) else {
                return glib::Propagation::Proceed;
            };
            let Some(native) = pane.native() else {
                return glib::Propagation::Proceed;
            };
            if native.surface() != event.surface() {
                return glib::Propagation::Proceed;
            }
            let (tx, ty) = native.surface_transform();
            let Some(p) = native.upcast_ref::<gtk::Widget>().compute_point(
                &pane,
                &graphene::Point::new((x - tx) as f32, (y - ty) as f32),
            ) else {
                return glib::Propagation::Proceed;
            };
            let (x, y) = (f64::from(p.x()), f64::from(p.y()));
            if kind == ButtonPress {
                anchor.set(
                    pane.pick(x, y, gtk::PickFlags::DEFAULT)
                        .filter(|w| w.is::<gtk::Label>())
                        .and_then(|_| doc.hit(&pane, x, y)),
                );
                pointer.set(None);
                return glib::Propagation::Proceed;
            }
            let Some((origin, a)) = anchor.get() else {
                return glib::Propagation::Proceed;
            };
            pointer.set(Some((x, y)));
            if tick.borrow().is_none() {
                let (weak, anchor, pointer) = (weak.clone(), anchor.clone(), pointer.clone());
                tick.replace(Some(pane.add_tick_callback(move |pane, _| {
                    if let (Some(d), Some((origin, a)), Some((x, y))) =
                        (weak.upgrade(), anchor.get(), pointer.get())
                    {
                        let delta = if y < 12. {
                            -10.
                        } else if y > f64::from(pane.height()) - 12. {
                            10.
                        } else {
                            0.
                        };
                        let adj = pane.vadjustment();
                        let old = adj.value();
                        adj.set_value(old + delta);
                        if old != adj.value() {
                            d.extend(pane, origin, a, x, y, true);
                        }
                    }
                    glib::ControlFlow::Continue
                })));
            }
            doc.extend(&pane, origin, a, x, y, false).into()
        });
        pane.add_controller(input);
    }

    fn extend(
        &self,
        pane: &gtk::ScrolledWindow,
        origin: usize,
        a: usize,
        x: f64,
        y: f64,
        scrolling: bool,
    ) -> bool {
        let Some((current, b)) = self.hit(pane, x, y.clamp(0., f64::from(pane.height()))) else {
            return false;
        };
        let crossing = matches!(*self.selection.borrow(), Selection::Drag(_));
        if origin == current && !crossing && !scrolling {
            return false;
        }
        if !crossing {
            // End the originating label's local drag and pending link click.
            let controllers = self.labels[origin].observe_controllers();
            for g in (0..controllers.n_items())
                .filter_map(|i| controllers.item(i)?.downcast::<gtk::Gesture>().ok())
            {
                g.reset();
            }
        }
        self.paint(Selection::Drag(a.min(b)..a.max(b)));
        true
    }
}

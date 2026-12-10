use super::{Panes, search::Target, text_menu};
mod sizing;
use crate::{
    pages::{PageText, Pages},
    text_stats::TextStats,
    viewers::PageLoader,
};
use gtk::{gdk, gio, glib, graphene, prelude::*};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
    rc::{Rc, Weak},
    sync::Arc,
};

const ADAPTIVE: u32 = 0;
pub(super) const ZOOM: [(u32, &str); 4] = [
    (ADAPTIVE, "Auto"),
    (75, "75 %"),
    (100, "100 %"),
    (125, "125 %"),
];
pub(super) const ACTIONS: [&str; 3] = ["pdf-zoom", "pdf-zoom-in", "pdf-zoom-out"];

pub(super) fn zoom_model() -> gio::Menu {
    let menu = gio::Menu::new();
    for (z, label) in ZOOM {
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some("win.pdf-zoom"), Some(&z.to_variant()));
        menu.append_item(&item);
    }
    menu
}

pub(super) fn append_zoom_tiles(rows: &gtk::Box, menu: &gtk::Popover, zoom: &gio::Action) {
    let group = gtk::Box::new(gtk::Orientation::Vertical, 4);
    group.add_css_class("zoom-category");
    group.append(
        &gtk::Label::builder()
            .label("ZOOM")
            .xalign(0.)
            .css_classes(["category"])
            .build(),
    );
    let tiles = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(4)
        .homogeneous(true)
        .halign(gtk::Align::Start)
        .build();
    let mut first = None;
    for (value, name) in ZOOM {
        let short = if value == ADAPTIVE {
            "A".into()
        } else {
            format!("{value}%")
        };
        let tile = gtk::ToggleButton::with_label(&short);
        tile.set_tooltip_text(Some(name));
        tile.update_property(&[gtk::accessible::Property::Label(name)]);
        tile.set_group(first.as_ref());
        first.get_or_insert_with(|| tile.clone());
        zoom.bind_property("state", &tile, "active")
            .transform_to(move |_, state: glib::Variant| state.get::<u32>().map(|v| v == value))
            .sync_create()
            .build();
        let zoom = zoom.clone();
        let popup = menu.downgrade();
        tile.connect_clicked(move |_| {
            zoom.activate(Some(&value.to_variant()));
            if let Some(p) = popup.upgrade() {
                p.popdown();
            }
        });
        tiles.append(&tile);
    }
    group.append(&tiles);
    rows.append(&group);
}

struct Reader {
    sizes: Vec<(f64, f64)>,
    load: PageLoader,
    current: Cell<usize>,
    loaded: Cell<Option<usize>>,
    busy: Cell<bool>,
    zoom: Cell<u32>,
    text: RefCell<Option<Arc<Vec<PageText>>>>,
    text_error: RefCell<Option<String>>,
    page_error: RefCell<Option<String>>,
    selection: RefCell<Selection>,
    found: RefCell<Option<Range<usize>>>,
    size: sizing::PaperSize,
    paper: gtk::Overlay,
    picture: gtk::Picture,
    canvas: gtk::DrawingArea,
    scroll: gtk::ScrolledWindow,
    entry: gtk::Entry,
    prev: gtk::Button,
    next: gtk::Button,
    status: gtk::Label,
    zoom_caption: gtk::Label,
    stats_values: [gtk::Label; 4],
    stats_cache: RefCell<HashMap<usize, Option<TextStats>>>,
}

#[derive(Default)]
enum Selection {
    #[default]
    None,
    Words(Range<usize>),
    All,
}

struct SearchPage {
    reader: Weak<Reader>,
    pages: Arc<Vec<PageText>>,
    n: usize,
}
impl Target for SearchPage {
    fn content(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.pages[self.n].text)
    }
    fn mark(&self, range: Option<Range<usize>>) {
        if let Some(reader) = self.reader.upgrade() {
            if range.is_some() {
                reader.go(self.n);
            }
            if reader.current.get() == self.n {
                reader.found.replace(range);
                reader.canvas.queue_draw();
                reader.reveal();
            }
        }
    }
}

pub(super) fn page(book: Pages, ui: &Rc<Panes>) -> gtk::Widget {
    let Pages {
        first,
        sizes,
        load,
        index,
    } = book;
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let status = gtk::Label::builder()
        .css_classes(["muted"])
        .xalign(0.)
        .hexpand(true)
        .wrap(true)
        .build();
    let zoom_caption = gtk::Label::new(Some("Auto"));
    let caption = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    let lens = gtk::Image::from_icon_name("system-search-symbolic");
    lens.set_pixel_size(14);
    caption.append(&lens);
    caption.append(&zoom_caption);
    caption.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
    let zoom = gtk::MenuButton::builder()
        .tooltip_text("Page zoom (Ctrl++ / Ctrl+-)")
        .child(&caption)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .margin_top(6)
        .margin_end(20)
        .css_classes(["pdf-zoom"])
        .build();
    let popup = gtk::PopoverMenu::from_model(Some(&zoom_model()));
    popup.add_css_class("pdf-zoom-menu");
    zoom.set_popover(Some(&popup));

    // Both overlays fill the exact same page rectangle. The pixel resolution
    // of the cached raster is independent of its zoom and the monitor scale.
    let paper = gtk::Overlay::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .build();
    let size: sizing::PaperSize = glib::Object::new();
    paper.set_child(Some(&size));
    let picture = gtk::Picture::builder()
        .paintable(&first)
        .content_fit(gtk::ContentFit::Fill)
        .can_target(false)
        .build();
    paper.add_overlay(&picture);
    let canvas = gtk::DrawingArea::builder()
        .focusable(true)
        .css_classes(["pdf-page"])
        .build();
    canvas.update_property(&[gtk::accessible::Property::Label("PDF page")]);
    paper.add_overlay(&canvas);
    let scroll = super::scroll(&paper);
    let viewport = gtk::Overlay::builder().child(&scroll).vexpand(true).build();
    viewport.add_overlay(&zoom);
    root.append(&viewport);
    root.append(&status);

    let bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .halign(gtk::Align::Center)
        .css_classes(["pdf-navigation"])
        .build();
    let prev = gtk::Button::from_icon_name("go-previous-symbolic");
    prev.set_tooltip_text(Some("Previous page"));
    let next = gtk::Button::from_icon_name("go-next-symbolic");
    next.set_tooltip_text(Some("Next page"));
    let digits = sizes.len().to_string().len() as i32;
    let entry = gtk::Entry::builder()
        .width_chars(digits)
        .max_width_chars(digits)
        .input_purpose(gtk::InputPurpose::Digits)
        .build();
    gtk::prelude::EditableExt::set_alignment(&entry, 0.5);
    entry.update_property(&[gtk::accessible::Property::Label("Page number")]);
    bar.append(&prev);
    bar.append(&entry);
    bar.append(&gtk::Label::new(Some(&format!("/ {}", sizes.len()))));
    bar.append(&next);
    root.append(&bar);

    let reader = Rc::new(Reader {
        sizes,
        load,
        current: Cell::new(0),
        loaded: Cell::new(Some(0)),
        busy: Cell::new(false),
        zoom: Cell::new(ADAPTIVE),
        text: Default::default(),
        text_error: Default::default(),
        page_error: Default::default(),
        selection: Default::default(),
        found: Default::default(),
        size,
        paper,
        picture,
        canvas,
        scroll,
        entry,
        prev,
        next,
        status,
        zoom_caption,
        stats_values: TextStats::FIELDS.map(|key| ui.add_detail(key, "…")),
        stats_cache: Default::default(),
    });
    reader.resize();
    reader.controls();
    reader.refresh();
    if let Some(window) = ui.workspace.root().and_downcast::<gtk::ApplicationWindow>() {
        reader.install_actions(&window);
    }
    let weak = Rc::downgrade(&reader);
    let active = Rc::downgrade(ui);
    let request = ui.request.get();
    glib::spawn_future_local(async move {
        let result = gio::spawn_blocking(index)
            .await
            .unwrap_or_else(|_| Err("PDF text reader stopped".into()));
        let (Some(reader), Some(ui)) = (
            weak.upgrade(),
            active.upgrade().filter(|ui| ui.request.get() == request),
        ) else {
            return;
        };
        match result {
            Ok(pages) => {
                let pages = Arc::new(pages);
                let targets: Vec<_> = pages
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| !p.text.is_empty())
                    .map(|(n, _)| {
                        Rc::new(SearchPage {
                            reader: weak.clone(),
                            pages: pages.clone(),
                            n,
                        }) as Rc<dyn Target>
                    })
                    .collect();
                reader.text.replace(Some(pages));
                if !targets.is_empty() {
                    ui.search.set_targets(targets);
                }
            }
            Err(e) => {
                reader
                    .text_error
                    .replace(Some(format!("Text unavailable: {e}")));
            }
        }
        reader.refresh();
        reader.update_stats();
    });
    root.upcast()
}

impl Reader {
    fn resize(&self) {
        let z = self.zoom.get();
        self.size.configure(self.sizes[self.current.get()], z);
        self.paper.set_halign(if z == ADAPTIVE {
            gtk::Align::Fill
        } else {
            gtk::Align::Center
        });
        self.scroll.set_policy(
            if z == ADAPTIVE {
                gtk::PolicyType::Never
            } else {
                gtk::PolicyType::Automatic
            },
            gtk::PolicyType::Automatic,
        );
        if let Some((_, label)) = ZOOM.iter().find(|(value, _)| *value == z) {
            self.zoom_caption.set_text(label);
        }
        self.canvas.queue_draw();
    }
    fn update_stats(self: &Rc<Self>) {
        let n = self.current.get();
        let display = |values: [String; 4]| {
            for (label, value) in self.stats_values.iter().zip(values) {
                label.set_text(&value);
            }
        };
        if let Some(Some(stats)) = self.stats_cache.borrow().get(&n) {
            display(stats.values());
            return;
        }
        let placeholder = if self.text_error.borrow().is_some() {
            "—"
        } else {
            "…"
        };
        display(std::array::from_fn(|_| placeholder.into()));
        let Some(pages) = self.text.borrow().clone() else {
            return;
        };
        if self.stats_cache.borrow_mut().insert(n, None).is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || TextStats::count(&pages[n].text)).await;
            if let Some(s) = weak.upgrade() {
                if let Ok(stats) = result {
                    s.stats_cache.borrow_mut().insert(n, Some(stats));
                    if s.current.get() == n {
                        s.update_stats();
                    }
                } else {
                    s.stats_cache.borrow_mut().remove(&n);
                    if s.current.get() == n {
                        for l in &s.stats_values {
                            l.set_text("—");
                        }
                    }
                }
            }
        });
    }
    fn refresh(&self) {
        let n = self.current.get();
        self.entry.set_text(&(n + 1).to_string());
        self.prev.set_sensitive(n > 0);
        self.next.set_sensitive(n + 1 < self.sizes.len());
        if let Some(error) = self.page_error.borrow().as_ref() {
            self.status.set_text(error);
        } else if self.loaded.get() != Some(n) {
            self.status.set_text("Loading page…");
        } else if let Some(error) = self.text_error.borrow().as_ref() {
            self.status.set_text(error);
        } else if let Some(pages) = self.text.borrow().as_ref() {
            self.status.set_text(if pages[n].words.is_empty() {
                "No text layer on this page"
            } else {
                ""
            });
        } else {
            self.status.set_text("Reading text…");
        }
        self.status.set_visible(!self.status.text().is_empty());
    }
    fn install_actions(self: &Rc<Self>, window: &gtk::ApplicationWindow) {
        let action = gio::SimpleAction::new_stateful(
            "pdf-zoom",
            Some(u32::static_variant_type().as_ref()),
            &self.zoom.get().to_variant(),
        );
        // The window owns this reader while this document is active. The
        // canvas and pending render/index callbacks only keep weak references.
        let reader = self.clone();
        action.connect_activate(move |a, param| {
            if let Some(z) = param
                .and_then(|v| v.get::<u32>())
                .filter(|z| ZOOM.iter().any(|(value, _)| value == z))
            {
                reader.zoom.set(z);
                reader.resize();
                reader.reveal();
                a.set_state(&z.to_variant());
            }
        });
        window.add_action(&action);
        let group = gio::SimpleActionGroup::new();
        for name in ["select-all", "copy"] {
            let a = gio::SimpleAction::new(name, None);
            let reader = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(s) = reader.upgrade() {
                    if name == "select-all" {
                        s.all();
                    } else if let Some(text) = s.selected() {
                        s.canvas.clipboard().set_text(&text);
                    }
                }
            });
            group.add_action(&a);
        }
        window.insert_action_group("doc", Some(&group));
        for (name, delta) in [("pdf-zoom-in", 1), ("pdf-zoom-out", ZOOM.len() - 1)] {
            let cycle = gio::SimpleAction::new(name, None);
            let set = action.clone();
            cycle.connect_activate(move |_, _| {
                let i = set
                    .state()
                    .and_then(|v| v.get::<u32>())
                    .and_then(|z| ZOOM.iter().position(|(v, _)| *v == z))
                    .unwrap_or(0);
                set.activate(Some(&ZOOM[(i + delta) % ZOOM.len()].0.to_variant()));
            });
            window.add_action(&cycle);
        }
    }
    fn go(self: &Rc<Self>, n: usize) {
        if n >= self.sizes.len() {
            return;
        }
        if self.current.replace(n) == n && (self.loaded.get() == Some(n) || self.busy.get()) {
            return;
        }
        self.loaded.set(None);
        self.page_error.take();
        self.found.take();
        if !matches!(*self.selection.borrow(), Selection::All) {
            self.selection.take();
        }
        self.picture.set_paintable(gdk::Paintable::NONE);
        self.scroll.vadjustment().set_value(0.);
        self.scroll.hadjustment().set_value(0.);
        self.resize();
        self.refresh();
        self.update_stats();
        self.render();
    }
    fn render(self: &Rc<Self>) {
        if self.busy.replace(true) {
            return;
        }
        let n = self.current.get();
        let load = self.load.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || load((n + 1) as u32))
                .await
                .unwrap_or_else(|_| Err("Page rendering failed".into()));
            let Some(view) = weak.upgrade() else {
                return;
            };
            view.busy.set(false);
            if n != view.current.get() {
                view.render();
                return;
            }
            match result {
                Ok(texture) => {
                    view.picture.set_paintable(Some(&texture));
                    view.loaded.set(Some(n));
                    view.refresh();
                    view.reveal();
                }
                Err(e) => {
                    view.page_error.replace(Some(e));
                    view.refresh();
                }
            }
            view.canvas.queue_draw();
        });
    }
    fn with_text<T>(&self, f: impl FnOnce(&PageText) -> T) -> Option<T> {
        let n = self.loaded.get()?;
        self.text.borrow().as_ref()?.get(n).map(f)
    }
    fn scale(&self) -> (f64, f64) {
        let (w, h) = self.sizes[self.current.get()];
        (
            f64::from(self.canvas.width()) / w,
            f64::from(self.canvas.height()) / h,
        )
    }
    fn hit(&self, x: f64, y: f64, nearest: bool) -> Option<usize> {
        let (sx, sy) = self.scale();
        self.with_text(|p| p.hit(x / sx, y / sy, nearest)).flatten()
    }
    fn select(&self, range: Option<Range<usize>>) {
        self.selection
            .replace(range.map_or(Selection::None, Selection::Words));
        self.canvas.queue_draw();
    }
    fn selected(&self) -> Option<String> {
        match &*self.selection.borrow() {
            Selection::None => None,
            Selection::Words(r) => self.with_text(|p| p.text[r.clone()].to_owned()),
            Selection::All => self.text.borrow().as_ref().map(|pages| {
                pages
                    .iter()
                    .map(|p| p.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n\n")
            }),
        }
    }
    fn all(&self) {
        self.canvas.grab_focus();
        if matches!(*self.selection.borrow(), Selection::All) {
            self.selection.take();
        } else if self.has_text() {
            self.selection.replace(Selection::All);
        }
        self.canvas.queue_draw();
    }
    fn has_text(&self) -> bool {
        self.text
            .borrow()
            .as_ref()
            .is_some_and(|pages| pages.iter().any(|p| !p.words.is_empty()))
    }
    fn reveal(self: &Rc<Self>) {
        if self.found.borrow().is_none() || self.loaded.get().is_none() {
            return;
        }
        let weak = Rc::downgrade(self);
        self.canvas.add_tick_callback(move |canvas, _| {
            let Some(s) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let Some(range) = s.found.borrow().clone() else {
                return glib::ControlFlow::Break;
            };
            if (canvas.width(), canvas.height())
                != s.size
                    .dimensions(s.scroll.hadjustment().page_size().round() as i32)
            {
                return glib::ControlFlow::Continue;
            }
            if let Some(bounds) = s
                .with_text(|p| {
                    p.words
                        .iter()
                        .find(|w| w.bytes.end > range.start && w.bytes.start < range.end)
                        .map(|w| w.bounds)
                })
                .flatten()
            {
                let (sx, sy) = s.scale();
                if let Some(pt) = canvas.compute_point(
                    &s.scroll,
                    &graphene::Point::new((bounds[0] * sx) as f32, (bounds[1] * sy) as f32),
                ) {
                    for (adj, pos, len) in [
                        (s.scroll.hadjustment(), pt.x(), bounds[2] * sx),
                        (s.scroll.vadjustment(), pt.y(), bounds[3] * sy),
                    ] {
                        let start = adj.value() + f64::from(pos);
                        adj.clamp_page(start - 4., start + len + 4.);
                    }
                }
            }
            glib::ControlFlow::Break
        });
    }
    fn controls(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.prev.connect_clicked(glib::clone!(
            #[strong]
            weak,
            move |_| if let Some(s) = weak.upgrade() {
                s.go(s.current.get().saturating_sub(1));
            }
        ));
        self.next.connect_clicked(glib::clone!(
            #[strong]
            weak,
            move |_| if let Some(s) = weak.upgrade() {
                s.go(s.current.get() + 1);
            }
        ));
        self.entry.connect_activate(glib::clone!(
            #[strong]
            weak,
            move |entry| if let Some(s) = weak.upgrade() {
                if let Some(n) = entry
                    .text()
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                {
                    s.go(n);
                }
                entry.set_text(&(s.current.get() + 1).to_string());
                s.canvas.grab_focus();
            }
        ));
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(glib::clone!(
            #[strong]
            weak,
            move |_| if let Some(s) = weak.upgrade() {
                s.entry.set_text(&(s.current.get() + 1).to_string());
            }
        ));
        self.entry.add_controller(focus);
        self.canvas.set_draw_func(glib::clone!(
            #[strong]
            weak,
            move |_, cr, _, _| if let Some(s) = weak.upgrade() {
                let (sx, sy) = s.scale();
                s.with_text(|p| {
                    let selected = match &*s.selection.borrow() {
                        Selection::Words(r) => Some(r.clone()),
                        Selection::All => Some(0..p.text.len()),
                        Selection::None => None,
                    };
                    for (range, [r, g, b]) in [
                        (selected, [0x81, 0xa1, 0xc1]),
                        (s.found.borrow().clone(), [0xeb, 0xcb, 0x8b]),
                    ] {
                        if let Some(range) = range.as_ref() {
                            cr.set_source_rgba(
                                f64::from(r) / 255.,
                                f64::from(g) / 255.,
                                f64::from(b) / 255.,
                                0.65,
                            );
                            for w in p
                                .words
                                .iter()
                                .filter(|w| w.bytes.start < range.end && w.bytes.end > range.start)
                            {
                                let [x, y, width, height] = w.bounds;
                                cr.rectangle(x * sx, y * sy, width * sx, height * sy);
                            }
                            let _ = cr.fill();
                        }
                    }
                });
            }
        ));
        let drag = gtk::GestureDrag::builder()
            .button(gdk::BUTTON_PRIMARY)
            .build();
        let anchor = Rc::new(Cell::new(None));
        drag.connect_drag_begin(glib::clone!(
            #[strong]
            weak,
            #[strong]
            anchor,
            move |_, x, y| if let Some(s) = weak.upgrade() {
                s.canvas.grab_focus();
                s.select(None);
                anchor.set(s.hit(x, y, false).map(|a| (s.current.get(), a)));
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[strong]
            weak,
            move |gesture, dx, dy| if let (Some(s), Some((page, a)), Some((x, y))) =
                (weak.upgrade(), anchor.get(), gesture.start_point())
                && page == s.current.get()
                && let Some(b) = s.hit(x + dx, y + dy, true)
            {
                s.select(s.with_text(|p| p.word_span(a, b)));
            }
        ));
        self.canvas.add_controller(drag);
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[strong]
            weak,
            move |_, x, y| if let Some(s) = weak.upgrade() {
                s.canvas
                    .set_cursor_from_name(Some(if s.hit(x, y, false).is_some() {
                        "text"
                    } else {
                        "default"
                    }));
            }
        ));
        self.canvas.add_controller(motion);
        text_menu::attach_pdf(
            &self.scroll,
            glib::clone!(
                #[strong]
                weak,
                move |_| weak.upgrade()?.selected()
            ),
            glib::clone!(
                #[strong]
                weak,
                move |_| if let Some(s) = weak.upgrade() {
                    s.all();
                }
            ),
            glib::clone!(
                #[strong]
                weak,
                move || weak.upgrade().is_some_and(|s| s.has_text())
            ),
        );
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, mods| {
            let Some(s) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if !mods
                .intersection(gtk::accelerator_get_default_mod_mask())
                .is_empty()
            {
                return glib::Propagation::Proceed;
            }
            match key {
                gdk::Key::Page_Up => s.go(s.current.get().saturating_sub(1)),
                gdk::Key::Page_Down => s.go(s.current.get() + 1),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.canvas.add_controller(keys);
    }
}

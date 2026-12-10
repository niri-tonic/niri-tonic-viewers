mod sizing;
mod vector;
use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::Cell, rc::Rc};
pub(super) use vector::vector;
const ADAPTIVE: u32 = 0;
pub(super) const ZOOM: [(u32, &str); 4] = [
    (ADAPTIVE, "Auto"),
    (75, "75 %"),
    (100, "100 %"),
    (125, "125 %"),
];
pub(super) const ACTIONS: [&str; 3] = ["reader-zoom", "reader-zoom-in", "reader-zoom-out"];

pub(super) fn zoom_model() -> gio::Menu {
    let menu = gio::Menu::new();
    for (z, label) in ZOOM {
        let item = gio::MenuItem::new(Some(label), None);
        item.set_action_and_target_value(Some("win.reader-zoom"), Some(&z.to_variant()));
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

/// The same viewport for raster images and rendered PDF pages. At 100%,
/// `pixels` is the content size in logical display pixels.
pub(super) struct Zoom {
    pub viewport: gtk::Overlay,
    pub surface: gtk::Overlay,
    pub picture: gtk::Picture,
    pub scroll: gtk::ScrolledWindow,
    pixels: Cell<(f64, f64)>,
    size: sizing::PaperSize,
    zoom: Cell<u32>,
    zoom_caption: gtk::Label,
}
impl Zoom {
    pub fn new(texture: &gdk::Texture, pixels: (f64, f64)) -> Rc<Self> {
        let zoom_caption = gtk::Label::new(Some("Auto"));
        let caption = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        let lens = gtk::Image::from_icon_name("system-search-symbolic");
        lens.set_pixel_size(14);
        caption.append(&lens);
        caption.append(&zoom_caption);
        caption.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
        let zoom = gtk::MenuButton::builder()
            .tooltip_text("Zoom (Ctrl++ / Ctrl+-)")
            .child(&caption)
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_top(6)
            .margin_end(20)
            .css_classes(["reader-zoom"])
            .build();
        let popup = gtk::PopoverMenu::from_model(Some(&zoom_model()));
        popup.add_css_class("reader-zoom-menu");
        zoom.set_popover(Some(&popup));

        // The size request comes from the logical dimensions, not from the
        // cached texture (which may be a higher-resolution PDF raster).
        let paper = gtk::Overlay::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Start)
            .build();
        let size: sizing::PaperSize = glib::Object::new();
        paper.set_child(Some(&size));
        let picture = gtk::Picture::builder()
            .paintable(texture)
            .content_fit(gtk::ContentFit::Fill)
            .can_target(false)
            .build();
        paper.add_overlay(&picture);
        let scroll = super::scroll(&paper);
        let viewport = gtk::Overlay::builder().child(&scroll).vexpand(true).build();
        viewport.add_overlay(&zoom);
        let s = Rc::new(Self {
            viewport,
            surface: paper,
            picture,
            scroll,
            pixels: Cell::new(pixels),
            size,
            zoom: Cell::new(ADAPTIVE),
            zoom_caption,
        });
        s.resize();
        s
    }
    pub fn set_pixels(&self, pixels: (f64, f64)) {
        self.pixels.set(pixels);
        self.resize();
    }
    pub fn dimensions(&self) -> (i32, i32) {
        self.size
            .dimensions(self.scroll.hadjustment().page_size().round() as i32)
    }
    fn resize(&self) {
        let z = self.zoom.get();
        self.size.configure(self.pixels.get(), z);
        self.surface.set_halign(if z == ADAPTIVE {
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
    }
    pub fn install_actions(
        self: &Rc<Self>,
        window: &gtk::ApplicationWindow,
        changed: impl Fn() + 'static,
    ) {
        let action = gio::SimpleAction::new_stateful(
            "reader-zoom",
            Some(u32::static_variant_type().as_ref()),
            &self.zoom.get().to_variant(),
        );
        let view = self.clone();
        action.connect_activate(move |a, param| {
            if let Some(z) = param
                .and_then(|v| v.get::<u32>())
                .filter(|z| ZOOM.iter().any(|(value, _)| value == z))
            {
                view.zoom.set(z);
                view.resize();
                changed();
                a.set_state(&z.to_variant());
            }
        });
        window.add_action(&action);
        for (name, delta) in [("reader-zoom-in", 1), ("reader-zoom-out", ZOOM.len() - 1)] {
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
}

pub(super) fn image(texture: &gdk::Texture, ui: &super::Panes) -> gtk::Widget {
    image_view(
        texture,
        (f64::from(texture.width()), f64::from(texture.height())),
        ui,
    )
    .viewport
    .clone()
    .upcast()
}

fn image_view(texture: &gdk::Texture, pixels: (f64, f64), ui: &super::Panes) -> Rc<Zoom> {
    let view = Zoom::new(texture, pixels);
    if let Some(window) = ui.workspace.root().and_downcast::<gtk::ApplicationWindow>() {
        view.install_actions(&window, || {});
    }
    super::text_menu::attach_image(&view.scroll);
    view
}

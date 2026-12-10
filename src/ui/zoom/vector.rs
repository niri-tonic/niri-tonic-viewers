use crate::viewers::Svg;
use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::Cell, rc::Rc, sync::Arc};

struct Raster {
    svg: Arc<Svg>,
    picture: gtk::Picture,
    requested: Cell<(u32, u32)>,
    displayed: Cell<(u32, u32)>,
    busy: Cell<bool>,
}

impl Raster {
    fn resize(self: &Rc<Self>, width: i32, height: i32, scale: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        self.requested.set(Svg::raster_size(
            f64::from(width) * f64::from(scale),
            f64::from(height) * f64::from(scale),
        ));
        self.schedule();
    }

    fn schedule(self: &Rc<Self>) {
        let target = self.requested.get();
        if self.displayed.get() == target || self.busy.replace(true) {
            return;
        }
        let svg = self.svg.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || svg.render(target.0, target.1)).await;
            let Some(state) = weak.upgrade() else {
                return;
            };
            state.busy.set(false);
            if target != state.requested.get() {
                state.schedule();
                return;
            }
            if let Ok(Ok(texture)) = result {
                state.picture.set_paintable(Some(&texture));
                state.displayed.set(target);
            }
        });
    }
}

pub(in crate::ui) fn vector(
    svg: Arc<Svg>,
    first: &gdk::Texture,
    ui: &crate::ui::Panes,
) -> gtk::Widget {
    let view = super::image_view(first, svg.dimensions(), ui);
    let initial = (first.width() as u32, first.height() as u32);
    let raster = Rc::new(Raster {
        svg,
        picture: view.picture.clone(),
        displayed: Cell::new(initial),
        requested: Cell::new(initial),
        busy: Cell::new(false),
    });
    let area = gtk::DrawingArea::builder()
        .can_target(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    let on_resize = raster.clone();
    area.connect_resize(move |w, width, height| on_resize.resize(width, height, w.scale_factor()));
    area.connect_scale_factor_notify(move |w| {
        raster.resize(w.width(), w.height(), w.scale_factor())
    });
    view.surface.add_overlay(&area);
    view.viewport.clone().upcast()
}

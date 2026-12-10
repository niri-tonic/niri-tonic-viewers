use super::ADAPTIVE;
use gtk::{glib, prelude::*, subclass::prelude::*};
use std::cell::Cell;

mod imp {
    use super::*;
    #[derive(Default)]
    pub struct PaperSize {
        pub pixels: Cell<(f64, f64)>,
        pub zoom: Cell<u32>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for PaperSize {
        const NAME: &'static str = "NiriTonicPaperSize";
        type Type = super::PaperSize;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for PaperSize {}
    impl WidgetImpl for PaperSize {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let width = if orientation == gtk::Orientation::Vertical {
                for_size
            } else {
                1
            };
            let (w, h) = self.obj().dimensions(width);
            let size = if orientation == gtk::Orientation::Horizontal {
                w
            } else {
                h
            };
            (size, size, -1, -1)
        }
    }
}

glib::wrapper! {
    pub struct PaperSize(ObjectSubclass<imp::PaperSize>) @extends gtk::Widget, @implements gtk::Accessible,gtk::Buildable,gtk::ConstraintTarget;
}

impl PaperSize {
    pub fn configure(&self, pixels: (f64, f64), zoom: u32) {
        self.imp().pixels.set(pixels);
        self.imp().zoom.set(zoom);
        self.queue_resize();
    }
    pub fn dimensions(&self, available: i32) -> (i32, i32) {
        let (w, h) = self.imp().pixels.get();
        let z = self.imp().zoom.get();
        let scale = if z == ADAPTIVE {
            f64::from(available.max(1)) / w.max(f64::EPSILON)
        } else {
            f64::from(z) / 100.
        };
        (
            (w * scale).round().max(1.) as i32,
            (h * scale).round().max(1.) as i32,
        )
    }
}

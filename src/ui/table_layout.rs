use gtk::{glib, prelude::*, subclass::prelude::*};
use std::cell::OnceCell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct TableLayout {
        pub children: OnceCell<(gtk::ScrolledWindow, gtk::Grid)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TableLayout {
        const NAME: &'static str = "NiriTonicTableLayout";
        type Type = super::TableLayout;
        type ParentType = gtk::LayoutManager;
    }
    impl ObjectImpl for TableLayout {}
    impl LayoutManagerImpl for TableLayout {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            _: &gtk::Widget,
            orientation: gtk::Orientation,
            width: i32,
        ) -> (i32, i32, i32, i32) {
            let (scroll, grid) = self.children.get().unwrap();
            if orientation == gtk::Orientation::Horizontal {
                return scroll.measure(orientation, width);
            }
            // A horizontally scrollable GtkScrolledWindow measures its child at
            // unspecified width. Measure wrapped cells at the actual viewport width.
            let min_width = grid.measure(gtk::Orientation::Horizontal, -1).0;
            let (min, natural, _, _) = grid.measure(orientation, width.max(min_width));
            let bar = if width >= 0 && width < min_width {
                scroll.hscrollbar().measure(orientation, -1).0
            } else {
                0
            };
            (min + bar, natural + bar, -1, -1)
        }

        fn allocate(&self, _: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            self.children
                .get()
                .unwrap()
                .0
                .allocate(width, height, baseline, None);
        }
    }
}

glib::wrapper! { pub struct TableLayout(ObjectSubclass<imp::TableLayout>) @extends gtk::LayoutManager; }

pub(super) fn wrap(grid: &gtk::Grid) -> gtk::Box {
    let scroll = gtk::ScrolledWindow::builder()
        .child(grid)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::External)
        .overlay_scrolling(false)
        .build();
    let layout: TableLayout = glib::Object::new();
    layout
        .imp()
        .children
        .set((scroll.clone(), grid.clone()))
        .unwrap();
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.set_margin_start(6);
    container.set_margin_end(6);
    container.append(&scroll);
    container.set_layout_manager(Some(layout));
    container
}

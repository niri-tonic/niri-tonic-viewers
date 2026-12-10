use gtk::{gio, glib, prelude::*};
use niri_tonic_viewer::{ui, viewers::Registry};
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

fn widgets(root: gtk::Widget) -> Vec<gtk::Widget> {
    let mut result = vec![root.clone()];
    let mut child = root.first_child();
    while let Some(w) = child {
        child = w.next_sibling();
        result.extend(widgets(w));
    }
    result
}

#[test]
#[ignore = "requires a graphical GTK display"]
fn windows_show_preview_and_file_details() {
    gtk::init().unwrap();
    let app = gtk::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let registry = Rc::new(Registry::new(vec![]).unwrap());
    for (file, field) in [
        ("README.md", "UTF-8"),
        ("tests/fixtures/pixel.png", "2 × 1 px"),
        ("tests/fixtures/pages.pdf", "PAGES"),
    ] {
        ui::window(&app, registry.clone(), Some(gio::File::for_path(file)));
        let win = app.active_window().unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            glib::MainContext::default().iteration(false);
            let children = widgets(win.clone().upcast());
            if children
                .iter()
                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                .any(|l| l.text() == field)
            {
                let area = children.iter().find(|w| w.has_css_class("column")).unwrap();
                let side = children
                    .iter()
                    .find(|w| w.has_css_class("sidebar"))
                    .unwrap();
                if side.width() > 0
                    && (1.9..2.2).contains(&(area.width() as f64 / side.width() as f64))
                {
                    break;
                }
            }
            assert!(
                Instant::now() < deadline,
                "Preview or layout missing: {file}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        win.close();
    }
}

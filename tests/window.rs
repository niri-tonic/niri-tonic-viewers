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
        ("docs/markdown.md", "UTF-8"),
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
                    if file.ends_with(".md") {
                        let article = children
                            .iter()
                            .find(|w| w.has_css_class("article"))
                            .unwrap()
                            .downcast_ref::<gtk::Label>()
                            .unwrap();
                        assert!(article.text().contains("Nord"));
                        if file == "docs/markdown.md" {
                            let scroller = article
                                .ancestor(gtk::ScrolledWindow::static_type())
                                .unwrap()
                                .downcast::<gtk::ScrolledWindow>()
                                .unwrap();
                            if scroller.vadjustment().upper() <= scroller.vadjustment().page_size()
                            {
                                assert!(
                                    Instant::now() < deadline,
                                    "Article never became scrollable"
                                );
                                continue;
                            }
                            article.emit_by_name::<bool>("activate-link", &[&"#notes"]);
                            assert!(scroller.vadjustment().value() > 0.);
                        }
                        verify_reader_menu(article);
                    }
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

fn verify_reader_menu(label: &gtk::Label) {
    let controllers = label.observe_controllers();
    let click = (0..controllers.n_items())
        .filter_map(|i| controllers.item(i)?.downcast::<gtk::GestureClick>().ok())
        .find(|g| g.button() == 3 && g.propagation_phase() == gtk::PropagationPhase::Capture)
        .unwrap();
    click.emit_by_name::<()>("pressed", &[&1i32, &8f64, &8f64]);
    let children = widgets(label.clone().upcast());
    let buttons: Vec<_> = children
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Button>())
        .collect();
    assert_eq!(buttons.len(), 2);
    assert_eq!(buttons[0].label().as_deref(), Some("Copy"));
    assert_eq!(buttons[1].label().as_deref(), Some("Select All"));
    assert!(!children.iter().any(|w| w.is::<gtk::Separator>()));
    buttons[1].emit_clicked();
    assert_eq!(
        label.selection_bounds(),
        Some((0, label.text().chars().count() as i32))
    );
}

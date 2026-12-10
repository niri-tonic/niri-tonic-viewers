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
    verify_markdown_block_spacing();
    let style = gtk::CssProvider::new();
    style.load_from_string(
        &niri_tonic_viewer::theme::Theme::load("nord")
            .unwrap()
            .css(&Default::default()),
    );
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().unwrap(),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let app = gtk::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let registry = Rc::new(Registry::new(vec![]).unwrap());
    for (file, field) in [
        ("README.md", "UTF-8"),
        ("docs/markdown.md", "UTF-8"),
        ("tests/fixtures/table.md", "UTF-8"),
        ("tests/fixtures/pixel.png", "2 × 1 px"),
        ("tests/fixtures/images/rotated.JPG", "40 × 80 px"),
        ("tests/fixtures/pages.pdf", "PAGES"),
        ("tests/fixtures/text.pdf", "PAGES"),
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
                    if file.ends_with("/table.md") {
                        let cells: Vec<_> = children
                            .iter()
                            .filter_map(|w| w.downcast_ref::<gtk::Label>())
                            .filter(|w| w.has_css_class("markdown-cell"))
                            .collect();
                        assert_eq!(cells.len(), 9);
                        if cells[4].width() == 0 {
                            assert!(Instant::now() < deadline);
                            continue;
                        }
                        assert!(cells[4].layout().line_count() > 1);
                        for (i, c) in cells.iter().enumerate() {
                            assert_eq!(c.xalign(), [0., 0.5, 1.][i % 3]);
                            let (_, bounds) = c.layout().pixel_extents();
                            let box_height = c.compute_bounds(area).unwrap().height();
                            assert_eq!(
                                box_height as i32 - bounds.height(),
                                12,
                                "Vertical padding of {}",
                                c.text()
                            );
                            assert!(
                                bounds.width() <= c.width() + 1
                                    && bounds.height() <= c.height() + 1,
                                "Cell clips {}",
                                c.text()
                            );
                        }
                    } else if file.ends_with(".JPG") || file.ends_with(".png") {
                        verify_image(&win, &children);
                    } else if file.ends_with("pages.pdf") {
                        if !children
                            .iter()
                            .filter_map(|w| w.downcast_ref::<gtk::Label>())
                            .any(|l| l.text() == "No text layer on this page")
                        {
                            assert!(Instant::now() < deadline);
                            continue;
                        }
                        let (menu, buttons) = zoom_menu(
                            children
                                .iter()
                                .find(|w| w.has_css_class("pdf-page"))
                                .unwrap(),
                        );
                        assert!(
                            !buttons.iter().any(|b| matches!(
                                b.label().as_deref(),
                                Some("Find" | "View Source")
                            ))
                        );
                        assert!(
                            buttons
                                .iter()
                                .filter(|b| matches!(
                                    b.label().as_deref(),
                                    Some("Copy" | "Select All")
                                ))
                                .all(|b| !b.is_sensitive())
                        );
                        menu.popdown();
                    } else if file.ends_with("text.pdf") {
                        let find = win
                            .downcast_ref::<gtk::ApplicationWindow>()
                            .unwrap()
                            .lookup_action("find")
                            .unwrap();
                        if !find.is_enabled() {
                            assert!(Instant::now() < deadline, "PDF text not indexed");
                            continue;
                        }
                        verify_pdf(&win, &children);
                    } else if file.ends_with(".md") {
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
                            let frames: Vec<_> = children
                                .iter()
                                .filter(|w| w.has_css_class("markdown-code-frame"))
                                .collect();
                            assert_eq!(frames.len(), 3);
                            let bar = scroller.vscrollbar();
                            assert!(bar.is_mapped());
                            let left = bar.compute_bounds(area).unwrap().x();
                            for frame in &frames {
                                let bounds = frame.compute_bounds(area).unwrap();
                                assert!(
                                    bounds.x() + bounds.width() < left,
                                    "Scrollbar overlaps code"
                                );
                            }
                            let rule = children
                                .iter()
                                .find(|w| w.has_css_class("markdown-rule"))
                                .unwrap();
                            assert_eq!(rule.width(), rule.parent().unwrap().width());
                            assert!(rule.width() > 0);
                            let rows: Vec<_> = children
                                .iter()
                                .filter(|w| w.has_css_class("markdown-table-row"))
                                .collect();
                            assert_eq!(rows.len(), 5);
                            let notes = children
                                .iter()
                                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                                .find(|l| l.text() == "Notes")
                                .unwrap();
                            assert_eq!(
                                notes.compute_bounds(area).unwrap().x(),
                                article.compute_bounds(area).unwrap().x()
                            );
                            let tip = children
                                .iter()
                                .find(|w| {
                                    w.has_css_class("markdown-alert") && w.has_css_class("tip")
                                })
                                .unwrap();
                            let body = widgets(tip.clone())
                                .into_iter()
                                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                                .find(|l| l.text().starts_with("TIP\n"))
                                .unwrap();
                            assert_eq!(body.justify(), gtk::Justification::Center);
                            let quote = children.iter().find(|w| w.has_css_class("quote")).unwrap();
                            let text = widgets(quote.clone())
                                .into_iter()
                                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                                .find(|l| l.text().starts_with("Une citation"))
                                .unwrap();
                            assert_eq!(text.xalign(), 0.);
                            assert_eq!(text.justify(), gtk::Justification::Left);
                            assert!(text.label().contains("<b>du gras</b>"));
                            let list = children
                                .iter()
                                .filter_map(|w| w.downcast_ref::<gtk::Label>())
                                .find(|l| l.text().contains("☑"))
                                .unwrap();
                            assert!(list.text().starts_with('☑'), "Blank line before list");
                            let quote_box = quote.compute_bounds(area).unwrap();
                            let list_top = list
                                .compute_point(
                                    area,
                                    &gtk::graphene::Point::new(0., list.layout_offsets().1 as f32),
                                )
                                .unwrap()
                                .y();
                            assert_eq!(
                                (list_top - quote_box.y() - quote_box.height()).round() as i32,
                                niri_tonic_viewer::viewers::markdown::BLOCK_GAP
                            );
                            let bottom = rows.last().unwrap().compute_bounds(area).unwrap();
                            let y = notes
                                .compute_point(
                                    area,
                                    &gtk::graphene::Point::new(0., notes.layout_offsets().1 as f32),
                                )
                                .unwrap()
                                .y();
                            assert_eq!(
                                (y - bottom.y() - bottom.height()).round() as i32,
                                niri_tonic_viewer::viewers::markdown::BLOCK_GAP,
                                "Gap between the table and Notes"
                            );
                            assert!(
                                rows[0].has_css_class("header") && rows[4].has_css_class("last")
                            );
                            let cells: Vec<_> = children
                                .iter()
                                .filter(|w| w.has_css_class("markdown-cell"))
                                .collect();
                            assert_eq!(cells.len(), 15);
                            for col in 0..3 {
                                let header = cells[col].compute_bounds(area).unwrap();
                                for cell in cells.iter().skip(col).step_by(3) {
                                    let rect = cell.compute_bounds(area).unwrap();
                                    assert_eq!(
                                        (rect.x(), rect.width()),
                                        (header.x(), header.width())
                                    );
                                    assert_eq!(
                                        cell.downcast_ref::<gtk::Label>().unwrap().xalign(),
                                        0.5
                                    );
                                }
                            }
                            for (frame, snippet) in
                                frames.iter().zip(["printf", "fmt.Println", "format!("])
                            {
                                let pos = article
                                    .layout()
                                    .index_to_pos(article.text().find(snippet).unwrap() as i32);
                                let (x, y) = article.layout_offsets();
                                let point = gtk::graphene::Point::new(
                                    (x + pos.x() / gtk::pango::SCALE) as f32,
                                    (y + pos.y() / gtk::pango::SCALE) as f32,
                                );
                                assert!(
                                    frame
                                        .compute_bounds(article)
                                        .unwrap()
                                        .contains_point(&point),
                                    "Frame misses {snippet}"
                                );
                            }
                            verify_link_hint(article);
                            verify_find(&win);
                            article.emit_by_name::<bool>("activate-link", &[&"#notes"]);
                            assert!(scroller.vadjustment().value() > 0.);
                        }
                        verify_reader_menu(article, file);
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

fn zoom_menu(canvas: &gtk::Widget) -> (gtk::Popover, Vec<gtk::Button>) {
    let scroll = canvas.ancestor(gtk::ScrolledWindow::static_type()).unwrap();
    let controllers = scroll.observe_controllers();
    let right = (0..controllers.n_items())
        .filter_map(|i| controllers.item(i)?.downcast::<gtk::GestureClick>().ok())
        .find(|g| g.button() == 3)
        .unwrap();
    right.emit_by_name::<()>("pressed", &[&1i32, &10f64, &10f64]);
    let menu = widgets(scroll)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Popover>().ok())
        .find(|p| p.has_css_class("text-menu"))
        .unwrap();
    let buttons: Vec<_> = widgets(menu.clone().upcast())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .collect();
    (menu, buttons)
}

fn verify_image(win: &gtk::Window, children: &[gtk::Widget]) {
    let pic = children
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::Picture>())
        .unwrap();
    let image = pic.paintable().unwrap();
    let scroll = pic
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let action = win
        .downcast_ref::<gtk::ApplicationWindow>()
        .unwrap()
        .lookup_action("reader-zoom")
        .unwrap();
    let wait = |check: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !check() {
            assert!(Instant::now() < deadline);
            glib::MainContext::default().iteration(false);
        }
    };
    assert_eq!(action.state().unwrap().get::<u32>(), Some(0));
    wait(&|| pic.width() > 0 && f64::from(pic.width()) == scroll.hadjustment().page_size());
    let (menu, buttons) = zoom_menu(pic.upcast_ref());
    assert_eq!(
        buttons
            .iter()
            .map(|b| b.label().unwrap().to_string())
            .collect::<Vec<_>>(),
        ["A", "75%", "100%", "125%"]
    );
    buttons[2].emit_clicked();
    assert_eq!(action.state().unwrap().get::<u32>(), Some(100));
    wait(&|| pic.width() == image.intrinsic_width() && pic.height() == image.intrinsic_height());
    drop(menu);
}

fn verify_pdf(win: &gtk::Window, children: &[gtk::Widget]) {
    let appwin = win.downcast_ref::<gtk::ApplicationWindow>().unwrap();
    let zoom = appwin.lookup_action("reader-zoom").unwrap();
    let canvas = children
        .iter()
        .find(|w| w.has_css_class("pdf-page"))
        .unwrap();
    let pager = children
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::Entry>())
        .unwrap();
    let pic = children
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::Picture>())
        .unwrap();
    let wait = |check: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !check() {
            assert!(Instant::now() < deadline, "PDF UI did not settle");
            glib::MainContext::default().iteration(false);
        }
    };
    let scroll = canvas
        .ancestor(gtk::ScrolledWindow::static_type())
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let fits = || {
        canvas.width() > 1
            && f64::from(canvas.width()) == scroll.hadjustment().page_size()
            && canvas.height() == (f64::from(canvas.width()) * 420. / 320.).round() as i32
    };
    assert_eq!(zoom.state().unwrap().get::<u32>(), Some(0));
    wait(&fits);
    let floating = children
        .iter()
        .find(|w| w.has_css_class("reader-zoom"))
        .unwrap();
    let viewport = floating
        .parent()
        .unwrap()
        .downcast::<gtk::Overlay>()
        .unwrap();
    assert_eq!(
        viewport.child().unwrap(),
        scroll.clone().upcast::<gtk::Widget>()
    );
    assert_eq!(canvas.compute_bounds(&viewport).unwrap().y(), 0.);
    assert!(widgets(floating.clone()).iter().any(|w| {
        w.downcast_ref::<gtk::Label>()
            .is_some_and(|l| l.text() == "Auto")
    }));
    let original = canvas.width();
    scroll.set_margin_end(48);
    wait(&|| fits() && canvas.width() < original);
    scroll.set_margin_end(0);
    wait(&fits);
    let detail = |key: &str| {
        children
            .iter()
            .filter_map(|w| w.downcast_ref::<gtk::Label>())
            .find(|l| l.text() == key)
            .unwrap()
            .next_sibling()
            .unwrap()
            .downcast::<gtk::Label>()
            .unwrap()
            .text()
    };
    let tokens = |text: &str| {
        format!(
            "{} (o200k_base)",
            tiktoken_rs::o200k_base_singleton().count_ordinary(text)
        )
    };
    assert_eq!(detail("PAGES"), "2");
    wait(&|| detail("ESTIMATED TOKENS") == tokens("Nord first page"));
    assert_eq!(
        (
            detail("LINES").as_str(),
            detail("WORDS").as_str(),
            detail("CHARACTERS").as_str()
        ),
        ("1", "3", "15")
    );
    for (action, level) in [
        ("reader-zoom-in", 75u32),
        ("reader-zoom-in", 100),
        ("reader-zoom-in", 125),
        ("reader-zoom-in", 0),
        ("reader-zoom-out", 125),
        ("reader-zoom-out", 100),
    ] {
        appwin.lookup_action(action).unwrap().activate(None);
        assert_eq!(zoom.state().unwrap().get::<u32>(), Some(level));
        if level == 0 {
            wait(&fits);
        } else {
            wait(&|| canvas.width() == (320. * f64::from(level) / 75.).round() as i32);
        }
    }
    let (menu, buttons) = zoom_menu(canvas);
    for name in ["Copy", "Select All", "Find"] {
        assert!(
            buttons.iter().any(|b| b.label().as_deref() == Some(name)),
            "Missing {name}"
        );
    }
    assert!(
        !buttons
            .iter()
            .any(|b| b.label().as_deref() == Some("View Source"))
    );
    let category = menu.child().unwrap().first_child().unwrap();
    assert!(category.has_css_class("zoom-category"));
    let options: Vec<_> = widgets(category)
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::ToggleButton>().ok())
        .collect();
    assert_eq!(
        options
            .iter()
            .map(|b| b.label().unwrap().to_string())
            .collect::<Vec<_>>(),
        ["A", "75%", "100%", "125%"]
    );
    assert!(options[2].is_active());
    options[1].emit_clicked();
    assert_eq!(zoom.state().unwrap().get::<u32>(), Some(75));

    let find = appwin.lookup_action("find").unwrap();
    find.activate(None);
    let dialog = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.transient_for().as_ref() == Some(win))
        .unwrap();
    let controls = widgets(dialog.clone().upcast());
    controls
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::Entry>())
        .unwrap()
        .set_text("nOrD");
    let status = controls
        .iter()
        .find_map(|w| {
            w.downcast_ref::<gtk::Label>()
                .filter(|l| l.has_css_class("muted"))
        })
        .unwrap();
    assert_eq!(status.text(), "1 / 2");
    controls
        .iter()
        .filter_map(|w| w.downcast_ref::<gtk::Button>())
        .find(|b| b.label().as_deref() == Some("Next"))
        .unwrap()
        .emit_clicked();
    assert_eq!(status.text(), "2 / 2");
    wait(&|| {
        pager.text() == "2"
            && pic.paintable().is_some()
            && canvas.width() == 420
            && canvas.height() == 320
    });
    find.activate(None);
    wait(&|| detail("ESTIMATED TOKENS") == tokens("Nord second page\nMore text here."));
    assert_eq!(
        (
            detail("LINES").as_str(),
            detail("WORDS").as_str(),
            detail("CHARACTERS").as_str()
        ),
        ("2", "6", "32")
    );
    pager.set_text("1");
    pager.emit_activate();
    wait(&|| pic.paintable().is_some() && canvas.width() == 320 && canvas.height() == 420);
    assert_eq!(detail("WORDS"), "3");
    pager.set_text("999");
    pager.emit_activate();
    assert_eq!(pager.text(), "1");
}

fn verify_markdown_block_spacing() {
    use niri_tonic_viewer::viewers::markdown::{BLOCK_GAP, LIST_ITEM_GAP, render};
    let doc = render("# Grand\n\n###### Petit\n\nTexte\n\n- Un\n- Deux\n\nParagraphe");
    let label = gtk::Label::new(None);
    label.set_markup(&doc.markup);
    assert_eq!(
        label.text(),
        "Grand\n\nPetit\n\nTexte\n\n•  Un\n\n•  Deux\n\nParagraphe"
    );
    let layout = label.layout();
    let mut iter = layout.iter();
    let mut gaps = Vec::new();
    loop {
        if iter.line_readonly().unwrap().length() == 0 {
            let (top, bottom) = iter.line_yrange();
            gaps.push(bottom - top);
        }
        if !iter.next_line() {
            break;
        }
    }
    assert_eq!(
        gaps,
        [BLOCK_GAP, BLOCK_GAP, BLOCK_GAP, LIST_ITEM_GAP, BLOCK_GAP]
            .map(|px| px * gtk::pango::SCALE)
    );
}

fn verify_reader_menu(label: &gtk::Label, file: &str) {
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
    assert_eq!(buttons.len(), 4);
    assert_eq!(buttons[0].label().as_deref(), Some("Copy"));
    assert_eq!(buttons[1].label().as_deref(), Some("Select All"));
    assert_eq!(buttons[2].label().as_deref(), Some("Find"));
    assert_eq!(buttons[3].label().as_deref(), Some("View Source"));
    assert!(buttons.iter().all(|b| !b.has_focus()));
    assert!(!children.iter().any(|w| w.is::<gtk::Separator>()));
    buttons[1].emit_clicked();
    let win = label
        .root()
        .and_downcast::<gtk::ApplicationWindow>()
        .unwrap();
    let act = |name| gtk::prelude::WidgetExt::activate_action(&win, name, None).unwrap();
    let copied = || {
        glib::MainContext::default()
            .block_on(label.clipboard().read_text_future())
            .unwrap()
            .unwrap()
            .to_string()
    };
    let source = std::fs::read_to_string(file).unwrap();
    act("doc.copy");
    assert_eq!(copied(), source);
    act("doc.select-all");
    assert!(label.attributes().is_none());
    click.emit_by_name::<()>("pressed", &[&1i32, &8f64, &8f64]);
    widgets(label.clone().upcast())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.label().as_deref() == Some("View Source") && b.is_mapped())
        .unwrap()
        .emit_clicked();
    let raw = widgets(win.clone().upcast())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .find(|l| l.has_css_class("markdown-source"))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !raw.is_mapped() || raw.width() == 0 {
        assert!(Instant::now() < deadline, "View Source did not open");
        glib::MainContext::default().iteration(false);
    }
    assert_eq!(raw.text(), source);
    let stack = raw.ancestor(gtk::Stack::static_type()).unwrap();
    let first_line = raw
        .compute_point(
            &stack,
            &gtk::graphene::Point::new(0., raw.layout_offsets().1 as f32),
        )
        .unwrap();
    assert!(
        (0.0..=9.0).contains(&first_line.y()),
        "First source line starts at {} px",
        first_line.y()
    );
    raw.select_region(0, 6);
    act("doc.copy");
    assert_eq!(copied(), source.chars().take(6).collect::<String>());
    act("doc.select-all");
    act("doc.copy");
    assert_eq!(copied(), source);
    act("doc.select-all");
    assert!(raw.selection_bounds().is_none());
    widgets(win.clone().upcast())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Button>().ok())
        .find(|b| b.action_name().as_deref() == Some("doc.source"))
        .unwrap()
        .emit_clicked();
    assert!(label.is_mapped());
}

fn verify_link_hint(label: &gtk::Label) {
    let controllers = label.observe_controllers();
    let motion = (0..controllers.n_items())
        .filter_map(|i| {
            controllers
                .item(i)?
                .downcast::<gtk::EventControllerMotion>()
                .ok()
        })
        .find(|c| c.name().as_deref() == Some("markdown-link-hover"))
        .unwrap();
    let pos = label
        .layout()
        .index_to_pos(label.text().find("Blocs de code").unwrap() as i32);
    let (x, y) = label.layout_offsets();
    let x = f64::from(x + pos.x() / gtk::pango::SCALE + 1);
    let y = f64::from(y + (pos.y() + pos.height() / 2) / gtk::pango::SCALE);
    motion.emit_by_name::<()>("motion", &[&x, &y]);
    let has_popup = || {
        widgets(label.clone().upcast())
            .iter()
            .any(|w| w.has_css_class("link-hint"))
    };
    assert!(!has_popup());
    let start = Instant::now();
    while !has_popup() {
        assert!(start.elapsed() < Duration::from_secs(2));
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(start.elapsed() >= Duration::from_millis(240));
    motion.emit_by_name::<()>("leave", &[]);
    assert!(!has_popup());
}

fn verify_find(win: &gtk::Window) {
    let action = win
        .downcast_ref::<gtk::ApplicationWindow>()
        .unwrap()
        .lookup_action("find")
        .unwrap();
    action.activate(None);
    let dialog = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.transient_for().as_ref() == Some(win))
        .unwrap();
    let children = widgets(dialog.clone().upcast());
    let entry = children
        .iter()
        .find_map(|w| w.downcast_ref::<gtk::Entry>())
        .unwrap();
    let status = children
        .iter()
        .find(|w| w.has_css_class("muted"))
        .unwrap()
        .downcast_ref::<gtk::Label>()
        .unwrap();
    let button = |name: &str| {
        children
            .iter()
            .filter_map(|w| w.downcast_ref::<gtk::Button>())
            .find(|b| b.label().as_deref() == Some(name))
            .unwrap()
    };
    entry.set_text("nOtEs");
    assert_eq!(status.text(), "1 / 2");
    let controllers = dialog.observe_controllers();
    let keys = (0..controllers.n_items())
        .filter_map(|i| {
            controllers
                .item(i)?
                .downcast::<gtk::EventControllerKey>()
                .ok()
        })
        .find(|k| k.propagation_phase() == gtk::PropagationPhase::Capture)
        .unwrap();
    for (key, expected) in [(gtk::gdk::Key::n, "2 / 2"), (gtk::gdk::Key::p, "1 / 2")] {
        assert!(keys.emit_by_name::<bool>(
            "key-pressed",
            &[&key, &0u32, &gtk::gdk::ModifierType::CONTROL_MASK]
        ));
        assert_eq!(status.text(), expected);
    }
    button("Previous").emit_clicked();
    assert_eq!(status.text(), "2 / 2");
    button("Next").emit_clicked();
    assert_eq!(status.text(), "1 / 2");
    entry.set_text(".*");
    assert_eq!(status.text(), "No matches");
    assert!(!button("Next").is_sensitive());
    entry.set_text("Quantité");
    assert_eq!(status.text(), "1 / 1");
    let cell = widgets(win.clone().upcast())
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Label>().ok())
        .find(|l| l.text() == "Quantité")
        .unwrap();
    let highlighted = || {
        widgets(cell.parent().unwrap())
            .iter()
            .any(|w| w.widget_name() == "markdown-match")
    };
    assert!(highlighted());
    action.activate(None);
    assert!(!dialog.is_visible());
    assert!(!highlighted());
    win.downcast_ref::<gtk::ApplicationWindow>()
        .unwrap()
        .lookup_action("find-next")
        .unwrap()
        .activate(None);
    assert!(highlighted(), "Navigate the last query after closing Find");
}

//! Run on a private X11 display with xdotool on PATH.
use gtk::{gio, glib, graphene, pango, prelude::*};
use niri_tonic_viewer::{ui, viewers::Registry};
use std::{
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

fn find_label(widget: &gtk::Widget, prefix: &str) -> Option<gtk::Label> {
    if let Some(l) = widget.downcast_ref::<gtk::Label>()
        && l.is_mapped()
        && l.text().starts_with(prefix)
    {
        return Some(l.clone());
    }
    let mut child = widget.first_child();
    while let Some(w) = child {
        if let Some(l) = find_label(&w, prefix) {
            return Some(l);
        }
        child = w.next_sibling();
    }
    None
}

async fn input(args: &[&str]) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    gio::spawn_blocking(move || {
        let output = Command::new("xdotool")
            .args(["search", "--onlyvisible", "--name", "^Niri Tonic Viewer$"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    })
    .await
    .unwrap();
}

#[test]
#[ignore = "requires an isolated X11 display and xdotool"]
fn pointer_selection_copies_markdown_across_table_cells() {
    gtk::init().unwrap();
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
    ui::window(
        &app,
        Rc::new(Registry::new(vec![]).unwrap()),
        Some(gio::File::for_path("tests/fixtures/table.md")),
    );
    let window = app.active_window().unwrap();
    glib::MainContext::default().block_on(async {
        let deadline = Instant::now() + Duration::from_secs(8);
        let last = loop {
            if let Some(l) = find_label(window.upcast_ref(), "中央")
                && l.width() > 0
            {
                break l;
            }
            assert!(Instant::now() < deadline, "Table not allocated");
            glib::timeout_future(Duration::from_millis(10)).await;
        };
        let first = find_label(window.upcast_ref(), "NOTE\n").unwrap();
        let pos = |l: &gtk::Label, byte: usize| {
            let rect = l.layout().index_to_pos(byte as i32);
            let (x, y) = l.layout_offsets();
            let p = l
                .compute_point(
                    &window,
                    &graphene::Point::new(
                        (x + rect.x() / pango::SCALE + 1) as f32,
                        (y + (rect.y() + rect.height() / 2) / pango::SCALE) as f32,
                    ),
                )
                .unwrap();
            [p.x().round().to_string(), p.y().round().to_string()]
        };
        let seen: Vec<_> = ["NOTE\n", "Été", "中央", "Notes", "TIP\n", "A quote"]
            .iter()
            .map(|s| find_label(window.upcast_ref(), s).unwrap())
            .collect();
        let painted = |label: &gtk::Label| {
            std::iter::successors(label.parent().unwrap().first_child(), |w| w.next_sibling())
                .any(|w| w.widget_name() == "markdown-selection")
        };
        let formatting = |l: &gtk::Label| l.layout().attributes().map(|a| a.to_str());
        let baseline: Vec<_> = seen.iter().map(formatting).collect();
        let [x1, y1] = pos(&first, first.text().find("table").unwrap());
        let [x2, y2] = pos(&last, "中".len());
        input(&[
            "windowfocus",
            "mousemove",
            "--window",
            "%1",
            &x1,
            &y1,
            "mousedown",
            "1",
            "sleep",
            "0.1",
            "mousemove",
            "--window",
            "%1",
            &x2,
            &y2,
            "sleep",
            "0.1",
            "mouseup",
            "1",
            "key",
            "ctrl+c",
        ])
        .await;
        glib::timeout_future(Duration::from_millis(80)).await;
        let copied = window
            .clipboard()
            .read_text_future()
            .await
            .unwrap()
            .expect("Clipboard was empty after drag");
        let source = include_str!("fixtures/table.md");
        assert_eq!(
            copied,
            &source[source.find("table can").unwrap()..source.find("中央").unwrap() + "中".len()]
        );
        let details = find_label(window.upcast_ref(), "TYPE").unwrap();
        for scenario in ["drag", "native", "all"] {
            if scenario == "native" {
                last.select_region(0, -1);
            } else if scenario == "all" {
                input(&["key", "ctrl+a"]).await;
                glib::timeout_future(Duration::from_millis(50)).await;
                for l in &seen {
                    // Force a real Pango layout while highlighted; checking
                    // GtkLabel::attributes alone misses stale markup paint.
                    let _ = l.layout();
                    assert!(painted(l));
                }
            } else {
                assert!(painted(&last) && painted(&first));
            }
            let [x, y] = if scenario == "all" {
                pos(&last, 0)
            } else {
                pos(&details, 0)
            };
            input(&["mousemove", "--window", "%1", &x, &y, "click", "1"]).await;
            glib::timeout_future(Duration::from_millis(50)).await;
            for (l, base) in seen.iter().zip(&baseline) {
                assert!(l.selection_bounds().is_none() && !painted(l));
                assert_eq!(
                    &formatting(l),
                    base,
                    "Residual highlight on {} after {scenario}",
                    l.text()
                );
            }
        }
        let [rx, ry] = pos(&first, 0);
        input(&[
            "mousemove",
            "--window",
            "%1",
            &rx,
            &ry,
            "mousedown",
            "3",
            "sleep",
            "0.1",
            "mouseup",
            "3",
        ])
        .await;
        glib::timeout_future(Duration::from_millis(100)).await;
        let source_row = find_label(window.upcast_ref(), "View Source").unwrap();
        let menu = source_row
            .ancestor(gtk::Popover::static_type())
            .unwrap()
            .downcast::<gtk::Popover>()
            .unwrap();
        assert!(
            menu.has_css_class("pointer-pending"),
            "Menu reacted to a stationary pointer"
        );
        let point = source_row
            .compute_point(&menu, &graphene::Point::new(4., 4.))
            .unwrap();
        let surface = menu
            .surface()
            .unwrap()
            .dynamic_cast::<gtk::gdk::Popup>()
            .unwrap();
        let (sx, sy) = menu.surface_transform();
        let (x, y) = (
            (point.x() as f64 + sx + f64::from(surface.position_x()))
                .round()
                .to_string(),
            (point.y() as f64 + sy + f64::from(surface.position_y()))
                .round()
                .to_string(),
        );
        // Enter the popup, then move within the row as with a physical mouse.
        // Wayland can report only a crossing for a single pointer warp.
        let approach = (x.parse::<i32>().unwrap() + 6).to_string();
        input(&[
            "mousemove",
            "--window",
            "%1",
            &approach,
            &y,
            "sleep",
            "0.05",
            "mousemove",
            "--window",
            "%1",
            &x,
            &y,
        ])
        .await;
        glib::timeout_future(Duration::from_millis(100)).await;
        assert!(
            !menu.has_css_class("pointer-pending"),
            "Intentional pointer motion did not restore hover"
        );
        menu.popdown();
        input(&[
            "mousemove",
            "--window",
            "%1",
            &rx,
            &ry,
            "click",
            "1",
            "key",
            "ctrl+s",
        ])
        .await;
        glib::timeout_future(Duration::from_millis(80)).await;
        let raw = find_label(window.upcast_ref(), "> [!NOTE]").unwrap();
        assert!(
            raw.selection_bounds().is_none(),
            "Opening source selected its text"
        );
        let [x, y] = pos(&raw, 0);
        input(&[
            "mousemove",
            "--window",
            "%1",
            &x,
            &y,
            "click",
            "1",
            "key",
            "ctrl+a",
            "ctrl+s",
        ])
        .await;
        glib::timeout_future(Duration::from_millis(80)).await;
        assert!(first.is_mapped());
        assert!(
            seen.iter()
                .all(|l| l.selection_bounds().is_none() && !painted(l)),
            "Returning to the document selected a rendered section"
        );
        input(&["key", "ctrl+s", "ctrl+a", "ctrl+c"]).await;
        glib::timeout_future(Duration::from_millis(80)).await;
        assert!(find_label(window.upcast_ref(), "> [!NOTE]").is_some());
        assert_eq!(
            window
                .clipboard()
                .read_text_future()
                .await
                .unwrap()
                .unwrap(),
            source
        );
    });
    window.close();
}

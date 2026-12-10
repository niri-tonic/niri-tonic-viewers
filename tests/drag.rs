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

#[test]
#[ignore = "requires an isolated X11 display and xdotool"]
fn pointer_selection_copies_markdown_across_table_cells() {
    gtk::init().unwrap();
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
        let [x1, y1] = pos(&first, first.text().find("table").unwrap());
        let [x2, y2] = pos(&last, "中".len());
        gio::spawn_blocking(move || {
            let out = Command::new("xdotool")
                .args([
                    "search",
                    "--onlyvisible",
                    "--name",
                    "^Niri Tonic Viewer$",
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
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        })
        .await
        .unwrap();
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
        let [x, y] = pos(&details, 0);
        for native in [false, true] {
            if native {
                last.select_region(0, -1);
            } else {
                assert!(last.attributes().is_some() && first.attributes().is_some());
            }
            let (x, y) = (x.clone(), y.clone());
            gio::spawn_blocking(move || {
                assert!(
                    Command::new("xdotool")
                        .args([
                            "search",
                            "--onlyvisible",
                            "--name",
                            "^Niri Tonic Viewer$",
                            "mousemove",
                            "--window",
                            "%1",
                            &x,
                            &y,
                            "click",
                            "1"
                        ])
                        .status()
                        .unwrap()
                        .success()
                );
            })
            .await
            .unwrap();
            glib::timeout_future(Duration::from_millis(50)).await;
            assert!(
                last.selection_bounds().is_none()
                    && last.attributes().is_none()
                    && first.attributes().is_none()
            );
        }
        gio::spawn_blocking(|| {
            assert!(
                Command::new("xdotool")
                    .args(["key", "ctrl+s", "ctrl+a", "ctrl+c"])
                    .status()
                    .unwrap()
                    .success()
            );
        })
        .await
        .unwrap();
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

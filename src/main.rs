use gtk::{gdk, gio, glib, prelude::*};
use niri_tonic_viewer::{
    config,
    theme::{Theme, detect_fonts},
    ui,
    viewers::Registry,
};
use std::rc::Rc;

fn main() -> glib::ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("niri-tonic-viewer: {e}");
            glib::ExitCode::FAILURE
        }
    }
}
fn run() -> Result<glib::ExitCode, String> {
    let (paths, config) = config::load()?;
    let theme = Theme::load(&config.appearance.theme)?;
    let css = theme.css(&detect_fonts(&config.appearance, &paths));
    let registry = Rc::new(Registry::new(config.extensions)?);
    let app = gtk::Application::builder()
        .application_id("io.github.tdesaules.NiriTonicViewer")
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(move |app| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&css);
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().expect("GTK display"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        app.set_accels_for_action("win.open", &["<Primary>o"]);
        app.set_accels_for_action("win.find", &["<Primary>f"]);
        app.set_accels_for_action("win.find-next", &["<Primary>n"]);
        app.set_accels_for_action("win.find-prev", &["<Primary>p"]);
        app.set_accels_for_action(
            "win.close",
            &["<Primary>w", "Escape", "<Alt>F4", "<Primary><Shift>q"],
        );
    });
    let viewers = registry.clone();
    app.connect_activate(move |app| ui::window(app, viewers.clone(), None));
    app.connect_open(move |app, files, _| {
        for file in files {
            ui::window(app, registry.clone(), Some(file.clone()));
        }
    });
    Ok(app.run())
}

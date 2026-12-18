use gtk::{gdk, gio, glib, prelude::*};
use niri_tonic_viewers::{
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
            eprintln!("niri-tonic-viewers: {e}");
            glib::ExitCode::FAILURE
        }
    }
}
fn run() -> Result<glib::ExitCode, String> {
    let arg = std::env::args_os().nth(1);
    if arg.as_deref() == Some("--version".as_ref()) {
        let version =
            option_env!("NIRI_TONIC_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        println!("{} {version}", env!("CARGO_PKG_NAME"));
        return Ok(glib::ExitCode::SUCCESS);
    }
    let (paths, config) = config::load()?;
    let theme = Theme::load(&config.appearance.theme)?;
    let css = theme.css(&detect_fonts(&config.appearance, &paths));
    let registry = Rc::new(Registry::new(config.extensions)?);
    if arg.as_deref() == Some("--check-config".as_ref()) {
        return Ok(glib::ExitCode::SUCCESS);
    }
    if arg.as_deref() == Some("--smoke-test".as_ref()) {
        return smoke(registry);
    }
    let app = gtk::Application::builder()
        .application_id("io.github.tdesaules.NiriTonicViewers")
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
        ui::set_accelerators(app);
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

// Exercise the installed executable and the README from its archive, not a
// second binary built by `cargo test` or a document from the source checkout.
fn smoke(registry: Rc<Registry>) -> Result<glib::ExitCode, String> {
    use std::time::{Duration, Instant};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let readme = exe
        .parent()
        .and_then(|p| p.parent())
        .ok_or("missing install prefix")?
        .join("share/doc/niri-tonic-viewers/README.md");
    gtk::init().map_err(|e| e.to_string())?;
    let app = gtk::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gio::Cancellable::NONE)
        .map_err(|e| e.to_string())?;
    ui::window(&app, registry, Some(gio::File::for_path(readme)));
    fn article(widget: &gtk::Widget) -> bool {
        widget.has_css_class("article") && widget.is_mapped()
            || std::iter::successors(widget.first_child(), gtk::Widget::next_sibling)
                .any(|w| article(&w))
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        glib::MainContext::default().iteration(false);
        if let Some(window) = app.active_window()
            && article(window.upcast_ref())
        {
            window.close();
            return Ok(glib::ExitCode::SUCCESS);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err("installed README preview did not map".into())
}

use crate::viewers::{Details, Preview, Registry};
mod article_frames;
mod document;
mod markdown;
mod pdf;
mod search;
mod table_layout;
mod zoom;
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    os::unix::fs::MetadataExt,
    path::Path,
    rc::{Rc, Weak},
};

fn label(text: &str, class: &str) -> gtk::Label {
    let label = selectable_label(text, class);
    text_menu::attach(
        &label,
        |l| {
            let (start, end) = l.selection_bounds()?;
            Some(
                l.text()
                    .chars()
                    .skip(start as usize)
                    .take((end - start) as usize)
                    .collect(),
            )
        },
        |l| {
            l.grab_focus();
            l.select_region(0, -1)
        },
    );
    label
}
fn selectable_label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes([class])
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .build()
}
fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .css_classes(["reader-scroll"])
        .overlay_scrolling(false)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
}
fn message(text: &str, class: &str) -> gtk::Widget {
    label(text, class).upcast()
}
fn details(path: &Path) -> Result<Details, String> {
    let meta = path.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Select a regular file".into());
    }
    let date = glib::DateTime::from_unix_local(meta.mtime())
        .and_then(|d| d.format("%Y-%m-%d %H:%M:%S %Z"))
        .map(|s| s.to_string())
        .unwrap_or_default();
    Ok(vec![
        ("Path".into(), path.display().to_string()),
        (
            "Extension".into(),
            path.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
        ),
        (
            "Size".into(),
            format!("{} ({} B)", glib::format_size(meta.len()), meta.len()),
        ),
        ("Modified".into(), date),
        (
            "Permissions".into(),
            format!("{:04o}", meta.mode() & 0o7777),
        ),
    ])
}

struct Panes {
    workspace: gtk::Box,
    sidebar: gtk::Box,
    title: gtk::Label,
    request: Cell<u64>,
    registry: Rc<Registry>,
    search: Rc<search::Search>,
    document: RefCell<Weak<document::Document>>,
}
impl Panes {
    fn add_detail(&self, key: &str, value: &str) -> gtk::Label {
        let group = gtk::Box::new(gtk::Orientation::Vertical, 4);
        group.append(&label(&key.to_uppercase(), "category"));
        let value = label(value, if key == "Path" { "path" } else { "muted" });
        group.append(&value);
        self.sidebar.append(&group);
        value
    }
    fn show(&self, widget: gtk::Widget) {
        if let Some(old) = self.workspace.first_child() {
            self.workspace.remove(&old);
        }
        self.workspace.append(&widget);
    }
    fn reset_document(&self) {
        self.request.set(self.request.get() + 1);
        self.document.take();
        if let Some(window) = self
            .workspace
            .root()
            .and_downcast::<gtk::ApplicationWindow>()
        {
            window.insert_action_group("doc", gio::ActionGroup::NONE);
            for name in zoom::ACTIONS {
                window.remove_action(name);
            }
        }
        self.search.unset_document();
    }
    fn open(self: &Rc<Self>, file: gio::File) {
        self.reset_document();
        let id = self.request.get();
        while let Some(w) = self.sidebar.first_child() {
            self.sidebar.remove(&w);
        }
        self.title
            .set_text(&file.basename().unwrap_or_default().to_string_lossy());
        let Some(path) = file.path() else {
            self.show(message("Only local files are supported", "error"));
            return;
        };
        self.show(message("Loading…", "muted"));
        let viewer = self.registry.find(&path);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let mut fields = details(&path)?;
                let doc = viewer
                    .ok_or_else(|| "No viewer registered for this extension".to_string())
                    .and_then(|v| {
                        let mut doc = (v.load)(&path);
                        let detected = doc.as_mut().ok().and_then(|d| {
                            let i = d.details.iter().position(|(k, _)| k == "Type")?;
                            Some(d.details.remove(i).1)
                        });
                        fields.insert(
                            0,
                            ("Type".into(), detected.unwrap_or_else(|| v.name.clone())),
                        );
                        doc
                    });
                Ok::<_, String>((fields, doc))
            })
            .await
            .unwrap_or_else(|_| Err("Viewer stopped unexpectedly".into()));
            let Some(ui) = weak.upgrade().filter(|ui| ui.request.get() == id) else {
                return;
            };
            let (mut fields, doc) = result.unwrap_or_else(|e| (vec![], Err(e)));
            let content = doc.map(|doc| {
                fields.extend(doc.details);
                doc.preview
            });
            for (key, value) in fields {
                ui.add_detail(&key, &value);
            }
            ui.show(match content {
                Ok(p) => preview(p, &file, &ui),
                Err(e) => message(&e, "error"),
            });
        });
    }
}
fn preview(content: Preview, file: &gio::File, ui: &Rc<Panes>) -> gtk::Widget {
    match content {
        Preview::Image(image) => zoom::image(&image, ui),
        Preview::Vector { svg, first } => zoom::vector(svg, &first, ui),
        Preview::Markup(document) => markdown::page(*document, file, ui),
        Preview::Pages(book) => pdf::page(book, ui),
    }
}

pub fn set_accelerators(app: &gtk::Application) {
    app.set_accels_for_action("win.open", &["<Primary>o"]);
    app.set_accels_for_action("win.find", &["<Primary>f"]);
    app.set_accels_for_action("win.find-next", &["<Primary>n"]);
    app.set_accels_for_action("win.find-prev", &["<Primary>p"]);
    app.set_accels_for_action(
        "win.reader-zoom-in",
        &["<Primary>plus", "<Primary>equal", "<Primary>KP_Add"],
    );
    app.set_accels_for_action(
        "win.reader-zoom-out",
        &["<Primary>minus", "<Primary>KP_Subtract"],
    );
    app.set_accels_for_action(
        "win.close",
        &["<Primary>w", "Escape", "<Alt>F4", "<Primary><Shift>q"],
    );
}

pub fn window(app: &gtk::Application, registry: Rc<Registry>, initial: Option<gio::File>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Niri Tonic Viewers")
        .default_width(1120)
        .default_height(720)
        .width_request(420)
        .height_request(300)
        .decorated(false)
        .build();
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label("Niri Tonic Viewers", "path");
    title.set_wrap(false);
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    title.set_hexpand(true);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.set_tooltip_text(Some("Close window"));
    close.add_css_class("close-control");
    close.set_action_name(Some("win.close"));
    heading.append(&title);
    heading.append(&close);
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .column_spacing(12)
        .vexpand(true)
        .build();
    grid.add_css_class("app-content");
    let workspace = gtk::Box::new(gtk::Orientation::Vertical, 8);
    workspace.add_css_class("column");
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 16);
    let right = gtk::Box::new(gtk::Orientation::Vertical, 16);
    right.add_css_class("sidebar");
    right.append(&heading);
    right.append(&scroll(&sidebar));
    grid.attach(&workspace, 0, 0, 2, 1);
    grid.attach(&right, 2, 0, 1, 1);
    window.set_child(Some(&grid));
    document::keyboard(&window);
    let ui = Rc::new(Panes {
        workspace,
        sidebar,
        title,
        registry,
        search: search::Search::install(&window),
        document: Default::default(),
        request: Cell::new(0),
    });
    document::dismiss_on_click(&window, &ui);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Supported files"));
    for ext in ui.registry.suffixes() {
        filter.add_suffix(ext);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .filters(&filters)
        .default_filter(&filter)
        .build();
    let action = gio::SimpleAction::new("open", None);
    let parent = window.downgrade();
    let panes = ui.clone();
    action.connect_activate(move |_, _| {
        let Some(parent) = parent.upgrade() else {
            return;
        };
        let future = dialog.open_future(Some(&parent));
        let panes = panes.clone();
        glib::spawn_future_local(async move {
            match future.await {
                Ok(file) => panes.open(file),
                Err(e) if e.matches(gtk::DialogError::Dismissed) => {}
                Err(e) => {
                    panes.reset_document();
                    panes.show(message(&e.to_string(), "error"));
                }
            }
        });
    });
    window.add_action(&action);
    let quit = gio::SimpleAction::new("close", None);
    let parent = window.downgrade();
    quit.connect_activate(move |_, _| {
        if let Some(w) = parent.upgrade() {
            w.close()
        }
    });
    window.add_action(&quit);
    if let Some(file) = initial {
        ui.open(file);
    } else {
        ui.show(message("Open a file to preview it  ·  Ctrl+O", "muted"));
    }
    close.grab_focus();
    window.present();
}
mod text_menu;

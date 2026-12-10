use crate::viewers::{Details, Preview, Registry};
mod article_frames;
use gtk::{gdk, gio, glib, prelude::*};
use std::{cell::Cell, os::unix::fs::MetadataExt, path::Path, rc::Rc};

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .css_classes([class])
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .build();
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
        |l| l.select_region(0, -1),
    );
    label
}
fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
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
}
impl Panes {
    fn show(&self, widget: gtk::Widget) {
        if let Some(old) = self.workspace.first_child() {
            self.workspace.remove(&old);
        }
        self.workspace.append(&widget);
    }
    fn open(self: &Rc<Self>, file: gio::File) {
        let id = self.request.get() + 1;
        self.request.set(id);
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
                        fields.insert(0, ("Type".into(), v.name.clone()));
                        (v.load)(&path)
                    });
                Ok::<_, String>((fields, doc))
            })
            .await
            .unwrap_or_else(|_| Err("Viewer stopped unexpectedly".into()));
            let Some(ui) = weak.upgrade().filter(|ui| ui.request.get() == id) else {
                return;
            };
            let (mut fields, doc) = result.unwrap_or_else(|e| (vec![], Err(e)));
            let widget = match doc {
                Ok(doc) => {
                    fields.extend(doc.details);
                    preview(doc.preview, &file, &ui)
                }
                Err(e) => message(&e, "error"),
            };
            ui.show(widget);
            for (key, value) in fields {
                let group = gtk::Box::new(gtk::Orientation::Vertical, 4);
                group.append(&label(&key.to_uppercase(), "category"));
                group.append(&label(&value, if key == "Path" { "path" } else { "muted" }));
                ui.sidebar.append(&group);
            }
        });
    }
}
fn picture(texture: &gdk::Texture) -> gtk::Picture {
    gtk::Picture::builder()
        .paintable(texture)
        .can_shrink(true)
        .content_fit(gtk::ContentFit::Contain)
        .vexpand(true)
        .build()
}
fn preview(content: Preview, file: &gio::File, ui: &Rc<Panes>) -> gtk::Widget {
    match content {
        Preview::Image(image) => picture(&image).upcast(),
        Preview::Markup(document) => {
            let article = label("", "article");
            article.set_markup(&document.markup);
            article.set_max_width_chars(84);
            let page = article_frames::page(&article, document.code_blocks, document.tables);
            page.set_halign(gtk::Align::Center);
            page.set_valign(gtk::Align::Start);
            let pane = scroll(&page);
            let base = file.uri();
            let ui = Rc::downgrade(ui);
            let viewport = pane.downgrade();
            article.connect_activate_link(move |label, href| {
                if let Some(fragment) = href.strip_prefix('#') {
                    let id = glib::Uri::unescape_string(fragment, None);
                    if let Some(index) =
                        id.and_then(|id| document.anchors.get(id.as_str()).copied())
                        && let Some(viewport) = viewport.upgrade()
                    {
                        let rect = label.layout().index_to_pos(index as i32);
                        viewport.vadjustment().set_value(
                            (label.layout_offsets().1 + rect.y() / gtk::pango::SCALE) as f64,
                        );
                    }
                } else if let Ok(uri) =
                    glib::Uri::resolve_relative(Some(&base), href, glib::UriFlags::PARSE_RELAXED)
                {
                    if uri.starts_with("https://")
                        || uri.starts_with("http://")
                        || uri.starts_with("mailto:")
                    {
                        return glib::Propagation::Proceed;
                    }
                    let file = gio::File::for_uri(&uri);
                    if let Some(ui) = ui.upgrade()
                        && file.path().is_some_and(|p| ui.registry.find(&p).is_some())
                    {
                        ui.open(file);
                    }
                }
                glib::Propagation::Stop
            });
            pane.upcast()
        }
        Preview::Pages { first, count, load } => {
            let pane = gtk::Box::new(gtk::Orientation::Vertical, 8);
            let pic = picture(&first);
            pane.append(&pic);
            let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            bar.set_halign(gtk::Align::Center);
            let page = gtk::SpinButton::with_range(1., count.max(2) as f64, 1.);
            text_menu::attach(
                &page,
                |p| {
                    let (start, end) = p.selection_bounds()?;
                    Some(p.chars(start, end).to_string())
                },
                |p| p.select_region(0, -1),
            );
            page.set_sensitive(count > 1);
            let status = label(&format!("/ {count}"), "muted");
            bar.append(&label("Page", "category"));
            bar.append(&page);
            bar.append(&status);
            pane.append(&bar);
            page.connect_value_changed(move |spin| {
                let n = spin.value() as u32;
                let (spin, pic, status, load) =
                    (spin.clone(), pic.clone(), status.clone(), load.clone());
                spin.set_sensitive(false);
                status.set_text("Loading…");
                glib::spawn_future_local(async move {
                    match gio::spawn_blocking(move || load(n)).await {
                        Ok(Ok(tex)) => {
                            pic.set_paintable(Some(&tex));
                            status.set_text(&format!("/ {count}"));
                        }
                        res => {
                            pic.set_paintable(gdk::Paintable::NONE);
                            status.set_text(
                                &res.ok()
                                    .and_then(Result::err)
                                    .unwrap_or_else(|| "Page rendering failed".into()),
                            );
                        }
                    }
                    spin.set_sensitive(true);
                });
            });
            pane.upcast()
        }
    }
}

pub fn window(app: &gtk::Application, registry: Rc<Registry>, initial: Option<gio::File>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Niri Tonic Viewer")
        .default_width(1120)
        .default_height(720)
        .width_request(420)
        .height_request(300)
        .decorated(false)
        .build();
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label("Niri Tonic Viewer", "path");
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
    let ui = Rc::new(Panes {
        workspace,
        sidebar,
        title,
        registry,
        request: Cell::new(0),
    });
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
                Err(e) => panes.show(message(&e.to_string(), "error")),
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

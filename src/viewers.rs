use crate::config::External;
use gtk::{gdk, glib};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

#[path = "../plugins/images/mod.rs"]
mod images;
pub use images::svg::Svg;
#[path = "../plugins/markdown/mod.rs"]
pub mod markdown;
#[path = "../plugins/pdf/mod.rs"]
pub mod pdf;

pub type Details = Vec<(String, String)>;
pub type Result<T> = std::result::Result<T, String>;
pub type PageLoader = Arc<dyn Fn(u32) -> Result<gdk::Texture> + Send + Sync>;
pub enum Preview {
    Image(gdk::Texture),
    Vector { svg: Arc<Svg>, first: gdk::Texture },
    Markup(Box<markdown::Article>),
    Pages(crate::pages::Pages),
}
pub struct Document {
    pub preview: Preview,
    pub details: Details,
}

type Loader = dyn Fn(&Path) -> Result<Document> + Send + Sync;
pub struct Viewer {
    pub name: String,
    pub load: Box<Loader>,
}
pub struct Registry(BTreeMap<String, Arc<Viewer>>);
impl Registry {
    pub fn new(external: Vec<External>) -> Result<Self> {
        let mut registry = Self(BTreeMap::new());
        registry.add("PDF".into(), ["pdf"], pdf::open)?;
        registry.add("Markdown".into(), ["md", "markdown"], markdown::open)?;
        images::register(&mut registry)?;
        for ext in external {
            if !ext.executable.is_absolute()
                || ext.suffixes.is_empty()
                || ext.name.trim().is_empty()
            {
                return Err(
                    "Extensions require a name, suffixes and an absolute executable path".into(),
                );
            }
            registry.add(ext.name, &ext.suffixes, move |p| {
                external_open(&ext.executable, p)
            })?;
        }
        Ok(registry)
    }
    fn add<S: AsRef<str>>(
        &mut self,
        name: String,
        suffixes: impl IntoIterator<Item = S>,
        load: impl Fn(&Path) -> Result<Document> + Send + Sync + 'static,
    ) -> Result<()> {
        let viewer = Arc::new(Viewer {
            name,
            load: Box::new(load),
        });
        for suffix in suffixes {
            let key = suffix.as_ref().to_ascii_lowercase();
            if key.is_empty()
                || !key.bytes().all(|c| c.is_ascii_alphanumeric())
                || self.0.insert(key.clone(), viewer.clone()).is_some()
            {
                return Err(format!("Invalid or duplicate suffix: {key}"));
            }
        }
        Ok(())
    }
    pub fn find(&self, path: &Path) -> Option<Arc<Viewer>> {
        self.0
            .get(&path.extension()?.to_str()?.to_ascii_lowercase())
            .cloned()
    }
    pub fn suffixes(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

pub(crate) fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let out = cmd.output().map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{program}: {} ({})",
            String::from_utf8_lossy(&out.stderr).trim(),
            out.status
        ));
    }
    Ok(out.stdout)
}
fn external_open(executable: &PathBuf, path: &Path) -> Result<Document> {
    let data = output(Command::new(executable).arg(path))?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Response {
            markdown: String,
            #[serde(default)]
            details: Details,
        }
        let response: Response = serde_json::from_slice(&data)
            .map_err(|e| format!("Expected a PNG or a Markdown JSON response: {e}"))?;
        return Ok(Document {
            preview: Preview::Markup(Box::new(markdown::render(&response.markdown))),
            details: response.details,
        });
    }
    let texture =
        gdk::Texture::from_bytes(&glib::Bytes::from_owned(data)).map_err(|e| e.to_string())?;
    Ok(Document {
        preview: Preview::Image(texture),
        details: vec![],
    })
}

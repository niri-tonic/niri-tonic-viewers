use super::{Document, Preview, Result};
use gtk::{gdk, prelude::*};
use std::path::Path;

pub fn open(path: &Path) -> Result<Document> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Invalid PNG signature".into());
    }
    let image =
        gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(data)).map_err(|e| e.to_string())?;
    Ok(Document {
        details: vec![(
            "Dimensions".into(),
            format!("{} × {} px", image.width(), image.height()),
        )],
        preview: Preview::Image(image),
    })
}

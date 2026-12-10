use super::{Document, Preview, Result, output};
use gtk::{gdk, glib};
use std::{path::Path, process::Command, sync::Arc};

pub fn open(path: &Path) -> Result<Document> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let bytes = output(Command::new("pdfinfo").env("LC_ALL", "C").arg(&path))?;
    let info = String::from_utf8_lossy(&bytes);
    let fields = info
        .lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(k, v)| (k, v.trim()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let count = fields
        .get("Pages")
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| *n > 0)
        .ok_or("Missing PDF page count")?;
    let details = ["Pages", "Title", "Author", "Page size", "PDF version"]
        .into_iter()
        .filter_map(|key| Some((key.into(), fields.get(key)?.to_string())))
        .collect();
    let load = Arc::new(move |page: u32| {
        let n = page.to_string();
        let data = output(
            Command::new("pdftocairo")
                .args([
                    "-png",
                    "-singlefile",
                    "-scale-to",
                    "1800",
                    "-f",
                    &n,
                    "-l",
                    &n,
                ])
                .arg(&path)
                .arg("-"),
        )?;
        gdk::Texture::from_bytes(&glib::Bytes::from_owned(data)).map_err(|e| e.to_string())
    });
    Ok(Document {
        preview: Preview::Pages {
            first: load(1)?,
            count,
            load,
        },
        details,
    })
}

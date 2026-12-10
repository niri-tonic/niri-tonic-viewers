use super::{Document, Preview, Result, output};
use crate::pages::{PageText, Pages, Word};
use gtk::{gdk, glib};
use std::{path::Path, process::Command, sync::Arc};

pub fn open(path: &Path) -> Result<Document> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let bytes = output(
        Command::new("pdfinfo")
            .env("LC_ALL", "C")
            .args(["-f", "1", "-l", "2147483647"])
            .arg(&path),
    )?;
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
    let mut sizes = vec![(0., 0.); count as usize];
    let mut rotations = vec![0; sizes.len()];
    let mut first_size = None;
    for (key, value) in &fields {
        let mut parts = key.split_whitespace();
        if parts.next() != Some("Page") {
            continue;
        }
        let Some(i) = parts
            .next()
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1))
            .filter(|n| *n < sizes.len())
        else {
            continue;
        };
        match parts.next() {
            Some("size") => {
                let mut dims = value.split_whitespace();
                if let (Some(w), Some("x"), Some(h)) = (dims.next(), dims.next(), dims.next()) {
                    sizes[i] = (
                        w.parse::<f64>().unwrap_or_default(),
                        h.parse::<f64>().unwrap_or_default(),
                    );
                    if i == 0 {
                        first_size = Some(value.to_string());
                    }
                }
            }
            Some("rot") => rotations[i] = value.parse::<i32>().unwrap_or_default(),
            _ => {}
        }
    }
    for ((w, h), rot) in sizes.iter_mut().zip(rotations) {
        if !w.is_finite() || !h.is_finite() || *w <= 0. || *h <= 0. {
            return Err("Invalid PDF page size".into());
        }
        if rot.rem_euclid(180) == 90 {
            std::mem::swap(w, h);
        }
    }
    let mut details: super::Details = ["Pages", "Title", "Author", "PDF version"]
        .into_iter()
        .filter_map(|key| Some((key.into(), fields.get(key)?.to_string())))
        .collect();
    if let Some(size) = first_size {
        details.push(("Page size".into(), size));
    }
    let text_path = path.clone();
    let restricted = fields
        .get("Encrypted")
        .is_some_and(|s| s.contains("copy:no"));
    let load = Arc::new(move |page: u32| {
        let n = page.to_string();
        let data = output(
            Command::new("pdftocairo")
                .args([
                    "-png",
                    "-singlefile",
                    "-cropbox",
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
        preview: Preview::Pages(Pages {
            first: load(1)?,
            load,
            sizes,
            index: Box::new(move || {
                if restricted {
                    return Err("Text copying is restricted for this PDF".into());
                }
                let bytes = output(
                    Command::new("pdftotext")
                        .env("LC_ALL", "C")
                        .args(["-cropbox", "-r", "72", "-enc", "UTF-8", "-tsv"])
                        .arg(text_path)
                        .arg("-"),
                )?;
                parse_text(&bytes, count as usize)
            }),
        }),
        details,
    })
}

fn parse_text(bytes: &[u8], count: usize) -> Result<Vec<PageText>> {
    let tsv = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let mut pages = Vec::<PageText>::new();
    let mut line_start = true;
    for line in tsv.lines().skip(1) {
        let fields: Vec<_> = line.splitn(12, '\t').collect();
        if fields.len() != 12 {
            return Err("Invalid PDF text layout".into());
        }
        match fields[0] {
            "1" => {
                pages.push(PageText::default());
                line_start = true;
            }
            "4" => line_start = true,
            "5" => {
                let page = pages.last_mut().ok_or("Missing page in PDF text layout")?;
                let mut bounds = [0.; 4];
                for (v, s) in bounds.iter_mut().zip(&fields[6..10]) {
                    *v = s
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite())
                        .ok_or("Invalid PDF text position")?;
                }
                if fields[11].is_empty() {
                    continue;
                }
                if !page.text.is_empty() {
                    page.text.push(if line_start { '\n' } else { ' ' });
                }
                let start = page.text.len();
                page.text.push_str(fields[11]);
                page.words.push(Word {
                    bytes: start..page.text.len(),
                    bounds,
                });
                line_start = false;
            }
            _ => {}
        }
    }
    if pages.len() != count {
        return Err("Incomplete PDF text layout".into());
    }
    Ok(pages)
}

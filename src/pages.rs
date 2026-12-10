//! Page sizes and text boxes use the same top-left origin, in display-oriented points.
use crate::viewers::{PageLoader, Result};
use gtk::gdk;
use std::ops::Range;

pub struct Pages {
    pub first: gdk::Texture,
    pub sizes: Vec<(f64, f64)>,
    /// One-based page number. Only the displayed page is rasterized.
    pub load: PageLoader,
    pub index: Box<dyn FnOnce() -> Result<Vec<PageText>> + Send>,
}

#[derive(Default)]
pub struct PageText {
    pub text: String,
    pub words: Vec<Word>,
}
pub struct Word {
    pub bytes: Range<usize>,
    pub bounds: [f64; 4], // x, y, width, height
}

impl PageText {
    pub fn hit(&self, x: f64, y: f64, nearest: bool) -> Option<usize> {
        let mut best = None;
        for (i, w) in self.words.iter().enumerate() {
            let [left, top, width, height] = w.bounds;
            let dx = (left - x).max(x - left - width).max(0.);
            let dy = (top - y).max(y - top - height).max(0.);
            if dx == 0. && dy == 0. {
                return Some(i);
            }
            let distance = dx * dx + dy * dy;
            if nearest && best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, i));
            }
        }
        best.map(|(_, i)| i)
    }

    pub fn word_span(&self, a: usize, b: usize) -> Range<usize> {
        self.words[a.min(b)].bytes.start..self.words[a.max(b)].bytes.end
    }
}

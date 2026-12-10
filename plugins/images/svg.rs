use crate::viewers::{Document, Preview, Result};
use gtk::{gdk, glib, prelude::*};
use resvg::{tiny_skia, usvg};
use std::{io::Read, sync::Arc};

pub struct Svg(usvg::Tree);

impl Svg {
    pub fn dimensions(&self) -> (f64, f64) {
        let s = self.0.size();
        (s.width().into(), s.height().into())
    }

    /// Keep a full-page backing texture bounded, even for an extreme viewBox.
    pub fn raster_size(width: f64, height: f64) -> (u32, u32) {
        let factor = (8192. / width.max(height))
            .min((16_777_216. / (width * height)).sqrt())
            .min(1.);
        (
            (width * factor).round().max(1.) as u32,
            (height * factor).round().max(1.) as u32,
        )
    }

    pub fn render(&self, width: u32, height: u32) -> Result<gdk::Texture> {
        let (w, h) = Self::raster_size(width.into(), height.into());
        let mut pixels = tiny_skia::Pixmap::new(w, h).ok_or("Invalid SVG render size")?;
        let size = self.0.size();
        let transform =
            tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
        resvg::render(&self.0, transform, &mut pixels.as_mut());
        Ok(gdk::MemoryTexture::new(
            w as i32,
            h as i32,
            gdk::MemoryFormat::R8g8b8a8Premultiplied,
            &glib::Bytes::from_owned(pixels.take()),
            w as usize * 4,
        )
        .upcast())
    }
}

pub(super) fn open(input: impl Read, compressed: bool) -> Result<Document> {
    const MAX_XML: u64 = 32 * 1024 * 1024;
    let source: Box<dyn Read + '_> = if compressed {
        Box::new(flate2::read::GzDecoder::new(input))
    } else {
        Box::new(input)
    };
    let mut xml = String::new();
    source
        .take(MAX_XML + 1)
        .read_to_string(&mut xml)
        .map_err(|e| format!("Invalid SVG: {e}"))?;
    if xml.len() as u64 > MAX_XML {
        return Err("SVG exceeds the 32 MiB XML limit".into());
    }
    let fonts = usvg::FontdbResolver::system();
    let resolvers = usvg::Resolvers {
        font: &fonts,
        image_href: usvg::ImageHrefResolver {
            // Standalone previews may contain embedded images, but don't open
            // arbitrary external files referenced by an SVG.
            resolve_string: Box::new(|_, _, _| None),
            ..Default::default()
        },
    };
    let tree = usvg::Tree::from_str(&xml, &usvg::Options::default(), &resolvers)
        .map_err(|e| format!("Invalid SVG: {e}"))?;
    let svg = Arc::new(Svg(tree));
    let (w, h) = svg.dimensions();
    let factor = (1024. / w.max(h)).min(1.);
    let first = svg.render(
        (w * factor).round().max(1.) as u32,
        (h * factor).round().max(1.) as u32,
    )?;
    Ok(Document {
        details: vec![
            (
                "Type".into(),
                if compressed { "SVGZ" } else { "SVG" }.into(),
            ),
            ("Dimensions".into(), format!("{w} × {h} px")),
        ],
        preview: Preview::Vector { svg, first },
    })
}

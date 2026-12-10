use super::{Document, Preview, Registry, Result, output};
use gtk::{gdk, glib, prelude::*};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Seek},
    path::Path,
    process::Command,
};

const RASTERS: &[(&str, &[&str], ImageFormat)] = &[
    ("PNG", &["png", "pgg"], ImageFormat::Png),
    ("JPEG", &["jpg", "jpeg", "jpe"], ImageFormat::Jpeg),
    ("GIF", &["gif"], ImageFormat::Gif),
    ("TIFF", &["tif", "tiff"], ImageFormat::Tiff),
    ("BMP", &["bmp", "bpm"], ImageFormat::Bmp),
    ("WebP", &["webp"], ImageFormat::WebP),
    (
        "Netpbm",
        &["pnm", "ppm", "pgm", "pbm", "pam"],
        ImageFormat::Pnm,
    ),
];

pub(super) fn register(registry: &mut Registry) -> Result<()> {
    for &(name, suffixes, _) in RASTERS {
        registry.add(name.into(), suffixes, open_image)?;
    }
    for (name, suffixes) in [
        ("SVG", &["svg", "svgz"][..]),
        ("AVIF", &["avif"]),
        ("HEIF", &["heif", "hif"]),
        ("HEIC", &["heic"]),
    ] {
        registry.add(name.into(), suffixes, open_image)?;
    }
    registry.add(
        "Camera RAW".into(),
        [
            "raw", "dng", "cr2", "cr3", "crw", "nef", "nrw", "arw", "sr2", "srf", "raf", "rw2",
            "rwl", "orf", "pef", "srw",
        ],
        raw,
    )
}

fn open_image(path: &Path) -> Result<Document> {
    let mut input = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let prefix = input.fill_buf().map_err(|e| e.to_string())?;
    if prefix.len() >= 12 && &prefix[4..8] == b"ftyp" {
        return heif(input);
    }
    let compressed = prefix.starts_with(b"\x1f\x8b");
    if compressed
        || prefix
            .strip_prefix(b"\xef\xbb\xbf")
            .unwrap_or(prefix)
            .trim_ascii_start()
            .starts_with(b"<")
    {
        return svg::open(input, compressed);
    }
    let reader = ImageReader::new(input)
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let &(name, _, format) = RASTERS
        .iter()
        .find(|(_, _, f)| Some(*f) == reader.format())
        .ok_or("Unrecognized or unsupported image format")?;
    let texture = if format == ImageFormat::Png {
        let mut bytes = Vec::new();
        reader
            .into_inner()
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        png(bytes)?
    } else {
        raster(reader).map_err(|e| format!("{name}: {e}"))?
    };
    let mut doc = document(texture);
    doc.details.push(("Type".into(), name.into()));
    Ok(doc)
}

fn heif(mut reader: BufReader<File>) -> Result<Document> {
    let info = heifer::read_info_reader(&mut reader)
        .map_err(|e| format!("Invalid HEIF container: {e}"))?;
    if !info.has_primary_image {
        return Err("No primary still image in the HEIF container".into());
    }
    let name = match info.kind {
        heifer::FileKind::Avif => "AVIF",
        heifer::FileKind::Heic => "HEIC",
        _ if &info.item_type.0 == b"av01" => "AVIF",
        _ => "HEIF",
    };
    reader.rewind().map_err(|e| e.to_string())?;
    let options = heifer::Options::new()
        .with_max_pixels(128 * 1024 * 1024)
        .with_fallback_to_coded_color(true);
    let img =
        heifer::decode_reader_srgb_rgba8(reader, &options).map_err(|e| format!("{name}: {e}"))?;
    let mut doc = document(
        gdk::MemoryTexture::new(
            img.width as i32,
            img.height as i32,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from_owned(img.data),
            img.width as usize * 4,
        )
        .upcast(),
    );
    doc.details.push(("Type".into(), name.into()));
    Ok(doc)
}

fn document(image: gdk::Texture) -> Document {
    Document {
        details: vec![(
            "Dimensions".into(),
            format!("{} × {} px", image.width(), image.height()),
        )],
        preview: Preview::Image(image),
    }
}

fn png(bytes: Vec<u8>) -> Result<gdk::Texture> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Invalid PNG signature".into());
    }
    gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).map_err(|e| e.to_string())
}

fn raster(reader: ImageReader<BufReader<File>>) -> image::ImageResult<gdk::Texture> {
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 {
        return Err(image::ImageError::Parameter(
            image::error::ParameterError::from_kind(
                image::error::ParameterErrorKind::DimensionMismatch,
            ),
        ));
    }
    let mut limits = Limits::default();
    limits.reserve(
        decoder
            .total_bytes()
            .max((u64::from(w) * u64::from(h)).saturating_mul(4)),
    )?;
    let orientation = decoder.orientation()?;
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(gdk::MemoryTexture::new(
        w as i32,
        h as i32,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(rgba.into_raw()),
        w as usize * 4,
    )
    .upcast())
}

fn raw(path: &Path) -> Result<Document> {
    // Pass the file as stdin, not an ImageMagick filename expression. Force
    // the camera RAW coder; the suffix alone does not identify a RAW layout.
    let input = File::open(path).map_err(|e| e.to_string())?;
    let bytes = output(Command::new("magick").stdin(input).args([
        "DNG:-[0]",
        "-auto-orient",
        "-colorspace",
        "sRGB",
        "PNG32:-",
    ]))
    .map_err(|e| format!("Cannot decode camera RAW (requires ImageMagick 7 with LibRaw): {e}"))?;
    png(bytes).map(document)
}
pub(crate) mod svg;

use gtk::{pango, prelude::*};
use niri_tonic_viewers::{
    config::External,
    viewers::{Preview, Registry, markdown},
};
use std::path::Path;

#[test]
fn configured_executable_returns_preview_and_details() {
    let registry = Registry::new(vec![External {
        name: "Example".into(),
        suffixes: vec!["json".into()],
        executable: "/bin/cat".into(),
    }])
    .unwrap();
    let path = Path::new("tests/fixtures/example.json");
    let doc = (registry.find(path).unwrap().load)(path).unwrap();
    assert_eq!(doc.details, [("Source".into(), "External".into())]);
    assert!(matches!(doc.preview, Preview::Markup(ref m) if m.markup.contains("<b>Preview</b>")));
}

#[test]
fn registry_handles_case_unknown_formats_and_conflicts() {
    let registry = Registry::new(vec![]).unwrap();
    assert_eq!(registry.find(Path::new("x.Md")).unwrap().name, "Markdown");
    assert!(registry.find(Path::new("pdf.txt")).is_none());
    assert!(
        Registry::new(vec![External {
            name: "Other".into(),
            suffixes: vec!["PDF".into()],
            executable: "/bin/false".into()
        }])
        .is_err()
    );
}

#[test]
fn markdown_is_valid_markup_and_preserves_literal_content() {
    let markup = markdown::render("# Titre\n\n1. **gras** et `x < y`\n2. <script>texte</script>");
    let (_, plain, _) = pango::parse_markup(&markup.markup, '\0').unwrap();
    assert!(markup.markup.contains("xx-large"));
    assert!(plain.contains("2.  <script>texte</script>"));
    assert!(plain.contains("x < y"));
}

#[test]
fn markdown_code_uses_language_grammars_without_changing_source() {
    for (lang, code) in [
        ("bash", "for x in a b; do echo \"$x\"; done"),
        ("go", "func main() { fmt.Println(\"<Nord>\") }"),
        ("rust", "fn main() { let n = 42; }"),
    ] {
        let doc = markdown::render(&format!("```{lang}\n{code}\n```"));
        let colors: std::collections::BTreeSet<_> = doc
            .markup
            .split("foreground=\"")
            .skip(1)
            .map(|s| s.split('"').next().unwrap())
            .collect();
        assert!(colors.len() >= 3, "{lang}: {colors:?}");
        let (_, plain, _) = pango::parse_markup(&doc.markup, '\0').unwrap();
        assert_eq!(plain.trim_end(), code);
    }
    let doc = markdown::render("```unknown-format\n<x>&\n```");
    assert!(!doc.markup.contains("foreground="));
    assert!(doc.markup.contains("&lt;x&gt;&amp;"));
}

#[test]
fn inline_badges_follow_rendered_utf8_text_in_prose_and_cells() {
    let doc = markdown::render(
        "Été : `x<&` et $a+b$.\n\n| Valeur |\n| --- |\n| café `α` et $β$ |\n\nAprès : `z`",
    );
    let (_, plain, _) = pango::parse_markup(&doc.markup, '\0').unwrap();
    assert_eq!(
        doc.inline_code
            .iter()
            .map(|r| &plain[r.clone()])
            .collect::<Vec<_>>(),
        ["x<&", "a+b", "z"]
    );
    let cell = &doc.tables[0].rows[1][0];
    let (_, text, _) = pango::parse_markup(&doc.markup[cell.markup.clone()], '\0').unwrap();
    assert_eq!(text, "café α et β");
    assert_eq!(
        cell.inline_code
            .iter()
            .map(|r| &text[r.clone()])
            .collect::<Vec<_>>(),
        ["α", "β"]
    );
}

#[test]
fn rendered_selections_resolve_to_original_markdown_offsets() {
    let input = "\u{feff}# Répété\r\n\r\n**été** ou [été](https://example.org)\r\n\r\n| Avant | Après |\r\n| --- | --- |\r\n| `été` | 東京 |\r\n\r\nFin.";
    let doc = markdown::render(input);
    assert_eq!(doc.source, input);
    // Positions refer to rendered text, not markup tags or the first similarly named occurrence.
    let plain = doc
        .markup
        .replace(
            "<a href=\"https://example.org\" title=\"https://example.org\">",
            "",
        )
        .replace("</a>", "");
    let (_, shown, _) = pango::parse_markup(&plain, '\0').unwrap();
    for (n, expected) in ["**été**", "[été](https://example.org)", "`été`"]
        .iter()
        .enumerate()
    {
        let pos = shown
            .match_indices("été")
            .filter(|(i, _)| *i > shown.find("Répété").unwrap() + "Répété".len())
            .nth(n)
            .unwrap()
            .0;
        assert_eq!(
            &doc.source[doc.source_map.slice(pos..pos + "été".len()).unwrap()],
            *expected
        );
        assert_eq!(
            &doc.source[doc
                .source_map
                .slice(pos + "é".len()..pos + "ét".len())
                .unwrap()],
            "t"
        );
    }
    let start = shown.find("Avant").unwrap() + 1;
    let end = shown.find("Fin.").unwrap() + 2;
    assert_eq!(
        &doc.source[doc.source_map.slice(start..end).unwrap()],
        "vant | Après |\r\n| --- | --- |\r\n| `été` | 東京 |\r\n\r\nFi"
    );
}

#[test]
fn markdown_extensions_preserve_links_and_anchor_destinations() {
    let doc = markdown::render(include_str!("../docs/markdown.md"));
    for id in ["code", "notes", "tableau", "fn-nord"] {
        assert!(doc.anchors.contains_key(id));
        assert!(doc.markup.contains(&format!("href=\"#{id}\"")));
    }
    for text in [
        "☑",
        "☐",
        "TIP",
        "<sub>indice</sub>",
        "<sup>exposant</sup>",
        "href=\"../README.md\"",
    ] {
        assert!(doc.markup.contains(text), "{text}");
    }
    assert_eq!(
        doc.block_edges.iter().map(|e| e.action).collect::<Vec<_>>(),
        {
            use markdown::BlockAction::*;
            [
                OpenAlert("TIP"),
                CloseAlert,
                OpenAlert("QUOTE"),
                CloseAlert,
                Rule,
            ]
        }
    );
    assert!(!doc.markup.contains("│"));
}

#[test]
fn png_is_decoded_with_its_dimensions() {
    let path = Path::new("tests/fixtures/pixel.png");
    let viewer = Registry::new(vec![]).unwrap().find(path).unwrap();
    let doc = (viewer.load)(path).unwrap();
    assert!(doc.details.iter().any(|(_, v)| v == "2 × 1 px"));
    assert!((viewer.load)(Path::new("tests/fixtures/pages.pdf")).is_err());
}

#[test]
fn jpeg_with_png_suffix_uses_its_contents_and_orientation() {
    let path = Path::new("tests/fixtures/images/jpeg-as-png.png");
    let reader = Registry::new(vec![]).unwrap().find(path).unwrap();
    let doc = (reader.load)(path).unwrap();
    assert!(doc.details.contains(&("Type".into(), "JPEG".into())));
    assert!(
        doc.details
            .contains(&("Dimensions".into(), "40 × 80 px".into()))
    );
}

#[test]
fn raster_formats_decode_and_report_oriented_dimensions() {
    let registry = Registry::new(vec![]).unwrap();
    for (name, kind, w, h) in [
        ("rotated.JPG", "JPEG", 40, 80),
        ("bitmap.bmp", "BMP", 3, 2),
        ("frames.gif", "GIF", 3, 2),
        ("pages.tif", "TIFF", 3, 2),
        ("pixels.webp", "WebP", 3, 2),
        ("pixels.ppm", "Netpbm", 3, 2),
    ] {
        let path = Path::new("tests/fixtures/images").join(name);
        let reader = registry.find(&path).unwrap();
        assert_eq!(reader.name, kind);
        let doc = (reader.load)(&path).unwrap();
        assert!(
            doc.details
                .iter()
                .any(|(_, v)| v == &format!("{w} × {h} px"))
        );
        let Preview::Image(texture) = doc.preview else {
            panic!("{name} did not return an image");
        };
        assert_eq!((texture.width(), texture.height()), (w, h));
        if kind != "JPEG" {
            let mut downloader = gtk::gdk::TextureDownloader::new(&texture);
            downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
            assert_eq!(
                &downloader.download_bytes().0[..4],
                &[255, 0, 0, 255],
                "{name}: first image"
            );
        }
    }
    for (name, kind) in [
        ("image.PGG", "PNG"),
        ("image.BPM", "BMP"),
        ("image.JPEG", "JPEG"),
        ("image.TIFF", "TIFF"),
        ("image.NEF", "Camera RAW"),
    ] {
        assert_eq!(registry.find(Path::new(name)).unwrap().name, kind);
    }
}

#[test]
#[ignore = "requires ImageMagick 7 with LibRaw"]
fn develops_a_camera_raw() {
    let p = Path::new("tests/fixtures/images/sensor.dng");
    let reader = Registry::new(vec![]).unwrap().find(p).unwrap();
    let doc = (reader.load)(p).unwrap();
    assert!(doc.details.iter().any(|(_, v)| v == "64 × 64 px"));
    assert!((reader.load)(Path::new("tests/fixtures/example.json")).is_err());
}

#[test]
fn primary_heif_images_are_detected_and_decoded() {
    let registry = Registry::new(vec![]).unwrap();
    for (name, kind) in [
        ("primary.avif", "AVIF"),
        ("primary.heic", "HEIC"),
        ("primary.heif", "HEIF"),
    ] {
        let path = Path::new("tests/fixtures/images").join(name);
        assert_eq!(registry.find(&path).unwrap().name, kind);
        // All raster suffixes route by signature, even if a photo was renamed.
        let doc = (registry.find(Path::new("photo.PNG")).unwrap().load)(&path).unwrap();
        assert!(doc.details.contains(&("Type".into(), kind.into())));
        let Preview::Image(image) = doc.preview else {
            panic!("Expected decoded image");
        };
        assert_eq!((image.width(), image.height()), (32, 24));
        let mut d = gtk::gdk::TextureDownloader::new(&image);
        d.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
        let bytes = d.download_bytes().0;
        assert!(
            bytes[0] > 180 && bytes[1] < 80 && bytes[2] < 80 && bytes[3] == 255,
            "{name}: {:?}",
            &bytes[..4]
        );
    }
}

#[test]
fn vector_images_render_at_requested_size_with_transparency() {
    let registry = Registry::new(vec![]).unwrap();
    for (name, kind) in [("mountains.svg", "SVG"), ("mountains.svgz", "SVGZ")] {
        let path = Path::new("tests/fixtures/images").join(name);
        let doc = (registry.find(&path).unwrap().load)(&path).unwrap();
        assert!(doc.details.contains(&("Type".into(), kind.into())));
        let Preview::Vector { svg, first } = doc.preview else {
            panic!("Expected vector image");
        };
        assert_eq!(svg.dimensions(), (160., 96.));
        assert_eq!((first.width(), first.height()), (160, 96));
        let large = svg.render(640, 384).unwrap();
        assert_eq!((large.width(), large.height()), (640, 384));
        let mut d = gtk::gdk::TextureDownloader::new(&large);
        d.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
        let (bytes, stride) = d.download_bytes();
        assert_eq!(bytes[3], 0);
        let sun = 124 * stride + 452 * 4;
        assert_eq!(&bytes[sun..sun + 4], &[235, 203, 139, 255]);
    }
}

#[test]
fn pdf_loads_the_requested_page() {
    let path = Path::new("tests/fixtures/pages.pdf");
    let viewer = Registry::new(vec![]).unwrap().find(path).unwrap();
    let Preview::Pages(book) = (viewer.load)(path).unwrap().preview else {
        panic!("expected paginated document")
    };
    assert_eq!(book.sizes.len(), 2);
    assert!(book.first.width() > book.first.height());
    let second = (book.load)(2).unwrap();
    assert!(second.height() > second.width());
    assert!((book.index)().unwrap().iter().all(|p| p.words.is_empty()));
}

#[test]
fn pdf_text_positions_follow_crop_and_rotation() {
    let doc = niri_tonic_viewers::viewers::pdf::open(Path::new("tests/fixtures/text.pdf")).unwrap();
    assert!(!doc.details.iter().any(|(key, _)| key == "Title"));
    let Preview::Pages(book) = doc.preview else {
        panic!("expected PDF");
    };
    assert_eq!(book.sizes, [(320., 420.), (420., 320.)]);
    let pages = (book.index)().unwrap();
    assert_eq!(pages[0].text, "Nord first page");
    assert_eq!(pages[1].text, "Nord second page\nMore text here.");
    for (p, (width, height)) in pages.iter().zip(book.sizes) {
        let [x, y, w, h] = p.words[0].bounds;
        assert!(x + w <= width && y + h <= height);
        assert_eq!(p.hit(x + w / 2., y + h / 2., false), Some(0));
        assert_eq!(&p.text[p.word_span(2, 0)], p.text.lines().next().unwrap());
    }
}

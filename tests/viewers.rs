use gtk::{pango, prelude::*};
use niri_tonic_viewer::{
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
    assert!(matches!(doc.preview, Preview::Markup(ref m) if m.contains("<b>Preview</b>")));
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
    let (_, plain, _) = pango::parse_markup(&markup, '\0').unwrap();
    assert!(markup.contains("xx-large"));
    assert!(plain.contains("2.  <script>texte</script>"));
    assert!(plain.contains("x < y"));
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
fn pdf_loads_the_requested_page() {
    let path = Path::new("tests/fixtures/pages.pdf");
    let viewer = Registry::new(vec![]).unwrap().find(path).unwrap();
    let Preview::Pages { first, count, load } = (viewer.load)(path).unwrap().preview else {
        panic!("expected paginated document")
    };
    assert_eq!(count, 2);
    assert!(first.width() > first.height());
    let second = load(2).unwrap();
    assert!(second.height() > second.width());
}

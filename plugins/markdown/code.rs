use gtk::glib::markup_escape_text;
use std::sync::LazyLock;
use syntect::{
    easy::HighlightLines, highlighting::Theme, parsing::SyntaxSet, util::LinesWithEndings,
};
use two_face::theme::EmbeddedThemeName;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
static NORD: LazyLock<Theme> =
    LazyLock::new(|| two_face::theme::extra()[EmbeddedThemeName::Nord].clone());

pub(super) fn highlight(source: &str, info: &str) -> String {
    let token = info
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let token = match token.as_str() {
        "bash" | "shell" | "shellscript" => "sh",
        "golang" => "go",
        "rust" => "rs",
        other => other,
    };
    let plain = || markup_escape_text(source).to_string();
    if token.is_empty() {
        return plain();
    }
    let Some(syntax) = SYNTAXES.find_syntax_by_token(token) else {
        return plain();
    };
    let mut highlighter = HighlightLines::new(syntax, &NORD);
    let mut markup = String::new();
    for line in LinesWithEndings::from(source) {
        let Ok(spans) = highlighter.highlight_line(line, &SYNTAXES) else {
            return plain();
        };
        for (style, text) in spans {
            let c = style.foreground;
            markup.push_str(&format!(
                "<span foreground=\"#{:02x}{:02x}{:02x}\">{}</span>",
                c.r,
                c.g,
                c.b,
                markup_escape_text(text)
            ));
        }
    }
    markup
}

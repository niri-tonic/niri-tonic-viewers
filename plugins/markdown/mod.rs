use super::{Document, Preview, Result};
use gtk::glib::markup_escape_text;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::path::Path;

pub fn open(path: &Path) -> Result<Document> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("Cannot read UTF-8 Markdown: {e}"))?;
    Ok(Document {
        details: vec![
            ("Encoding".into(), "UTF-8".into()),
            ("Lines".into(), text.lines().count().to_string()),
        ],
        preview: Preview::Markup(render(text.trim_start_matches('\u{feff}'))),
    })
}

pub fn render(text: &str) -> String {
    let mut out = String::new();
    let mut lists = Vec::new();
    for event in Parser::new_ext(
        text,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    ) {
        match event {
            Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => {
                out.push_str(&markup_escape_text(&s))
            }
            Event::Code(s) => out.push_str(&format!("<tt>{}</tt>", markup_escape_text(&s))),
            Event::SoftBreak => out.push(' '),
            Event::HardBreak => out.push('\n'),
            Event::Rule => out.push_str("────────────\n\n"),
            Event::TaskListMarker(done) => out.push_str(if done { "☑ " } else { "☐ " }),
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => out.push_str(&format!(
                    "<span size=\"{}\" weight=\"bold\">",
                    match level as u8 {
                        1 => "xx-large",
                        2 => "x-large",
                        _ => "large",
                    }
                )),
                Tag::Strong => out.push_str("<b>"),
                Tag::Emphasis => out.push_str("<i>"),
                Tag::Link { .. } => out.push_str("<u>"),
                Tag::Strikethrough => out.push_str("<s>"),
                Tag::BlockQuote(_) => out.push_str("│  <i>"),
                Tag::CodeBlock(_) => out.push_str("<tt>"),
                Tag::List(n) => {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    lists.push(n);
                }
                Tag::Item => {
                    out.push_str(&"    ".repeat(lists.len().saturating_sub(1)));
                    if let Some(Some(n)) = lists.last_mut() {
                        out.push_str(&format!("{n}.  "));
                        *n = n.saturating_add(1);
                    } else {
                        out.push_str("•  ");
                    }
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => out.push_str("\n\n"),
                TagEnd::Heading(_) => out.push_str("</span>\n\n"),
                TagEnd::Strong => out.push_str("</b>"),
                TagEnd::Emphasis => out.push_str("</i>"),
                TagEnd::Link => out.push_str("</u>"),
                TagEnd::Strikethrough => out.push_str("</s>"),
                TagEnd::BlockQuote(_) => out.push_str("</i>\n"),
                TagEnd::CodeBlock => out.push_str("</tt>\n"),
                TagEnd::List(_) => {
                    lists.pop();
                    out.push('\n');
                }
                TagEnd::Item if !out.ends_with('\n') => out.push('\n'),
                _ => {}
            },
            _ => {}
        }
    }
    out.trim_end().to_owned()
}

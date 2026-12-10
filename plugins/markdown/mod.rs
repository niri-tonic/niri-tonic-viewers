mod code;
mod source;
pub use source::SourceMap;
mod table;
pub use table::Table;
/// Logical pixels between the visible edges of adjacent Markdown blocks.
pub const BLOCK_GAP: i32 = 12;
pub const LIST_ITEM_GAP: i32 = 6;
pub const CODE_INSET: i32 = 6;
const CODE_FONT: &str = "Geist Mono,monospace";

use super::{Document, Preview, Result};
use gtk::glib::markup_escape_text as esc;
use pulldown_cmark::{
    BlockQuoteKind, CodeBlockKind, Event, LinkType, MetadataBlockKind, Options, Parser, Tag, TagEnd,
};
use std::{collections::HashMap, ops::Range, path::Path};
use unicode_segmentation::UnicodeSegmentation;

pub struct Article {
    pub source: String,
    pub source_map: SourceMap,
    pub markup: String,
    /// UTF-8 byte positions, as used by the GTK label's Pango layout.
    pub anchors: HashMap<String, usize>,
    pub code_blocks: Vec<Range<usize>>,
    pub inline_code: Vec<Range<usize>>,
    pub link_hints: Vec<LinkHint>,
    pub tables: Vec<Table>,
    pub block_edges: Vec<BlockEdge>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockAction {
    OpenAlert(&'static str),
    CloseAlert,
    Rule,
}

pub struct BlockEdge {
    pub markup: usize,
    pub plain: usize,
    pub action: BlockAction,
}

#[derive(Clone)]
pub struct LinkHint {
    pub range: Range<usize>,
    pub text: String,
}

#[derive(Default)]
struct Run {
    source_map: SourceMap,
    markup: String,
    plain: String,
    code_blocks: Vec<Range<usize>>,
    inline_code: Vec<Range<usize>>,
    link_hints: Vec<LinkHint>,
    tables: Vec<Table>,
    block_edges: Vec<BlockEdge>,
    pending_breaks: u8,
}
impl Run {
    fn separate(&mut self, breaks: u8) {
        self.pending_breaks = self.pending_breaks.max(breaks);
    }

    fn flush_separator(&mut self, next_is_code: bool, between_items: bool) {
        let breaks = std::mem::take(&mut self.pending_breaks);
        if breaks == 0
            || self.plain.is_empty()
            || self
                .block_edges
                .last()
                .is_some_and(|e| e.plain == self.plain.len())
            || self
                .tables
                .last()
                .is_some_and(|t| t.plain.end == self.plain.len())
        {
            return;
        }
        let after_code = self
            .code_blocks
            .last()
            .is_some_and(|b| b.end == self.plain.len());
        if !self.plain.ends_with('\n') {
            self.text("\n");
        }
        if breaks == 2 || between_items {
            let gap = if between_items {
                LIST_ITEM_GAP
            } else {
                BLOCK_GAP
            } + CODE_INSET * (i32::from(after_code) + i32::from(next_is_code));
            self.formatted(
                &format!(
                    "<span line_height=\"{}\">\n</span>",
                    gap * gtk::pango::SCALE
                ),
                "\n",
            );
        }
    }

    fn text(&mut self, s: &str) {
        self.markup.push_str(&esc(s));
        self.plain.push_str(s);
    }
    fn formatted(&mut self, markup: &str, plain: &str) {
        self.markup.push_str(markup);
        self.plain.push_str(plain);
    }

    fn block_edge(&mut self, action: BlockAction, outer_quotes: &[&str]) {
        // Each GTK text widget needs balanced markup on both sides of the card.
        for _ in outer_quotes {
            self.markup.push_str("</span>");
        }
        self.block_edges.push(BlockEdge {
            markup: self.markup.len(),
            plain: self.plain.len(),
            action,
        });
        for color in outer_quotes {
            self.markup
                .push_str(&format!("<span foreground=\"{color}\">"));
        }
    }

    fn marker(&mut self, text: &str, color: &str) {
        self.formatted(
            &format!(
                "<span foreground=\"{color}\" weight=\"semibold\" line_height=\"1.3\">{text}</span>"
            ),
            text,
        );
    }
}

pub fn open(path: &Path) -> Result<Document> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("Cannot read UTF-8 Markdown: {e}"))?;
    Ok(from_text(&text))
}

fn from_text(source: &str) -> Document {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    Document {
        details: vec![
            ("Encoding".into(), "UTF-8".into()),
            ("Lines".into(), text.lines().count().to_string()),
            ("Words".into(), text.unicode_words().count().to_string()),
            (
                "Characters".into(),
                text.graphemes(true).count().to_string(),
            ),
            (
                "Estimated tokens".into(),
                format!(
                    "{} (o200k_base)",
                    tiktoken_rs::o200k_base_singleton().count_ordinary(text)
                ),
            ),
        ],
        preview: Preview::Markup(Box::new(render(source))),
    }
}

pub fn render(text: &str) -> Article {
    // OLD_FOOTNOTES includes the modern FOOTNOTES bit; remove only the legacy bit.
    let options = Options::all() - (Options::ENABLE_OLD_FOOTNOTES - Options::ENABLE_FOOTNOTES);
    let mut anchors = HashMap::new();
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let offset = text.len() - body.len();
    let mut events = Parser::new_ext(body, options)
        .into_offset_iter()
        .map(|(e, r)| (e, r.start + offset..r.end + offset));
    let run = render_events(&mut events, &mut anchors, text);
    Article {
        source: text.to_owned(),
        source_map: run.source_map,
        markup: run.markup,
        anchors,
        code_blocks: run.code_blocks,
        inline_code: run.inline_code,
        link_hints: run.link_hints,
        tables: run.tables,
        block_edges: run.block_edges,
    }
}

fn render_events<'a>(
    events: &mut dyn Iterator<Item = (Event<'a>, Range<usize>)>,
    anchors: &mut HashMap<String, usize>,
    original: &str,
) -> Run {
    let mut out = Run::default();
    let mut lists = Vec::new();
    let mut pending_bullet = None;
    let mut previous_item_ended = false;
    let mut links = Vec::new();
    let mut heading = None;
    let mut quotes = Vec::new();
    let mut nodes = Vec::new();
    while let Some((event, src)) = events.next() {
        if matches!(
            event,
            Event::Rule | Event::Start(Tag::Table(_) | Tag::BlockQuote(_))
        ) {
            // The GTK box supplies the gap around native block widgets.
            out.pending_breaks = 0;
        } else if !matches!(event, Event::End(_)) {
            if matches!(event, Event::Start(Tag::List(_))) {
                out.separate(1);
            }
            out.flush_separator(
                matches!(event, Event::Start(Tag::CodeBlock(_))),
                previous_item_ended && matches!(event, Event::Start(Tag::Item)),
            );
        }
        previous_item_ended = matches!(event, Event::End(TagEnd::Item));
        if !matches!(event, Event::Start(Tag::Paragraph))
            && let Some((bullet, marker_range)) = pending_bullet.take()
            && !matches!(event, Event::TaskListMarker(_))
        {
            out.source_map
                .leaf(out.plain.len(), bullet, original, marker_range);
            out.marker(bullet, "#88c0d0");
        }
        let before = out.plain.len();
        let leaf = !matches!(event, Event::Start(_) | Event::End(_));
        if matches!(event, Event::Start(_))
            && !matches!(event, Event::Start(Tag::CodeBlock(_) | Tag::Table(_)))
        {
            nodes.push(before);
        }
        if matches!(event, Event::End(_))
            && let Some(start) = nodes.pop()
        {
            out.source_map.node(start..before, src.clone());
        }
        match event {
            Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => out.text(&s),
            Event::Code(s) | Event::InlineMath(s) => {
                let start = out.plain.len();
                out.formatted(
                    &format!(
                        "<span font_family=\"{CODE_FONT}\" size=\"96%\" line_height=\"1.25\" foreground=\"#ebcb8b\">{}</span>",
                        esc(&s)
                    ),
                    &s,
                );
                out.inline_code.push(start..out.plain.len());
            }
            Event::DisplayMath(s) => {
                out.markup
                    .push_str(&format!("<span font_family=\"{CODE_FONT}\">"));
                out.text(&s);
                out.markup.push_str("</span>");
                out.separate(2);
            }
            Event::FootnoteReference(id) => {
                let text = format!("[{id}]");
                if links.is_empty() {
                    out.formatted(
                        &format!("<sup><a href=\"#fn-{}\">{}</a></sup>", esc(&id), esc(&text)),
                        &text,
                    );
                } else {
                    out.formatted(&format!("<sup>{}</sup>", esc(&text)), &text);
                }
            }
            Event::SoftBreak => out.text(" "),
            Event::HardBreak => out.text("\n"),
            Event::Rule => out.block_edge(BlockAction::Rule, &quotes),
            Event::TaskListMarker(done) => {
                if done {
                    out.marker("☑  ", "#a3be8c");
                } else {
                    out.marker("☐  ", "#81a1c1");
                }
            }
            Event::Start(tag) => match tag {
                Tag::CodeBlock(kind) => {
                    let mut source = String::new();
                    let mut lines = Vec::new();
                    for (e, range) in &mut *events {
                        match e {
                            Event::Text(s) => {
                                let start = source.len();
                                source.push_str(&s);
                                lines.push((start..source.len(), range));
                            }
                            Event::End(TagEnd::CodeBlock) => break,
                            _ => {}
                        }
                    }
                    let lang = match kind {
                        CodeBlockKind::Fenced(ref info) => info.as_ref(),
                        CodeBlockKind::Indented => "",
                    };
                    let start = out.plain.len();
                    let body = source.strip_suffix('\n').unwrap_or(&source);
                    for (line, range) in lines {
                        if line.start < body.len() {
                            out.source_map.leaf(
                                before + line.start,
                                &body[line.start..line.end.min(body.len())],
                                original,
                                range,
                            );
                        }
                    }
                    out.code_blocks.push(start..start + body.len());
                    out.markup
                        .push_str(&format!("<span font_family=\"{CODE_FONT}\" size=\"96%\">"));
                    out.formatted(&code::highlight(body, lang), body);
                    out.source_map.node(before..out.plain.len(), src.clone());
                    out.markup.push_str("</span>");
                    out.separate(2);
                }
                Tag::Table(alignments) => {
                    // Each prose section around a widget must be valid GTK markup.
                    for _ in &quotes {
                        out.markup.push_str("</span>");
                    }
                    table::render(&mut out, alignments, events, original);
                    out.source_map
                        .node(before..out.plain.trim_end_matches('\n').len(), src.clone());
                    for color in &quotes {
                        out.markup
                            .push_str(&format!("<span foreground=\"{color}\">"));
                    }
                }
                Tag::Heading { level, id, .. } => {
                    heading = Some((id, out.plain.len()));
                    let (size, color) = [
                        ("xx-large", "#88c0d0"),
                        ("x-large", "#81a1c1"),
                        ("large", "#8fbcbb"),
                        ("large", "#b48ead"),
                        ("medium", "#a3be8c"),
                        ("medium", "#d8dee9"),
                    ][level as usize - 1];
                    out.markup.push_str(&format!(
                        "<span font_family=\"Geist Pixel Square,Geist Pixel,Geist,sans-serif\" size=\"{size}\" foreground=\"{color}\" weight=\"bold\">"
                    ));
                }
                Tag::Strong => out.markup.push_str("<b>"),
                Tag::Emphasis => out.markup.push_str("<i>"),
                Tag::Superscript => out.markup.push_str("<sup>"),
                Tag::Subscript => out.markup.push_str("<sub>"),
                Tag::Strikethrough => out.markup.push_str("<s>"),
                Tag::Link {
                    dest_url,
                    title,
                    link_type,
                    ..
                }
                | Tag::Image {
                    dest_url,
                    title,
                    link_type,
                    ..
                } => {
                    let url = if link_type == LinkType::Email {
                        format!("mailto:{dest_url}")
                    } else {
                        dest_url.into_string()
                    };
                    let active = links.is_empty() && !url.is_empty();
                    if active {
                        out.markup.push_str(&format!(
                            "<a href=\"{}\" title=\"{}\">",
                            esc(&url),
                            esc(if title.is_empty() { &url } else { &title })
                        ));
                    }
                    let hint = if title.is_empty() {
                        url.clone()
                    } else {
                        title.into_string()
                    };
                    links.push((active, out.plain.len(), url, hint));
                }
                Tag::BlockQuote(kind) => {
                    let (name, color) = match kind {
                        None => ("QUOTE", "#81a1c1"),
                        Some(BlockQuoteKind::Note) => ("NOTE", "#81a1c1"),
                        Some(BlockQuoteKind::Tip) => ("TIP", "#a3be8c"),
                        Some(BlockQuoteKind::Important) => ("IMPORTANT", "#b48ead"),
                        Some(BlockQuoteKind::Warning) => ("WARNING", "#ebcb8b"),
                        Some(BlockQuoteKind::Caution) => ("CAUTION", "#bf616a"),
                    };
                    out.block_edge(BlockAction::OpenAlert(name), &quotes);
                    out.markup.push_str("<span foreground=\"#eceff4\">");
                    quotes.push("#eceff4");
                    if kind.is_some() {
                        out.formatted(&format!("<span foreground=\"{color}\" weight=\"bold\" letter_spacing=\"1536\">{name}</span>"),name);
                        out.text("\n");
                    }
                }
                Tag::List(n) => lists.push(n),
                Tag::Item => {
                    let item = &original[src.clone()];
                    let prefix = item.find(char::is_whitespace).unwrap_or(item.len());
                    let marker_range = src.start..src.start + prefix;
                    out.text(&"    ".repeat(lists.len().saturating_sub(1)));
                    if let Some(Some(n)) = lists.last_mut() {
                        let marker = format!("{n}.  ");
                        out.source_map
                            .leaf(out.plain.len(), &marker, original, marker_range);
                        out.marker(&marker, "#81a1c1");
                        *n = n.saturating_add(1);
                    } else {
                        pending_bullet =
                            Some((["•  ", "◦  ", "▪  "][(lists.len() - 1) % 3], marker_range));
                    }
                }
                Tag::FootnoteDefinition(id) => {
                    anchors.insert(format!("fn-{id}"), out.plain.len());
                    out.text(&format!("[{id}]  "));
                }
                Tag::DefinitionListTitle => out.markup.push_str("<b>"),
                Tag::DefinitionListDefinition => out.text("    "),
                Tag::MetadataBlock(kind) => {
                    out.markup.push_str(&format!(
                        "<span font_family=\"{CODE_FONT}\" foreground=\"#8fbcbb\">"
                    ));
                    out.text(match kind {
                        MetadataBlockKind::YamlStyle => "---\n",
                        MetadataBlockKind::PlusesStyle => "+++\n",
                    });
                }
                Tag::Paragraph
                | Tag::HtmlBlock
                | Tag::DefinitionList
                | Tag::TableHead
                | Tag::TableRow
                | Tag::TableCell => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph | TagEnd::DefinitionList | TagEnd::HtmlBlock => out.separate(2),
                TagEnd::Heading(_) => {
                    if let Some((id, start)) = heading.take() {
                        let name = id.map(|s| s.into_string()).unwrap_or_else(|| {
                            out.plain[start..]
                                .to_lowercase()
                                .chars()
                                .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-'))
                                .collect::<String>()
                                .replace(' ', "-")
                        });
                        let mut key = name.clone();
                        for n in 1.. {
                            if !anchors.contains_key(&key) {
                                break;
                            }
                            key = format!("{name}-{n}");
                        }
                        anchors.insert(key, start);
                    }
                    out.markup.push_str("</span>");
                    out.separate(2);
                }
                TagEnd::Strong => out.markup.push_str("</b>"),
                TagEnd::Emphasis => out.markup.push_str("</i>"),
                TagEnd::Superscript => out.markup.push_str("</sup>"),
                TagEnd::Subscript => out.markup.push_str("</sub>"),
                TagEnd::Strikethrough => out.markup.push_str("</s>"),
                TagEnd::Link | TagEnd::Image => {
                    if let Some((active, start, url, hint)) = links.pop() {
                        if start == out.plain.len() {
                            out.text(&url);
                        }
                        if active {
                            out.link_hints.push(LinkHint {
                                range: start..out.plain.len(),
                                text: hint,
                            });
                            out.markup.push_str("</a>");
                        }
                    }
                }
                TagEnd::BlockQuote(_) => {
                    quotes.pop();
                    out.markup.push_str("</span>");
                    out.block_edge(BlockAction::CloseAlert, &quotes);
                    out.separate(2);
                }
                TagEnd::List(_) => {
                    lists.pop();
                    out.separate(if lists.is_empty() { 2 } else { 1 });
                }
                TagEnd::Item | TagEnd::FootnoteDefinition | TagEnd::DefinitionListDefinition => {
                    out.separate(1);
                }
                TagEnd::DefinitionListTitle => {
                    out.markup.push_str("</b>");
                    out.separate(1);
                }
                TagEnd::MetadataBlock(kind) => {
                    out.text(match kind {
                        MetadataBlockKind::YamlStyle => "---",
                        MetadataBlockKind::PlusesStyle => "+++",
                    });
                    out.markup.push_str("</span>");
                    out.separate(2);
                }
                TagEnd::Table
                | TagEnd::TableHead
                | TagEnd::TableCell
                | TagEnd::TableRow
                | TagEnd::CodeBlock => {}
            },
        }
        if leaf {
            out.source_map
                .leaf(before, &out.plain[before..], original, src);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_tokens_from_source_including_markdown_delimiters() {
        for (text, expected) in [("", "0"), ("\u{feff}# Hello world", "3")] {
            let details: HashMap<_, _> = from_text(text).details.into_iter().collect();
            assert_eq!(
                details["Estimated tokens"],
                format!("{expected} (o200k_base)")
            );
        }
    }

    #[test]
    fn counts_source_words_and_graphemes_not_bytes() {
        let details: HashMap<_, _> = from_text("\u{feff}# Cafe\u{301} noir 👩‍💻\r\n")
            .details
            .into_iter()
            .collect();
        assert_eq!(details["Words"], "2");
        assert_eq!(details["Characters"], "14");
        assert_eq!(details["Lines"], "1");
    }
}

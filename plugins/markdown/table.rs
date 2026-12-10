use super::{Run, render_events};
use pulldown_cmark::{Alignment, Event, Tag, TagEnd};
use unicode_width::UnicodeWidthStr;

pub(super) fn render<'a>(
    out: &mut Run,
    alignments: &[Alignment],
    events: &mut dyn Iterator<Item = Event<'a>>,
) {
    let mut rows = Vec::<Vec<Run>>::new();
    let mut widths = vec![0; alignments.len()];
    while let Some(e) = events.next() {
        match e {
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => {
                let cell = render_events(
                    &mut (&mut *events).take_while(|e| *e != Event::End(TagEnd::TableCell)),
                    &mut Default::default(),
                );
                if let Some(row) = rows.last_mut()
                    && let Some(width) = widths.get_mut(row.len())
                {
                    *width = (*width).max(cell.plain.width().min(60));
                    row.push(cell);
                }
            }
            Event::End(TagEnd::Table) => break,
            _ => {}
        }
    }
    let mut ranges = Vec::with_capacity(rows.len());
    out.markup
        .push_str("<span font_family=\"monospace\" line_height=\"1.6\">");
    for (i, row) in rows.into_iter().enumerate() {
        let start = out.plain.len();
        if i == 0 {
            out.markup
                .push_str("<span foreground=\"#88c0d0\" weight=\"bold\">");
        }
        for (j, cell) in row.into_iter().enumerate() {
            if j > 0 {
                out.text("    ");
            }
            let pad = widths[j].saturating_sub(cell.plain.width());
            let left = match alignments[j] {
                Alignment::Center => pad / 2,
                Alignment::Right => pad,
                _ => 0,
            };
            out.text(&" ".repeat(left));
            out.formatted(&cell.markup, &cell.plain);
            if j + 1 < widths.len() {
                out.text(&" ".repeat(pad - left));
            }
        }
        if i == 0 {
            out.markup.push_str("</span>");
        }
        out.text("\n");
        ranges.push(start..out.plain.len());
    }
    out.tables.push(ranges);
    out.markup.push_str("</span>");
    out.text("\n");
}

use super::{Run, render_events};
use pulldown_cmark::{Alignment, Event, Tag, TagEnd};
use std::ops::Range;

pub struct Cell {
    pub plain_start: usize,
    pub markup: Range<usize>,
    pub inline_code: Vec<Range<usize>>,
    pub link_hints: Vec<super::LinkHint>,
}

pub struct Table {
    pub columns: Vec<Alignment>,
    /// Cell ranges in the article markup. Text remains available as TSV for copying.
    pub rows: Vec<Vec<Cell>>,
    pub markup: Range<usize>,
    pub plain: Range<usize>,
}

pub(super) fn render<'a>(
    out: &mut Run,
    columns: Vec<Alignment>,
    events: &mut dyn Iterator<Item = (Event<'a>, Range<usize>)>,
    source: &str,
) {
    let markup = out.markup.len();
    let plain = out.plain.len();
    let mut rows = Vec::<Vec<Cell>>::new();
    let mut row_start = plain;
    while let Some((event, range)) = events.next() {
        match event {
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                row_start = out.plain.len();
                rows.push(Vec::new());
            }
            Event::Start(Tag::TableCell) => {
                let cell = render_events(
                    &mut (&mut *events).take_while(|(e, _)| *e != Event::End(TagEnd::TableCell)),
                    &mut Default::default(),
                    source,
                );
                if let Some(row) = rows.last_mut() {
                    if !row.is_empty() {
                        out.text("\t");
                    }
                    let start = out.markup.len();
                    let plain_start = out.plain.len();
                    out.source_map.append(cell.source_map, plain_start);
                    out.formatted(&cell.markup, &cell.plain);
                    row.push(Cell {
                        plain_start,
                        markup: start..out.markup.len(),
                        inline_code: cell.inline_code,
                        link_hints: cell.link_hints,
                    });
                }
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                out.source_map.node(row_start..out.plain.len(), range);
                out.text("\n");
            }
            Event::End(TagEnd::Table) => break,
            _ => {}
        }
    }
    out.tables.push(Table {
        columns,
        rows,
        markup: markup..out.markup.len(),
        plain: plain..out.plain.len(),
    });
}

use super::{Run, render_events};
use pulldown_cmark::{Alignment, Event, Tag, TagEnd};
use std::ops::Range;

pub struct Cell {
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
    events: &mut dyn Iterator<Item = Event<'a>>,
) {
    let markup = out.markup.len();
    let plain = out.plain.len();
    let mut rows = Vec::<Vec<Cell>>::new();
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => {
                let cell = render_events(
                    &mut (&mut *events).take_while(|e| *e != Event::End(TagEnd::TableCell)),
                    &mut Default::default(),
                );
                if let Some(row) = rows.last_mut() {
                    if !row.is_empty() {
                        out.text("\t");
                    }
                    let start = out.markup.len();
                    out.formatted(&cell.markup, &cell.plain);
                    row.push(Cell {
                        markup: start..out.markup.len(),
                        inline_code: cell.inline_code,
                        link_hints: cell.link_hints,
                    });
                }
            }
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => out.text("\n"),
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

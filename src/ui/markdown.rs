use super::{Panes, article_frames, scroll, selectable_label as label};
use crate::viewers::markdown::{Article, BLOCK_GAP, BlockAction, Table};
use gtk::{gio, glib, graphene, prelude::*};
use pulldown_cmark::Alignment;
use std::{collections::HashMap, rc::Rc};

pub(super) fn page(doc: Article, file: &gio::File, ui: &Rc<Panes>) -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, BLOCK_GAP);
    page.set_margin_top(BLOCK_GAP);
    page.set_margin_bottom(BLOCK_GAP);
    page.set_valign(gtk::Align::Start);
    let pane = scroll(&page);
    let mut labels = Vec::new();
    let mut offsets = Vec::new();
    let mut targets = HashMap::new();
    let (mut markup_start, mut plain_start) = (0, 0);
    enum Boundary<'a> {
        Table(&'a Table),
        Block(BlockAction),
        End,
    }
    let mut breaks: Vec<_> = doc
        .tables
        .iter()
        .map(|t| (t.markup.start, t.plain.start, Boundary::Table(t)))
        .collect();
    breaks.extend(
        doc.block_edges
            .iter()
            .map(|e| (e.markup, e.plain, Boundary::Block(e.action))),
    );
    // Close the preceding card before consuming a table at the same offset.
    breaks.sort_by_key(|b| (b.0, matches!(b.2, Boundary::Table(_))));
    breaks.push((doc.markup.len(), usize::MAX, Boundary::End));
    let mut containers = vec![page.clone()];
    for (markup_end, plain_end, boundary) in breaks {
        let parent = containers.last().unwrap();
        let markup = doc.markup[markup_start..markup_end].trim_end();
        if !markup.is_empty() {
            let prose = label("", "article");
            let quote = parent.has_css_class("quote");
            if containers.len() > 1 && !quote {
                prose.set_xalign(0.5);
                prose.set_justify(gtk::Justification::Center);
            }
            prose.set_markup(markup);
            prose.set_max_width_chars(84);
            let blocks = doc
                .code_blocks
                .iter()
                .filter(|b| b.start >= plain_start && b.end <= plain_end)
                .map(|b| b.start - plain_start..b.end - plain_start)
                .collect();
            for (id, index) in &doc.anchors {
                if (plain_start..plain_end).contains(index) {
                    targets.insert(id.clone(), (prose.downgrade(), index - plain_start));
                }
            }
            let section = article_frames::page(&prose, blocks);
            let inline = doc
                .inline_code
                .iter()
                .filter(|r| r.start >= plain_start && r.end <= plain_end)
                .map(|r| r.start - plain_start..r.end - plain_start)
                .collect();
            article_frames::add_inline(&section, &prose, inline);
            let hints = doc
                .link_hints
                .iter()
                .filter(|h| h.range.start >= plain_start && h.range.end <= plain_end)
                .cloned()
                .map(|mut h| {
                    h.range = h.range.start - plain_start..h.range.end - plain_start;
                    h
                })
                .collect();
            super::link_hint::attach(&prose, hints);
            parent.append(&section);
            labels.push(prose);
            offsets.push(plain_start);
        }
        (markup_start, plain_start) = (markup_end, plain_end);
        match boundary {
            Boundary::Table(table) => {
                parent.append(&grid(table, &doc.markup, &mut labels, &mut offsets));
                (markup_start, plain_start) = (table.markup.end, table.plain.end);
            }
            Boundary::Block(BlockAction::Rule) => {
                let rule = gtk::Separator::new(gtk::Orientation::Horizontal);
                rule.add_css_class("markdown-rule");
                parent.append(&rule);
            }
            Boundary::Block(BlockAction::OpenAlert(name)) => {
                let card = gtk::Box::new(gtk::Orientation::Vertical, BLOCK_GAP);
                card.add_css_class("markdown-alert");
                card.add_css_class(&name.to_ascii_lowercase());
                parent.append(&card);
                containers.push(card);
            }
            Boundary::Block(BlockAction::CloseAlert) => {
                containers.pop();
            }
            Boundary::End => {}
        }
    }

    let targets = Rc::new(targets);
    for label in &labels {
        let (targets, page, viewport, ui, base) = (
            targets.clone(),
            page.downgrade(),
            pane.downgrade(),
            Rc::downgrade(ui),
            file.uri(),
        );
        label.connect_activate_link(move |_, href| {
            if let Some(fragment) = href.strip_prefix('#') {
                if let Some(id) = glib::Uri::unescape_string(fragment, None)
                    && let Some((weak, index)) = targets.get(id.as_str())
                    && let (Some(prose), Some(page), Some(viewport)) =
                        (weak.upgrade(), page.upgrade(), viewport.upgrade())
                    && let Some(origin) = prose.compute_point(&page, &graphene::Point::zero())
                {
                    let rect = prose.layout().index_to_pos(*index as i32);
                    viewport.vadjustment().set_value(
                        f64::from(origin.y())
                            + f64::from(prose.layout_offsets().1 + rect.y() / gtk::pango::SCALE),
                    );
                }
            } else if let Ok(uri) =
                glib::Uri::resolve_relative(Some(&base), href, glib::UriFlags::PARSE_RELAXED)
            {
                if uri.starts_with("https://")
                    || uri.starts_with("http://")
                    || uri.starts_with("mailto:")
                {
                    return glib::Propagation::Proceed;
                }
                let file = gio::File::for_uri(&uri);
                if let Some(ui) = ui.upgrade()
                    && file.path().is_some_and(|p| ui.registry.find(&p).is_some())
                {
                    ui.open(file);
                }
            }
            glib::Propagation::Stop
        });
    }
    super::document::view(pane, labels, offsets, doc.source, doc.source_map, ui)
}

fn grid(
    table: &Table,
    markup: &str,
    labels: &mut Vec<gtk::Label>,
    offsets: &mut Vec<usize>,
) -> gtk::Box {
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .hexpand(true)
        .build();
    for (i, row) in table.rows.iter().enumerate() {
        let bg = gtk::Box::builder()
            .css_classes(["markdown-table-row"])
            .can_target(false)
            .build();
        if i == 0 {
            bg.add_css_class("header");
        } else if i % 2 == 0 {
            bg.add_css_class("alternate");
        }
        if i + 1 == table.rows.len() {
            bg.add_css_class("last");
        }
        grid.attach(&bg, 0, i as i32, table.columns.len() as i32, 1);
        for (j, alignment) in table.columns.iter().enumerate() {
            let cell = label("", "markdown-cell");
            // Keep the label's own padding even when another cell wraps.
            cell.set_valign(gtk::Align::Center);
            let content = row.get(j);
            if let Some(content) = content {
                cell.set_markup(&markup[content.markup.clone()]);
                super::link_hint::attach(&cell, content.link_hints.clone());
            }
            if i == 0 {
                cell.add_css_class("heading");
            }
            let (x, justify) = match alignment {
                Alignment::Left => (0., gtk::Justification::Left),
                Alignment::Right => (1., gtk::Justification::Right),
                Alignment::Center | Alignment::None => (0.5, gtk::Justification::Center),
            };
            cell.set_xalign(x);
            cell.set_justify(justify);
            cell.set_max_width_chars(24);
            cell.set_width_request(64);
            if let Some(content) = content.filter(|c| !c.inline_code.is_empty()) {
                let overlay = gtk::Overlay::new();
                overlay.set_child(Some(&cell));
                article_frames::add_inline(&overlay, &cell, content.inline_code.clone());
                grid.attach(&overlay, j as i32, i as i32, 1, 1);
            } else {
                grid.attach(&cell, j as i32, i as i32, 1, 1);
            }
            labels.push(cell);
            offsets.push(content.map_or(table.plain.end, |c| c.plain_start));
        }
    }
    // Very wide tables scroll locally, without widening the preview or inspector.
    super::table_layout::wrap(&grid)
}

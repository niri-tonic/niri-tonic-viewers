use gtk::{gdk, graphene, pango, prelude::*};
use std::{collections::HashMap, ops::Range};

/// Keep the entire document selectable. Place decorative frames behind the
/// label using its wrapped text layout, rather than splitting it into widgets.
pub(super) fn page(
    article: &gtk::Label,
    blocks: Vec<Range<usize>>,
    tables: Vec<Vec<Range<usize>>>,
) -> gtk::Overlay {
    let page = gtk::Overlay::new();
    page.set_child(Some(article));
    let mut frames = HashMap::new();
    let mut add_frame = |range, classes: &[&str], is_row| {
        let frame = gtk::Box::builder()
            .can_target(false)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        for class in classes {
            frame.add_css_class(class);
        }
        page.add_overlay(&frame);
        frame.insert_before(&page, Some(article));
        frames.insert(frame.upcast::<gtk::Widget>(), (range, is_row));
    };
    for block in blocks {
        add_frame(block, &["markdown-code-frame"], false);
    }
    for rows in tables {
        let count = rows.len();
        for (i, row) in rows.into_iter().enumerate() {
            let mut classes = vec!["markdown-table-row"];
            if i == 0 {
                classes.push("header");
            } else if i % 2 == 0 {
                classes.push("alternate");
            }
            if i + 1 == count {
                classes.push("last");
            }
            add_frame(row, &classes, true);
        }
    }
    let article = article.clone();
    page.connect_get_child_position(move |page, child| {
        let (block, is_row) = frames.get(child)?;
        let layout = article.layout();
        let top = layout.index_to_pos(block.start as i32);
        let last = layout.index_to_pos(block.end as i32);
        let (_, y) = article.layout_offsets();
        let origin = article.compute_point(page, &graphene::Point::zero())?;
        let scale = pango::SCALE;
        let y = origin.y().round() as i32 + y + top.y() / scale;
        if *is_row {
            // End at exactly the next row's top, including any wrapped lines.
            let height = last.y() / scale - top.y() / scale;
            return Some(gdk::Rectangle::new(
                6,
                y - 3,
                (page.width() - 12).max(1),
                height.max(1),
            ));
        }
        let height = (last.y() + last.height() - top.y() + scale - 1) / scale;
        Some(gdk::Rectangle::new(
            6,
            y - 6,
            (page.width() - 12).max(1),
            height + 12,
        ))
    });
    page
}

use crate::viewers::markdown::CODE_INSET;
use gtk::{gdk, graphene, pango, prelude::*};
use std::{collections::HashMap, ops::Range};

/// Keep the entire document selectable. Place decorative frames behind the
/// label using its wrapped text layout, rather than splitting it into widgets.
pub(super) fn page(article: &gtk::Label, blocks: Vec<Range<usize>>) -> gtk::Overlay {
    let page = gtk::Overlay::new();
    if blocks.first().is_some_and(|b| b.start == 0) {
        article.set_margin_top(CODE_INSET);
    }
    if blocks.last().is_some_and(|b| b.end == article.text().len()) {
        article.set_margin_bottom(CODE_INSET);
    }
    page.set_child(Some(article));
    let mut frames = HashMap::new();
    for block in blocks {
        let frame = gtk::Box::builder()
            .css_classes(["markdown-code-frame"])
            .can_target(false)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        page.add_overlay(&frame);
        frame.insert_before(&page, Some(article));
        frames.insert(frame.upcast::<gtk::Widget>(), block);
    }
    let article = article.clone();
    page.connect_get_child_position(move |page, child| {
        let block = frames.get(child)?;
        let layout = article.layout();
        let top = layout.index_to_pos(block.start as i32);
        let last = layout.index_to_pos(block.end as i32);
        let (_, y) = article.layout_offsets();
        let origin = article.compute_point(page, &graphene::Point::zero())?;
        let scale = pango::SCALE;
        let y = origin.y().round() as i32 + y + top.y() / scale;
        let height = (last.y() + last.height() - top.y() + scale - 1) / scale;
        Some(gdk::Rectangle::new(
            6,
            y - CODE_INSET,
            (page.width() - 12).max(1),
            height + 2 * CODE_INSET,
        ))
    });
    page
}

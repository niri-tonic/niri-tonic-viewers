use crate::viewers::markdown::CODE_INSET;
use gtk::{gdk, graphene, pango, prelude::*};
use std::{collections::HashMap, ops::Range};

/// Paint CSS badges behind the real text, using one rectangle per visual
/// fragment so wrapping, bidi, alignment and clipboard offsets stay intact.
pub(super) fn add_inline(parent: &gtk::Overlay, label: &gtk::Label, spans: Vec<Range<usize>>) {
    draw_spans(parent, label, spans, "markdown-inline-code", 4.);
}

/// Keep transient highlights separate from GtkLabel's parsed markup. With
/// linkless markup GTK can merge extra attributes into the markup's own list.
pub(super) fn highlight(label: &gtk::Label, class: &str, range: Option<Range<usize>>) {
    let Some(parent) = label.parent().and_downcast::<gtk::Overlay>() else {
        return;
    };
    draw_spans(&parent, label, range.into_iter().collect(), class, 0.);
}

#[allow(deprecated)] // GTK 4 style-context drawing into a Cairo drawing area.
fn draw_spans(
    parent: &gtk::Overlay,
    label: &gtk::Label,
    spans: Vec<Range<usize>>,
    class: &str,
    inset: f64,
) {
    let mut child = parent.first_child();
    let mut existing = None;
    while let Some(w) = child {
        child = w.next_sibling();
        if w.widget_name() == class {
            existing = w.downcast::<gtk::DrawingArea>().ok();
            break;
        }
    }
    if spans.is_empty() {
        if let Some(layer) = existing {
            parent.remove_overlay(&layer);
        }
        return;
    }
    let layer = existing.unwrap_or_else(|| {
        let layer = gtk::DrawingArea::builder()
            .name(class)
            .can_target(false)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        parent.add_overlay(&layer);
        layer.insert_before(parent, Some(label));
        layer
    });
    let style = gtk::Box::builder().css_classes([class]).build();
    let label = label.clone();
    layer.set_draw_func(move |area, cr, _, _| {
        let Some(origin) = label.compute_point(area, &graphene::Point::zero()) else {
            return;
        };
        let (ox, oy) = label.layout_offsets();
        let (ox, oy) = (
            f64::from(origin.x()) + f64::from(ox),
            f64::from(origin.y()) + f64::from(oy),
        );
        let scale = f64::from(pango::SCALE);
        let layout = label.layout();
        let mut it = layout.iter();
        let mut first = 0;
        let context = style.style_context();
        loop {
            let Some(line) = it.line_readonly() else {
                break;
            };
            let start = line.start_index() as usize;
            let end = start + line.length() as usize;
            while first < spans.len() && spans[first].end <= start {
                first += 1;
            }
            if first == spans.len() {
                break;
            }
            let (top, bottom) = it.line_yrange();
            for span in spans[first..].iter().take_while(|r| r.start < end) {
                for pair in line
                    .x_ranges(span.start.max(start) as i32, span.end.min(end) as i32)
                    .as_chunks::<2>()
                    .0
                {
                    let x = ox + f64::from(pair[0]) / scale - inset;
                    let y = oy + f64::from(top) / scale;
                    let w = f64::from(pair[1] - pair[0]) / scale + 2. * inset;
                    let h = f64::from(bottom - top) / scale;
                    gtk::render_background(&context, cr, x, y, w, h);
                    gtk::render_frame(&context, cr, x, y, w, h);
                }
            }
            if !it.next_line() {
                break;
            }
        }
    });
}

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

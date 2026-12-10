use std::ops::Range;

/// All offsets are UTF-8 bytes. Literal runs can be sliced; syntax surrounding
/// a node belongs to a selection only when the complete node is selected.
#[derive(Default)]
pub struct SourceMap(Vec<Span>);
struct Span {
    display: Range<usize>,
    source: Range<usize>,
    kind: Kind,
}
enum Kind {
    Literal,
    Replacement,
    Node,
}
impl SourceMap {
    pub fn slice(&self, range: Range<usize>) -> Option<Range<usize>> {
        if range.is_empty() {
            return None;
        }
        let mut result: Option<Range<usize>> = None;
        for span in &self.0 {
            let a = range.start.max(span.display.start);
            let b = range.end.min(span.display.end);
            if a >= b {
                continue;
            }
            let source = match span.kind {
                Kind::Node if range.start > span.display.start || range.end < span.display.end => {
                    continue;
                }
                Kind::Literal => {
                    span.source.start + (a - span.display.start)
                        ..span.source.start + (b - span.display.start)
                }
                _ => span.source.clone(),
            };
            if let Some(r) = &mut result {
                r.start = r.start.min(source.start);
                r.end = r.end.max(source.end);
            } else {
                result = Some(source);
            }
        }
        result
    }
    pub(super) fn node(&mut self, display: Range<usize>, source: Range<usize>) {
        if !display.is_empty() {
            self.0.push(Span {
                display,
                source,
                kind: Kind::Node,
            });
        }
    }
    pub(super) fn leaf(&mut self, at: usize, shown: &str, original: &str, source: Range<usize>) {
        if shown.is_empty() {
            return;
        }
        let display = at..at + shown.len();
        if let Some(offset) = original[source.clone()].find(shown) {
            let start = source.start + offset;
            self.0.push(Span {
                display: display.clone(),
                source: start..start + shown.len(),
                kind: Kind::Literal,
            });
            if offset != 0 || shown.len() != source.len() {
                self.node(display, source);
            }
        } else {
            self.0.push(Span {
                display,
                source,
                kind: Kind::Replacement,
            });
        }
    }
    pub(super) fn append(&mut self, other: Self, offset: usize) {
        self.0.extend(other.0.into_iter().map(|mut span| {
            span.display = span.display.start + offset..span.display.end + offset;
            span
        }));
    }
}

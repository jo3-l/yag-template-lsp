//! Iterative renderer and bounded flat-layout probe.

use super::{Doc, Fill, LastItem};
use crate::Indent;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Mode {
    Flat,
    Break,
}

/// Content this short is not worth a row of its own: it may extend past the
/// maximum width instead.
const TOLERATED_OVERFLOW: usize = 20;

static SPACE: Doc = Doc::SoftLine { flat: " " };
static ROW_BREAK: Doc = Doc::SoftLine { flat: "" };

/// Work left to do, in reverse order.
enum Task<'a> {
    Doc {
        indent: String,
        mode: Mode,
        doc: &'a Doc,
    },
    /// Place the item at `index` and then the items after it. `first_row` is the
    /// row where the fill started.
    FillItem {
        indent: String,
        fill: &'a Fill,
        index: usize,
        first_row: usize,
    },
}

/// Render a document at `width`, breaking each group that does not fit on the
/// rest of its line.
///
/// Unlike the standard algorithm, this ignores whatever follows the group on its
/// line. Otherwise, long prose after a short action would break the action.
pub(crate) fn render(doc: &Doc, width: usize) -> String {
    let mut output = Output {
        text: String::new(),
        column: 0,
        row: 0,
        row_is_empty: true,
    };
    let mut pending = vec![Task::Doc {
        indent: String::new(),
        mode: Mode::Break,
        doc,
    }];
    while let Some(task) = pending.pop() {
        let (indent, mode, doc) = match task {
            Task::Doc { indent, mode, doc } => (indent, mode, doc),
            Task::FillItem {
                indent,
                fill,
                index,
                first_row,
            } => {
                push_fill_item(&mut pending, &output, width, indent, fill, index, first_row);
                continue;
            }
        };
        match doc {
            Doc::Text(text) => output.push_text(text, &indent),
            Doc::Concat(parts) => pending.extend(parts.iter().rev().map(|doc| Task::Doc {
                indent: indent.clone(),
                mode,
                doc,
            })),
            Doc::Line => output.push_line(),
            Doc::SoftLine { flat } if mode == Mode::Flat => output.push_text(flat, &indent),
            // A broken call has already ended its row.
            Doc::SoftLine { .. } if output.row_is_empty => {}
            Doc::SoftLine { .. } => output.push_line(),
            Doc::ClosingPadding(_) if output.row_is_empty => {}
            Doc::ClosingPadding(padding) => output.push_text(padding, &indent),
            Doc::ForceBreak => {}
            Doc::Group(doc) => {
                let column = output.column(&indent);
                let mode = if mode == Mode::Flat || fits(doc, column, indent.chars().count(), width) {
                    Mode::Flat
                } else {
                    Mode::Break
                };
                pending.push(Task::Doc { indent, mode, doc });
            }
            Doc::Fill(fill) if mode == Mode::Flat => {
                for doc in fill.items.iter().rev().flat_map(|item| [item, &SPACE]) {
                    pending.push(Task::Doc {
                        indent: indent.clone(),
                        mode,
                        doc,
                    });
                }
            }
            Doc::Fill(fill) if needs_row_per_item(fill, &indent, width) => {
                push_row_per_item(&mut pending, indent, fill);
            }
            Doc::Fill(fill) => pending.push(Task::FillItem {
                indent,
                fill,
                index: 0,
                first_row: output.row,
            }),
            Doc::Indent(extra, doc) => pending.push(Task::Doc {
                indent: indented(&indent, *extra),
                mode,
                doc,
            }),
        }
    }
    output.text
}

/// Whether an item can break but does not fit on a row of its own, so that
/// wrapping the items like words would be hard to read.
fn needs_row_per_item(fill: &Fill, indent: &str, width: usize) -> bool {
    let row_start = indented(indent, fill.indent).chars().count();
    let wrapped_count = match fill.last_item {
        LastItem::Ordinary => fill.items.len(),
        LastItem::Hugged | LastItem::HuggedIfTooLong => fill.items.len() - 1,
    };
    fill.items[..wrapped_count]
        .iter()
        .any(|item| contains_group(item) && !fits(item, row_start, row_start, width))
}

/// Keep the prefix on the current row, and give each other item its own row.
fn push_row_per_item<'a>(pending: &mut Vec<Task<'a>>, indent: String, fill: &'a Fill) {
    let item_indent = indented(&indent, fill.indent);
    pending.push(Task::Doc {
        indent: indent.clone(),
        mode: Mode::Break,
        doc: &ROW_BREAK,
    });
    for (index, item) in fill.items.iter().enumerate().rev() {
        let (indent, separator_mode) = if index < fill.prefix_len {
            (&indent, Mode::Flat)
        } else {
            (&item_indent, Mode::Break)
        };
        for (mode, doc) in [(Mode::Break, item), (separator_mode, &SPACE)] {
            pending.push(Task::Doc {
                indent: indent.clone(),
                mode,
                doc,
            });
        }
    }
}

/// Keep an item on the current row or move it to a new one, then continue with
/// the items after it.
fn push_fill_item<'a>(
    pending: &mut Vec<Task<'a>>,
    output: &Output,
    width: usize,
    indent: String,
    fill: &'a Fill,
    index: usize,
    first_row: usize,
) {
    let Some(item) = fill.items.get(index) else { return };
    let item_indent = indented(&indent, fill.indent);
    let row_start = item_indent.chars().count();
    let column = output.column(&item_indent) + 1;
    let fits_here = |width| fits(item, column, row_start, width);
    let fits_on_own_row = fits(item, row_start, row_start, width);

    let is_beside_callee = index == 0 || index < fill.prefix_len;
    let rest_is_short = fill.items[index..]
        .iter()
        .try_fold(TOLERATED_OVERFLOW, |remaining, item| {
            remaining.checked_sub(flat_rows(item, 0, 0, |_| true)? + 1)
        })
        .is_some();
    let stays_flat = fits_here(width) || rest_is_short || (is_beside_callee && fits_here(width + TOLERATED_OVERFLOW));
    let is_hugged = index + 1 == fill.items.len()
        && match fill.last_item {
            LastItem::Ordinary => false,
            LastItem::Hugged => true,
            LastItem::HuggedIfTooLong => index == 0 || !fits_on_own_row,
        };
    // A new row does not help an argument that is too long for any row.
    let stays_on_row = stays_flat || is_hugged || (is_beside_callee && !fits_on_own_row);

    // A hugged item closes at the indentation of the row where it opens.
    let content_indent = if is_hugged && output.row == first_row {
        indent.clone()
    } else {
        item_indent.clone()
    };
    pending.push(Task::FillItem {
        indent,
        fill,
        index: index + 1,
        first_row,
    });
    pending.push(Task::Doc {
        indent: content_indent,
        mode: if stays_flat { Mode::Flat } else { Mode::Break },
        doc: item,
    });
    pending.push(Task::Doc {
        indent: item_indent,
        mode: if stays_on_row { Mode::Flat } else { Mode::Break },
        doc: &SPACE,
    });
}

/// Rendered text and the position within its current row.
struct Output {
    text: String,
    column: usize,
    /// How many line breaks have been written outside text.
    row: usize,
    row_is_empty: bool,
}

impl Output {
    /// Append `text`, first writing `indent` if it starts a row.
    fn push_text(&mut self, text: &str, indent: &str) {
        if text.is_empty() {
            return;
        }
        let column = self.column(indent);
        if self.row_is_empty {
            self.text.push_str(indent);
        }
        self.text.push_str(text);
        self.row_is_empty = false;
        self.column = match text.rsplit_once('\n') {
            Some((_, last_row)) => last_row.chars().count(),
            None => column + text.chars().count(),
        };
    }

    fn push_line(&mut self) {
        self.text.push('\n');
        self.row += 1;
        self.row_is_empty = true;
    }

    /// The column where text indented by `indent` would start.
    fn column(&self, indent: &str) -> usize {
        if self.row_is_empty {
            indent.chars().count()
        } else {
            self.column
        }
    }
}

fn indented(existing: &str, extra: Indent) -> String {
    match extra {
        Indent::Tabs => format!("{existing}\t"),
        Indent::Spaces(count) => existing.to_owned() + &" ".repeat(usize::from(count)),
    }
}

/// Whether every row of `doc`, rendered flat, fits in `width` columns. The first
/// row starts at `column`, and later ones at `indent`.
fn fits(doc: &Doc, column: usize, indent: usize, width: usize) -> bool {
    flat_rows(doc, column, indent, |column| column <= width).is_some()
}

/// Walk `doc` as if rendered flat, and return the column where it ends. Stops
/// with `None` if the document cannot be flat or `accept_column` rejects the end
/// of one of its texts.
fn flat_rows(doc: &Doc, column: usize, indent: usize, mut accept_column: impl FnMut(usize) -> bool) -> Option<usize> {
    let mut column = column;
    let mut row_is_empty = false;
    let mut pending = vec![(indent, doc)];
    while let Some((indent, doc)) = pending.pop() {
        let flat_text = match doc {
            Doc::ForceBreak => return None,
            Doc::Line => {
                row_is_empty = true;
                continue;
            }
            Doc::Text(text) => text.as_str(),
            Doc::SoftLine { flat } | Doc::ClosingPadding(flat) => flat,
            Doc::Concat(parts) => {
                pending.extend(parts.iter().rev().map(|part| (indent, part)));
                continue;
            }
            Doc::Fill(fill) => {
                let docs = fill.items.iter().rev().flat_map(|item| [item, &SPACE]);
                pending.extend(docs.map(|doc| (indent, doc)));
                continue;
            }
            Doc::Group(doc) => {
                pending.push((indent, doc));
                continue;
            }
            Doc::Indent(extra, doc) => {
                pending.push((indent + indented("", *extra).chars().count(), doc));
                continue;
            }
        };
        if flat_text.is_empty() {
            continue;
        }
        if row_is_empty {
            column = indent;
            row_is_empty = false;
        }
        for (index, row) in flat_text.split('\n').enumerate() {
            let row_width = row.chars().count();
            column = if index == 0 { column + row_width } else { row_width };
            if !accept_column(column) {
                return None;
            }
        }
    }
    Some(column)
}

fn contains_group(doc: &Doc) -> bool {
    match doc {
        Doc::Group(_) => true,
        Doc::Concat(parts) => parts.iter().any(contains_group),
        Doc::Indent(_, doc) => contains_group(doc),
        Doc::Fill(fill) => fill.items.iter().any(contains_group),
        Doc::Text(_) | Doc::Line | Doc::SoftLine { .. } | Doc::ClosingPadding(_) | Doc::ForceBreak => false,
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::Indent;
    use crate::pretty::{
        Doc, Fill, LastItem, closing_padding, concat, force_break, group, hard_line, indent, soft_break, soft_line,
        text, try_concat,
    };

    #[test]
    fn width_boundaries_choose_flat_or_broken_groups() {
        let doc = group(concat([text("hello"), soft_line(), text("world")]));
        assert_eq!(render(&doc, 11), "hello world");
        assert_eq!(render(&doc, 10), "hello\nworld");
    }

    #[test]
    fn indentation_applies_after_a_soft_line_break() {
        let doc = group(concat([
            text("hello"),
            indent(Indent::Spaces(2), concat([soft_line(), text("world")])),
        ]));
        assert_eq!(render(&doc, 10), "hello\n  world");
    }

    #[test]
    fn hard_lines_always_break() {
        let doc = group(concat([text("left"), hard_line(), text("right")]));
        assert_eq!(render(&doc, 100), "left\nright");
    }

    #[test]
    fn text_with_embedded_newlines_is_rendered_exactly() {
        let literal = "line one\n  original indentation\nline three";
        assert_eq!(render(&text(literal), 1), literal);
    }

    #[test]
    fn indentation_uses_tabs_when_configured() {
        let doc = concat([
            text("header"),
            indent(Indent::Tabs, concat([hard_line(), text("body")])),
        ]);
        assert_eq!(render(&doc, 100), "header\n\tbody");
    }

    #[test]
    fn indentation_does_not_indent_empty_lines() {
        let doc = concat([
            text("header"),
            indent(
                Indent::Tabs,
                concat([hard_line(), text("body"), hard_line(), hard_line(), text("tail")]),
            ),
        ]);
        assert_eq!(render(&doc, 100), "header\n\tbody\n\n\ttail");
    }

    #[test]
    fn a_row_takes_its_indentation_from_its_first_text() {
        let doc = concat([
            text("header"),
            indent(Indent::Tabs, concat([hard_line(), text("body"), hard_line()])),
            text("footer"),
        ]);
        assert_eq!(render(&doc, 100), "header\n\tbody\nfooter");
    }

    #[test]
    fn every_row_of_a_flat_group_must_fit() {
        let doc = group(concat([
            text("a"),
            soft_line(),
            text("b"),
            hard_line(),
            text("long"),
            soft_line(),
            text("text"),
        ]));
        assert_eq!(render(&doc, 9), "a b\nlong text");
        assert_eq!(render(&doc, 8), "a\nb\nlong\ntext");
    }

    #[test]
    fn a_forced_break_breaks_every_group_around_it() {
        let inner = group(concat([force_break(), text("b"), soft_line(), text("c")]));
        let doc = group(concat([text("a"), soft_line(), inner]));
        assert_eq!(render(&doc, 100), "a\nb\nc");
    }

    #[test]
    fn closing_padding_is_left_out_at_the_start_of_a_row() {
        let action = |content| concat([text("{{ "), content, closing_padding(" "), text("}}")]);
        let rows = group(concat([text("a"), soft_line(), text("b"), soft_break()]));
        assert_eq!(render(&action(rows.clone()), 100), "{{ a b }}");
        assert_eq!(render(&action(rows), 5), "{{ a\nb\n}}");
    }

    fn call(prefix_len: usize, last_item: LastItem, items: impl IntoIterator<Item = Doc>) -> Doc {
        group(concat([
            text("f"),
            Doc::Fill(Fill {
                items: items.into_iter().collect(),
                prefix_len,
                indent: Indent::Spaces(2),
                last_item,
            }),
        ]))
    }

    /// Text of `width` columns.
    fn wide(width: usize) -> Doc {
        text("x".repeat(width))
    }

    #[test]
    fn filled_items_wrap_like_words() {
        let doc = call(0, LastItem::Ordinary, [wide(20), wide(20), wide(20), wide(20)]);
        let x = "x".repeat(20);
        assert_eq!(render(&doc, 50), format!("f {x} {x}\n  {x} {x}"));
    }

    #[test]
    fn a_short_remainder_stays_on_its_row() {
        let x = "x".repeat(40);
        let fits_tolerance = call(0, LastItem::Ordinary, [wide(40), wide(9), wide(9)]);
        assert_eq!(render(&fits_tolerance, 42), format!("f {x} xxxxxxxxx xxxxxxxxx"));
        let too_long = call(0, LastItem::Ordinary, [wide(40), wide(9), wide(10)]);
        assert_eq!(render(&too_long, 42), format!("f {x}\n  xxxxxxxxx xxxxxxxxxx"));
    }

    #[test]
    fn a_long_item_that_cannot_break_does_not_force_a_row_per_item() {
        let x = "x".repeat(60);
        let doc = call(0, LastItem::Ordinary, [wide(60), wide(20), wide(20)]);
        let y = "x".repeat(20);
        assert_eq!(render(&doc, 50), format!("f {x}\n  {y} {y}"));
    }

    #[test]
    fn an_item_too_long_for_its_own_row_gives_each_item_a_row() {
        let nested = group(concat([text("("), wide(30), soft_line(), wide(30), text(")")]));
        let doc = call(1, LastItem::Ordinary, [text("a"), nested, text("b")]);
        let x = "x".repeat(30);
        assert_eq!(render(&doc, 40), format!("f a\n  ({x}\n  {x})\n  b\n"));
    }

    #[test]
    fn a_hugged_item_is_indented_only_if_an_earlier_item_wrapped() {
        let hugged = || {
            let inner = concat([soft_line(), wide(30), soft_line(), wide(30)]);
            group(concat([
                text("(g"),
                indent(Indent::Spaces(2), inner),
                soft_break(),
                text(")"),
            ]))
        };
        let x = "x".repeat(30);
        let doc = call(0, LastItem::Hugged, [text("a"), hugged()]);
        assert_eq!(render(&doc, 40), format!("f a (g\n  {x}\n  {x}\n)"));
        let doc = call(0, LastItem::Hugged, [wide(30), wide(30), hugged()]);
        assert_eq!(render(&doc, 40), format!("f {x}\n  {x} (g\n    {x}\n    {x}\n  )"));
    }

    #[test]
    fn helpers_compose_text_and_optional_fragments() {
        assert_eq!(render(&concat([text("range "), text("$items")]), 100), "range $items");
        assert_eq!(
            render(&try_concat([Some(text("left")), Some(text("right"))]).unwrap(), 100),
            "leftright"
        );
        assert!(try_concat([Some(text("left")), None]).is_none());
    }
}

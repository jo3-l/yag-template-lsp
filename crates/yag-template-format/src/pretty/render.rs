//! Renderer for documents, and the measurements it uses to choose layouts.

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

/// Render a document at `max_width`, breaking each group that does not fit on the
/// rest of its line.
///
/// Unlike the standard algorithm, this ignores whatever follows the group on its
/// line. Otherwise, long prose after a short action would break the action.
pub(crate) fn render(doc: &Doc, max_width: usize) -> String {
    let mut r = Renderer {
        max_width,
        output: String::new(),
        column: 0,
        row: 0,
        row_is_empty: true,
    };
    r.render(doc, Mode::Break, "");
    r.output
}

/// Rendered output and the position within its current row.
struct Renderer {
    max_width: usize,
    output: String,
    column: usize,
    /// How many line breaks have been written outside text.
    row: usize,
    row_is_empty: bool,
}

impl Renderer {
    /// Render `doc`, starting each new row with `indent`.
    fn render(&mut self, doc: &Doc, mode: Mode, indent: &str) {
        match doc {
            Doc::Text(text) => self.push_text(text, indent),
            Doc::Concat(parts) => {
                for part in parts {
                    self.render(part, mode, indent);
                }
            }
            Doc::Line => self.push_line(),
            Doc::SoftLine { flat } => self.push_soft_line(flat, mode, indent),
            Doc::ClosingPadding(padding) => {
                if !self.row_is_empty {
                    self.push_text(padding, indent);
                }
            }
            Doc::ForceBreak => {}
            Doc::Group(doc) => {
                let stays_flat =
                    mode == Mode::Flat || fits(doc, self.column_after(indent), text_width(indent), self.max_width);
                self.render(doc, if stays_flat { Mode::Flat } else { Mode::Break }, indent);
            }
            Doc::Fill(fill) => match mode {
                Mode::Flat => self.render_items_flat(fill, indent),
                Mode::Break if needs_row_per_item(fill, indent, self.max_width) => {
                    self.render_item_rows(fill, indent);
                }
                Mode::Break => self.render_wrapped_items(fill, indent),
            },
            Doc::Indent(extra, doc) => self.render(doc, mode, &indented(indent, *extra)),
        }
    }

    fn render_items_flat(&mut self, fill: &Fill, indent: &str) {
        for item in &fill.items {
            self.push_text(" ", indent);
            self.render(item, Mode::Flat, indent);
        }
    }

    /// Keep the prefix on the current row, and give each other item its own row.
    fn render_item_rows(&mut self, fill: &Fill, indent: &str) {
        let (prefix, others) = fill.items.split_at(fill.prefix_len);
        for item in prefix {
            self.push_text(" ", indent);
            self.render(item, Mode::Break, indent);
        }
        let item_indent = indented(indent, fill.indent);
        for item in others {
            self.push_soft_line(" ", Mode::Break, &item_indent);
            self.render(item, Mode::Break, &item_indent);
        }
        self.push_soft_line("", Mode::Break, indent);
    }

    /// Keep each item on the current row or move it to a new one, like words in a
    /// paragraph.
    fn render_wrapped_items(&mut self, fill: &Fill, indent: &str) {
        let item_indent = indented(indent, fill.indent);
        let row_start = text_width(&item_indent);
        let first_row = self.row;

        for (index, item) in fill.items.iter().enumerate() {
            let column = self.column_after(&item_indent) + 1;
            let fits_here = |max_width| fits(item, column, row_start, max_width);
            let fits_on_own_row = fits(item, row_start, row_start, self.max_width);

            let is_beside_callee = index == 0 || index < fill.prefix_len;
            let stays_flat = fits_here(self.max_width)
                || are_short(&fill.items[index..])
                || (is_beside_callee && fits_here(self.max_width + TOLERATED_OVERFLOW));
            let is_hugged = index + 1 == fill.items.len()
                && match fill.last_item {
                    LastItem::Ordinary => false,
                    LastItem::Hugged => true,
                    LastItem::HuggedIfTooLong => index == 0 || !fits_on_own_row,
                };
            // A new row does not help an argument that is too long for any row.
            let stays_on_row = stays_flat || is_hugged || (is_beside_callee && !fits_on_own_row);

            let separator_mode = if stays_on_row { Mode::Flat } else { Mode::Break };
            self.push_soft_line(" ", separator_mode, &item_indent);

            // A hugged item closes at the indentation of the row where it opens.
            let opens_on_first_row = self.row == first_row;
            let content_indent = if is_hugged && opens_on_first_row {
                indent
            } else {
                &item_indent
            };
            let item_mode = if stays_flat { Mode::Flat } else { Mode::Break };
            self.render(item, item_mode, content_indent);
        }
    }

    /// Append `text`, first writing `indent` if it starts a row.
    fn push_text(&mut self, text: &str, indent: &str) {
        if text.is_empty() {
            return;
        }
        let column = self.column_after(indent);
        if self.row_is_empty {
            self.output.push_str(indent);
        }
        self.output.push_str(text);
        self.row_is_empty = false;
        self.column = match text.rsplit_once('\n') {
            Some((_, last_row)) => text_width(last_row),
            None => column + text_width(text),
        };
    }

    /// Append `flat` in flat mode. Otherwise, start a new row, unless the current
    /// one is still empty.
    fn push_soft_line(&mut self, flat: &str, mode: Mode, indent: &str) {
        match mode {
            Mode::Flat => self.push_text(flat, indent),
            Mode::Break if self.row_is_empty => {}
            Mode::Break => self.push_line(),
        }
    }

    fn push_line(&mut self) {
        self.output.push('\n');
        self.row += 1;
        self.row_is_empty = true;
    }

    /// The column where the next text would start, given the indentation it gets
    /// at the start of a row.
    fn column_after(&self, indent: &str) -> usize {
        if self.row_is_empty {
            text_width(indent)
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

fn text_width(text: &str) -> usize {
    text.chars().count()
}

/// Whether an item can break but does not fit on a row of its own, so that
/// wrapping the items like words would be hard to read.
fn needs_row_per_item(fill: &Fill, indent: &str, max_width: usize) -> bool {
    let row_start = text_width(&indented(indent, fill.indent));
    let wrapped_count = match fill.last_item {
        LastItem::Ordinary => fill.items.len(),
        LastItem::Hugged | LastItem::HuggedIfTooLong => fill.items.len() - 1,
    };
    fill.items[..wrapped_count]
        .iter()
        .any(|item| contains_group(item) && !fits(item, row_start, row_start, max_width))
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

/// Whether `items` are short enough together to extend past the maximum width.
fn are_short(items: &[Doc]) -> bool {
    items
        .iter()
        .try_fold(0, |width, item| {
            let width = width + 1 + flat_end_column(item, 0, 0, usize::MAX)?;
            (width <= TOLERATED_OVERFLOW).then_some(width)
        })
        .is_some()
}

/// Whether every row of `doc`, rendered flat, fits in `max_width` columns. The
/// first row starts at `column`, while later rows start at `indent`.
fn fits(doc: &Doc, column: usize, indent: usize, max_width: usize) -> bool {
    flat_end_column(doc, column, indent, max_width).is_some()
}

/// The column where `doc` ends when rendered flat, or `None` if it cannot be flat
/// or a row goes past `max_width`. The first row starts at `column`, and later
/// ones at `indent`.
fn flat_end_column(doc: &Doc, column: usize, indent: usize, max_width: usize) -> Option<usize> {
    let mut probe = FlatProbe {
        max_width,
        column,
        row_is_empty: false,
    };
    probe.measure(doc, indent)?;
    Some(probe.column)
}

/// Tracks the position that a [`Renderer`] would reach in flat mode, without
/// writing any output.
struct FlatProbe {
    max_width: usize,
    column: usize,
    row_is_empty: bool,
}

impl FlatProbe {
    /// Move past `doc`, or return `None` if it cannot be flat or a row is too long.
    fn measure(&mut self, doc: &Doc, indent: usize) -> Option<()> {
        match doc {
            Doc::Text(text) => self.measure_text(text, indent),
            Doc::SoftLine { flat } | Doc::ClosingPadding(flat) => self.measure_text(flat, indent),
            Doc::Concat(parts) => parts.iter().try_for_each(|part| self.measure(part, indent)),
            Doc::Line => {
                self.row_is_empty = true;
                Some(())
            }
            Doc::ForceBreak => None,
            Doc::Group(doc) => self.measure(doc, indent),
            Doc::Fill(fill) => fill.items.iter().try_for_each(|item| {
                self.measure_text(" ", indent)?;
                self.measure(item, indent)
            }),
            Doc::Indent(extra, doc) => self.measure(doc, indent + text_width(&indented("", *extra))),
        }
    }

    fn measure_text(&mut self, text: &str, indent: usize) -> Option<()> {
        if text.is_empty() {
            return Some(());
        }
        if self.row_is_empty {
            self.column = indent;
            self.row_is_empty = false;
        }
        for (index, row) in text.split('\n').enumerate() {
            if index > 0 {
                self.column = 0;
            }
            self.column += text_width(row);
            if self.column > self.max_width {
                return None;
            }
        }
        Some(())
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

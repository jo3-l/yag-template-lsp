//! Iterative renderer and bounded flat-layout probe.

use super::Doc;
use crate::Indent;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Mode {
    Flat,
    Break,
}

/// Render a document at `width`, breaking each group that does not fit on the
/// rest of its line.
pub(crate) fn render(doc: &Doc, width: usize) -> String {
    // Unlike the standard algorithm, this ignores whatever follows the group on
    // its line. Otherwise, long prose after a short action would break the action.
    let group_mode = |doc: &Doc, output: &Output| {
        if fits(doc, width.saturating_sub(output.column)) {
            Mode::Flat
        } else {
            Mode::Break
        }
    };

    let mut output = Output::default();
    let mut pending = vec![(String::new(), Mode::Break, doc)];
    while let Some((indent, mode, doc)) = pending.pop() {
        match doc {
            Doc::Text(text) => output.push_text(text),
            Doc::Concat(parts) => pending.extend(parts.iter().rev().map(|part| (indent.clone(), mode, part))),
            Doc::Line => output.push_line(indent),
            Doc::SoftLine { flat } if mode == Mode::Flat => output.push_text(flat),
            Doc::SoftLine { .. } => output.push_line(indent),
            Doc::ClosingLine { flat } if mode == Mode::Flat || output.row_starts_with_closing_paren() => {
                output.push_text(flat);
            }
            Doc::ClosingLine { .. } => output.push_line(indent),
            Doc::Group(doc) => pending.push((indent, group_mode(doc, &output), doc)),
            Doc::Hang {
                head,
                indent: extra,
                tail,
            } => {
                let head_mode = group_mode(head, &output);
                let tail_indent = match head_mode {
                    Mode::Flat => indent.clone(),
                    Mode::Break => indented(&indent, *extra),
                };
                pending.push((tail_indent, Mode::Break, tail));
                pending.push((indent, head_mode, head));
            }
            Doc::Indent(extra, doc) => pending.push((indented(&indent, *extra), mode, doc)),
        }
    }
    output.text
}

/// Rendered text and the position within its current row.
#[derive(Default)]
struct Output {
    text: String,
    column: usize,
    /// Indentation of the current row, written only once the row has content.
    pending_indent: String,
}

impl Output {
    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.text.push_str(&std::mem::take(&mut self.pending_indent));
        self.text.push_str(text);
        self.column = match text.rsplit_once('\n') {
            Some((_, last_row)) => last_row.chars().count(),
            None => self.column + text.chars().count(),
        };
    }

    fn push_line(&mut self, indent: String) {
        self.text.push('\n');
        self.column = indent.chars().count();
        self.pending_indent = indent;
    }

    fn row_starts_with_closing_paren(&self) -> bool {
        let row = self.text.rsplit('\n').next().unwrap_or_default();
        row.trim_start().starts_with(')')
    }
}

fn indented(existing: &str, extra: Indent) -> String {
    match extra {
        Indent::Tabs => format!("{existing}\t"),
        Indent::Spaces(count) => existing.to_owned() + &" ".repeat(usize::from(count)),
    }
}

/// Whether `doc`, rendered flat, fits in `width` columns. Only the content
/// before its first unconditional newline counts, since the rest starts on a
/// fresh row.
fn fits(doc: &Doc, width: usize) -> bool {
    let mut remaining = width;
    let mut pending = vec![doc];
    while let Some(doc) = pending.pop() {
        let flat_text = match doc {
            Doc::Line => return true,
            Doc::Text(text) if text.contains('\n') => return true,
            Doc::Text(text) => text.as_str(),
            Doc::SoftLine { flat } | Doc::ClosingLine { flat } => flat,
            Doc::Concat(parts) => {
                pending.extend(parts.iter().rev());
                continue;
            }
            Doc::Hang { head, tail, .. } => {
                pending.extend([&**tail, &**head]);
                continue;
            }
            Doc::Group(doc) | Doc::Indent(_, doc) => {
                pending.push(doc);
                continue;
            }
        };
        let Some(rest) = remaining.checked_sub(flat_text.chars().count()) else {
            return false;
        };
        remaining = rest;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::Indent;
    use crate::pretty::{
        closing_line, concat, group, hang, hard_line, indent, join, soft_break, soft_line, text, try_concat,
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
    fn hang_indents_the_tail_only_when_the_head_breaks() {
        let doc = hang(
            concat([text("long"), soft_line(), text("text")]),
            Indent::Spaces(2),
            concat([hard_line(), text("tail")]),
        );
        assert_eq!(render(&doc, 20), "long text\ntail");
        assert_eq!(render(&doc, 7), "long\ntext\n  tail");
    }

    #[test]
    fn hang_breaks_the_tail_independently_of_the_head() {
        let doc = hang(
            concat([text("a"), soft_line(), text("b")]),
            Indent::Spaces(2),
            group(concat([soft_line(), text("long"), soft_line(), text("tail")])),
        );
        assert_eq!(render(&doc, 13), "a b long tail");
        assert_eq!(render(&doc, 12), "a b\nlong\ntail");
    }

    #[test]
    fn closing_line_shares_a_row_that_starts_with_a_closing_parenthesis() {
        let action = |content| group(concat([text("{{ "), content, closing_line(" "), text("}}")]));
        let call = |name: &str| {
            concat([
                text(name),
                indent(Indent::Spaces(2), concat([soft_line(), text("arg")])),
            ])
        };
        let parenthesized = group(concat([text("("), call("print"), soft_break(), text(")")]));

        assert_eq!(render(&action(call("print")), 15), "{{ print arg }}");
        assert_eq!(render(&action(call("print")), 14), "{{ print\n  arg\n}}");
        assert_eq!(render(&action(parenthesized), 12), "{{ (print\n  arg\n) }}");
    }

    #[test]
    fn helpers_compose_text_and_optional_fragments() {
        assert_eq!(render(&concat([text("range "), text("$items")]), 100), "range $items");
        assert_eq!(
            render(&join(text(", "), [text("$first"), text("$second")]), 100),
            "$first, $second"
        );
        assert_eq!(
            render(&try_concat([Some(text("left")), Some(text("right"))]).unwrap(), 100),
            "leftright"
        );
        assert!(try_concat([Some(text("left")), None]).is_none());
    }
}

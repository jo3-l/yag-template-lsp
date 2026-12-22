//! Declarative document rules for sequences of actions and literal text.
//!
//! The formatter owns the space between two neighboring actions when nothing
//! but same-line whitespace separates them and their line is not protected. A
//! body's surrounding clauses count as its neighbors. A comment that ends a source
//! line stays on the row of the action or clause before it. All other text,
//! including its line breaks, keeps its place.

use rowan::TextSize;
use yag_template_syntax::ast::{Action, ActionList, ActionOrText, AstNode, AstToken, Root, Text};

use crate::lower::Formatter;
use crate::pretty::{Doc, concat, empty, hard_line, indent, soft_break, soft_line, space, text};

impl Formatter<'_> {
    pub(crate) fn root(&self, root: &Root) -> Doc {
        let elements = root.actions_with_text().collect::<Vec<_>>();
        concat(self.siblings(&elements, &hard_line()))
    }

    /// Format the body between two clauses of a block. A compact body stays on
    /// one line when it fits; any other body puts each action on its own row.
    pub(crate) fn body(&self, body: ActionList, compact: bool) -> Doc {
        let separator = if compact { soft_line() } else { hard_line() };
        let elements = body.actions_with_text().collect::<Vec<_>>();
        let siblings = self.siblings(&elements, &separator);
        if siblings.is_empty() {
            return empty();
        }

        let edge = |element: Option<&ActionOrText>, position: TextSize, separator: Doc| match element {
            Some(ActionOrText::Text(text)) if self.is_reflowable(text) => separator,
            Some(ActionOrText::Action(_)) if self.protected_lines.contains(position) => empty(),
            // While a compact body is on one line, it stays attached to a clause
            // that it directly touches.
            Some(ActionOrText::Action(_)) if compact => soft_break(),
            Some(ActionOrText::Action(_)) => separator,
            _ => empty(),
        };
        let range = body.text_range();
        let leading_separator = if starts_with_clause_comment(&elements) {
            space()
        } else {
            separator.clone()
        };
        let leading = edge(elements.first(), range.start(), leading_separator);
        let trailing = edge(elements.last(), range.end(), separator);
        indent(self.options.indent, concat([leading, concat(siblings), trailing]))
    }

    /// Format each element, putting `separator` between neighboring actions
    /// where the formatter owns the space. Reflowable whitespace is dropped.
    fn siblings(&self, elements: &[ActionOrText], separator: &Doc) -> Vec<Doc> {
        let mut docs = Vec::new();
        let mut follows_action = false;
        for (index, element) in elements.iter().enumerate() {
            match element {
                ActionOrText::Action(action) => {
                    if follows_action && !self.protected_lines.contains(action.text_range().start()) {
                        let is_trailing_comment = rest_of_line_is_comments(&elements[index..]);
                        docs.push(if is_trailing_comment {
                            space()
                        } else {
                            separator.clone()
                        });
                    }
                    docs.push(self.action(action));
                    follows_action = true;
                }
                ActionOrText::Text(text) if self.is_reflowable(text) => {}
                ActionOrText::Text(text) => {
                    docs.push(self.literal_text(text));
                    follows_action = false;
                }
            }
        }
        docs
    }

    /// Format literal text, trimming the margins of its source lines.
    fn literal_text(&self, literal: &Text) -> Doc {
        let range = literal.text_range();
        let ends_source = usize::from(range.end()) == self.source.len();
        let preceding = &self.source[..range.start().into()];
        let mut starts_line = preceding.is_empty() || preceding.ends_with('\n');
        let mut docs = Vec::new();
        for line in literal.get().split_inclusive('\n') {
            let has_newline = line.ends_with('\n');
            let mut content = line;
            if starts_line {
                content = content.trim_start();
            }
            if has_newline || ends_source {
                content = content.trim_end();
            }
            docs.push(text(content));
            if has_newline {
                docs.push(hard_line());
            }
            starts_line = has_newline;
        }
        concat(docs)
    }

    /// Whether `text` is same-line whitespace that the formatter may replace.
    fn is_reflowable(&self, text: &Text) -> bool {
        let is_inline_whitespace = !text.get().contains('\n') && text.get().trim().is_empty();
        is_inline_whitespace && !self.protected_lines.contains(text.text_range().start())
    }
}

/// Whether only comments and whitespace come before the next newline in literal
/// text, or before the end of `elements` if there is none.
fn rest_of_line_is_comments(elements: &[ActionOrText]) -> bool {
    for element in elements {
        match element {
            ActionOrText::Action(Action::Comment(_)) => {}
            ActionOrText::Action(_) => return false,
            ActionOrText::Text(text) => match text.get().split_once('\n') {
                Some((before_newline, _)) => return before_newline.trim().is_empty(),
                None if text.get().trim().is_empty() => {}
                None => return false,
            },
        }
    }
    true
}

/// Whether a body starts with a comment that ends the line of the clause before
/// it, as in `{{ if .Ready }} {{/* explain the condition */}}`.
fn starts_with_clause_comment(body: &[ActionOrText]) -> bool {
    let first_action = body.iter().find_map(|element| match element {
        ActionOrText::Action(action) => Some(action),
        ActionOrText::Text(_) => None,
    });
    let has_newline = body
        .iter()
        .any(|element| matches!(element, ActionOrText::Text(text) if text.get().contains('\n')));
    matches!(first_action, Some(Action::Comment(_))) && has_newline && rest_of_line_is_comments(body)
}

//! Declarative document rules for sequences of actions and literal text.
//!
//! The formatter owns the space between two neighboring actions when nothing
//! but same-line whitespace separates them and their line is not protected. A
//! body's surrounding clauses count as its neighbors. All other text, including
//! its line breaks, keeps its place.

use rowan::TextSize;
use yag_template_syntax::ast::{ActionList, ActionOrText, AstNode, AstToken, Root, Text};

use crate::lower::Formatter;
use crate::pretty::{Doc, concat, empty, hard_line, indent, soft_line, text};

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

        let edge = |element: Option<&ActionOrText>, position: TextSize| match element {
            Some(ActionOrText::Text(text)) if self.is_reflowable(text) => separator.clone(),
            // A compact body stays attached to a clause it directly touches.
            Some(ActionOrText::Action(_)) if !compact && !self.protected_lines.contains(position) => hard_line(),
            _ => empty(),
        };
        let range = body.text_range();
        let leading = edge(elements.first(), range.start());
        let trailing = edge(elements.last(), range.end());
        indent(self.options.indent, concat([leading, concat(siblings), trailing]))
    }

    /// Format each element, putting `separator` between neighboring actions
    /// where the formatter owns the space. Reflowable whitespace is dropped.
    fn siblings(&self, elements: &[ActionOrText], separator: &Doc) -> Vec<Doc> {
        let mut docs = Vec::new();
        let mut follows_action = false;
        for element in elements {
            match element {
                ActionOrText::Action(action) => {
                    if follows_action && !self.protected_lines.contains(action.text_range().start()) {
                        docs.push(separator.clone());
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

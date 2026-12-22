//! Comments that keep parts of a template as they were written.
//!
//! `{{/* fmt: skip */}}` applies to the next action, including its body and
//! `end` clause, unless literal text comes first. `{{/* fmt: off */}}` applies
//! until `{{/* fmt: on */}}` in the same body, or else to the end of that body.

use yag_template_syntax::SyntaxKind;
use yag_template_syntax::ast::{Action, ActionOrText, AstNode};

use crate::pretty::{Doc, concat, hard_line, text};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum IgnoreComment {
    Skip,
    Off,
    On,
}

impl IgnoreComment {
    pub(super) fn from_action(action: &Action) -> Option<Self> {
        let Action::Comment(action) = action else { return None };
        let comment = action
            .syntax()
            .children_with_tokens()
            .find(|element| element.kind() == SyntaxKind::Comment)?
            .into_token()?;
        let content = comment.text().strip_prefix("/*")?.strip_suffix("*/")?;
        match content.trim() {
            "fmt: skip" => Some(Self::Skip),
            "fmt: off" => Some(Self::Off),
            "fmt: on" => Some(Self::On),
            _ => None,
        }
    }

    fn from_element(element: &ActionOrText) -> Option<Self> {
        match element {
            ActionOrText::Action(action) => Self::from_action(action),
            ActionOrText::Text(_) => None,
        }
    }
}

/// Split the elements after a `fmt: off` comment into those it applies to and
/// the rest, which starts with the `fmt: on` comment if there is one.
pub(super) fn split_at_fmt_on(elements: &[ActionOrText]) -> (&[ActionOrText], &[ActionOrText]) {
    let ignored_count = elements
        .iter()
        .position(|element| IgnoreComment::from_element(element) == Some(IgnoreComment::On))
        .unwrap_or(elements.len());
    elements.split_at(ignored_count)
}

/// Whether formatting is still off at the end of a body.
pub(super) fn ends_with_formatting_off(body: &[ActionOrText]) -> bool {
    let last_switch = body
        .iter()
        .rev()
        .filter_map(IgnoreComment::from_element)
        .find(|comment| *comment != IgnoreComment::Skip);
    last_switch == Some(IgnoreComment::Off)
}

/// Keep `elements` as written. The indentation of the comment or clause after
/// them is left out, because the formatter owns it.
pub(super) fn ignored_region(elements: &[ActionOrText]) -> Doc {
    let source = elements.iter().map(source_text).collect::<String>();
    match source.rsplit_once('\n') {
        Some((rows, indentation)) if indentation.trim().is_empty() => concat([text(rows), hard_line()]),
        _ => text(source),
    }
}

fn source_text(element: &ActionOrText) -> String {
    match element {
        ActionOrText::Action(action) => action.syntax().text().to_string(),
        ActionOrText::Text(text) => text.get().to_owned(),
    }
}

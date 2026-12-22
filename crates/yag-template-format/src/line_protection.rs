//! Find the source lines whose spacing the formatter must preserve.

use rowan::{TextRange, TextSize};
use yag_template_syntax::ast::{AstNode, AstToken, Expr, ExprAction, Text};
use yag_template_syntax::{SyntaxElement, SyntaxNode};

/// Protected lines are source lines that contain either literal, non-whitespace
/// text or a display action. The formatter is not permitted to change the spacing
/// between text and actions on protected lines, since such a change would generally
/// change the output of the program (which should not happen).
///
/// For instance, in the program
/// ```text
/// Hello {{ .User.Username }}!
/// {{ if $cond }} {{ dbSet 0 "..." true }} {{ end }}
/// ```
/// the first line is protected; thus the formatter never inserts a linebreak between "Hello "
/// and {{ .User.Username }}, which would change the output. The second line is not protected
/// and so the formatter can freely reflow the actions.
///
/// This heuristic is imperfect in both directions, but is usually good enough.
#[derive(Debug)]
pub(super) struct ProtectedLines {
    protected_ranges: Vec<TextRange>, // disjoint, sorted by start
}

impl ProtectedLines {
    pub(super) fn find(root: &SyntaxNode) -> Self {
        struct Line {
            start: TextSize,
            protected: bool,
        }
        let mut lines = vec![Line {
            start: root.text_range().start(),
            protected: false,
        }];
        for element in root.descendants_with_tokens() {
            match element {
                SyntaxElement::Token(token) => {
                    let Some(text) = Text::cast(token) else { continue };

                    let mut pos = text.text_range().start();
                    for line in text.get().split_inclusive('\n') {
                        pos += TextSize::of(line);
                        // Nonempty literal text protects its line.
                        if !line.trim().is_empty() {
                            lines.last_mut().unwrap().protected = true;
                        }
                        if line.ends_with('\n') {
                            lines.push(Line {
                                start: pos,
                                protected: false,
                            });
                        }
                    }
                }
                SyntaxElement::Node(node) => {
                    if let Some(action) = ExprAction::cast(node)
                        && action.expr().is_some_and(is_output_expression)
                    {
                        // Note: a multiline action with internal whitespace
                        // might span multiple physical lines, but since we only
                        // add to `lines` whe we encounter a new line *in
                        // literal text*, we don't need any special handling here.
                        lines.last_mut().unwrap().protected = true;
                    }
                }
            }
        }

        lines.push(Line {
            start: root.text_range().end(),
            protected: false,
        });
        let protected_ranges = lines
            .iter()
            .zip(&lines[1..])
            .filter(|(cur, _)| cur.protected)
            .map(|(cur, next)| TextRange::new(cur.start, next.start))
            .collect();
        Self { protected_ranges }
    }

    /// Whether the line containing `position` is protected.
    pub(super) fn contains(&self, position: TextSize) -> bool {
        self.protected_ranges
            .partition_point(|r| r.start() <= position)
            .checked_sub(1)
            .is_some_and(|idx| self.protected_ranges[idx].contains(position))
    }
}

/// Whether `expr` has a display-like shape (i.e., generates output text).
///
/// Note that the result is a very rough heuristic; for instance `{{ print "foo" }}`
/// should in theory be considered an output expression but isn't.
/// Nonetheless it seems good enough for our purposes.
fn is_output_expression(expr: Expr) -> bool {
    match expr {
        Expr::VarAccess(_) | Expr::ContextAccess(_) | Expr::ContextFieldChain(_) | Expr::ExprFieldChain(_) => true,
        Expr::Parenthesized(parenthesized) => parenthesized.inner_expr().is_some_and(is_output_expression),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use yag_template_syntax::SyntaxNode;

    use super::ProtectedLines;

    const FIXTURE_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/line_protection.test.in");
    const SNAPSHOT_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/line_protection.test.out");
    const UPDATE_ENV: &str = "YAG_UPDATE_SNAPSHOTS";

    /// Wraps each protected line of `input` in `<protected>` tags, leaving its
    /// trailing newline outside.
    fn highlight_protected(input: &str) -> String {
        let parsed = yag_template_syntax::parser::parse(input);
        assert!(parsed.errors.is_empty(), "input did not parse: {:?}", parsed.errors);
        let lines = ProtectedLines::find(&SyntaxNode::new_root(parsed.root));

        let mut highlighted = input.to_owned();
        // Go backwards so that insertions do not shift the remaining ranges.
        for range in lines.protected_ranges.iter().rev() {
            let line = input[*range].trim_end_matches('\n');
            let start = usize::from(range.start());
            highlighted.insert_str(start + line.len(), "</protected>");
            highlighted.insert_str(start, "<protected>");
        }
        highlighted
    }

    #[test]
    fn protected_lines_match_snapshot() {
        let input = fs::read_to_string(FIXTURE_PATH).unwrap();
        let actual = highlight_protected(&input);

        if std::env::var_os(UPDATE_ENV).is_some_and(|value| value == "1") {
            fs::write(SNAPSHOT_PATH, actual).unwrap();
            return;
        }
        let expected = fs::read_to_string(SNAPSHOT_PATH).unwrap();
        assert!(
            actual == expected,
            "protected lines differ from {SNAPSHOT_PATH}\nactual:\n{actual}\nset {UPDATE_ENV}=1 to accept it"
        );
    }

    #[test]
    fn last_line_without_newline_can_be_protected() {
        assert_eq!(highlight_protected("prose"), "<protected>prose</protected>");
    }
}

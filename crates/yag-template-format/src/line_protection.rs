//! Find the source lines whose spacing the formatter must preserve.

use rowan::{TextRange, TextSize};
use yag_template_syntax::ast::{AstNode, AstToken, Expr, ExprAction, Text};
use yag_template_syntax::{SyntaxElement, SyntaxNode};

/// Source lines containing literal text or a display action.
///
/// The formatter must not change the whitespace between actions and text on a
/// protected line. It may still reformat the inside of actions.
#[derive(Debug)]
pub(super) struct ProtectedLines {
    line_starts: Vec<usize>,
    is_protected: Vec<bool>,
}

impl ProtectedLines {
    pub(super) fn find(root: &SyntaxNode, source: &str) -> Self {
        let newlines = source.match_indices('\n').map(|(offset, _)| offset);
        let line_starts = std::iter::once(0)
            .chain(newlines.map(|offset| offset + 1))
            .collect::<Vec<_>>();
        let mut lines = Self {
            is_protected: vec![false; line_starts.len()],
            line_starts,
        };
        for element in root.descendants_with_tokens() {
            match element {
                SyntaxElement::Token(token) => {
                    if let Some(text) = Text::cast(token) {
                        lines.protect_literal_text(&text);
                    }
                }
                SyntaxElement::Node(node) => {
                    if let Some(action) = ExprAction::cast(node)
                        && action.expr().is_some_and(is_output_expression)
                    {
                        lines.protect_range(action.text_range());
                    }
                }
            }
        }
        lines
    }

    /// Whether the line containing `position` is protected.
    pub(super) fn contains(&self, position: TextSize) -> bool {
        self.is_protected[self.line_at(position.into())]
    }

    fn protect_literal_text(&mut self, text: &Text) {
        let start = usize::from(text.text_range().start());
        for (offset, _) in text.get().match_indices(|c: char| !c.is_whitespace()) {
            let line = self.line_at(start + offset);
            self.is_protected[line] = true;
        }
    }

    fn protect_range(&mut self, range: TextRange) {
        let first_line = self.line_at(range.start().into());
        let last_line = self.line_at(range.end().into());
        self.is_protected[first_line..=last_line].fill(true);
    }

    fn line_at(&self, offset: usize) -> usize {
        self.line_starts.partition_point(|start| *start <= offset) - 1
    }
}

/// Whether `expr` has a display-like shape that protects its physical line.
/// Calls, pipelines, and assignments deliberately do not qualify.
fn is_output_expression(expr: Expr) -> bool {
    match expr {
        Expr::VarAccess(_) | Expr::ContextAccess(_) | Expr::ContextFieldChain(_) | Expr::ExprFieldChain(_) => true,
        Expr::Parenthesized(parenthesized) => parenthesized.inner_expr().is_some_and(is_output_expression),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use yag_template_syntax::SyntaxNode;

    use super::ProtectedLines;

    /// The zero-based numbers of the protected lines in `source`.
    fn protected(source: &str) -> Vec<usize> {
        let parsed = yag_template_syntax::parser::parse(source);
        assert!(parsed.errors.is_empty(), "source did not parse: {:?}", parsed.errors);
        let lines = ProtectedLines::find(&SyntaxNode::new_root(parsed.root), source);
        (0..lines.is_protected.len())
            .filter(|line| lines.is_protected[*line])
            .collect()
    }

    #[test]
    fn literal_text_protects_its_line() {
        for source in ["ordinary prose", "A {{$b}} C", "A {{add 1 1}} C"] {
            assert_eq!(protected(source), [0], "{source}");
        }
    }

    #[test]
    fn display_actions_protect_their_line_but_calls_pipelines_and_assignments_do_not() {
        for source in [
            "{{$value}}",
            "{{.}}",
            "{{.User.Name}}",
            "{{$value.Name}}",
            "{{(.User.Name)}}",
            "{{$value}} {{$other := 1}}",
            "{{if .Show}}{{.User}}{{end}}",
        ] {
            assert_eq!(protected(source), [0], "{source}");
        }
        for source in [
            "{{$value := 1}}",
            "{{add 1 1}}",
            "{{$value | printf \"%v\"}}",
            "{{$x := 1}} {{$y := 2}}",
        ] {
            assert!(protected(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn display_actions_protect_every_line_they_cross() {
        assert_eq!(protected("{{\n  .Value\n}}\n"), [0, 1, 2]);
    }

    #[test]
    fn block_bodies_do_not_protect_the_lines_of_their_clauses() {
        for source in [
            "{{define \"name\"}}\nbody\n{{end}}",
            "{{block \"name\" .}}\nbody\n{{end}}",
        ] {
            assert_eq!(protected(source), [1], "{source}");
        }
        for source in [
            "{{if .Foo}}\nbody\n{{else}}\nother\n{{end}}",
            "{{with .Foo}}\nbody\n{{else}}\nother\n{{end}}",
            "{{range .Foo}}\nbody\n{{else}}\nother\n{{end}}",
            "{{while .Foo}}\nbody\n{{else}}\nother\n{{end}}",
            "{{try}}\nbody\n{{catch}}\nother\n{{end}}",
        ] {
            assert_eq!(protected(source), [1, 3], "{source}");
        }
        assert_eq!(
            protected("{{if .Show}}\nprose\nA {{.User.Name}} C\n{{else}}\n{{$x := 1}} {{$y := 2}}\n{{end}}"),
            [1, 2]
        );
    }
}

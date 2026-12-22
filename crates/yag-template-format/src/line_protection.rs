//! Find the source lines whose spacing the formatter must preserve.

use rowan::TextSize;
use yag_template_syntax::ast::{AstNode, AstToken, Expr, ExprAction, Text};
use yag_template_syntax::{SyntaxElement, SyntaxNode};

/// Source lines containing literal text or a display action.
///
/// The formatter must not change the whitespace between actions and text on a
/// protected line. It may still reformat the inside of actions.
///
/// Only newlines in literal text end a line. If newlines inside an action did
/// too, wrapping an action would split its line, and part of that line could lose
/// its protection the next time the output is formatted.
#[derive(Debug)]
pub(super) struct ProtectedLines {
    line_starts: Vec<TextSize>,
    is_protected: Vec<bool>,
}

impl ProtectedLines {
    pub(super) fn find(root: &SyntaxNode) -> Self {
        let mut lines = Self {
            line_starts: vec![TextSize::new(0)],
            is_protected: vec![false],
        };
        for element in root.descendants_with_tokens() {
            match element {
                SyntaxElement::Token(token) => {
                    if let Some(text) = Text::cast(token) {
                        lines.add_literal_text(&text);
                    }
                }
                SyntaxElement::Node(node) => {
                    if ExprAction::cast(node).is_some_and(|action| action.expr().is_some_and(is_output_expression)) {
                        lines.protect_last_line();
                    }
                }
            }
        }
        lines
    }

    /// Whether the line containing `position` is protected.
    pub(super) fn contains(&self, position: TextSize) -> bool {
        let line = self.line_starts.partition_point(|start| *start <= position) - 1;
        self.is_protected[line]
    }

    fn add_literal_text(&mut self, text: &Text) {
        let mut position = text.text_range().start();
        for line in text.get().split_inclusive('\n') {
            position += TextSize::of(line);
            if !line.trim().is_empty() {
                self.protect_last_line();
            }
            if line.ends_with('\n') {
                self.line_starts.push(position);
                self.is_protected.push(false);
            }
        }
    }

    fn protect_last_line(&mut self) {
        *self.is_protected.last_mut().expect("there is always a first line") = true;
    }
}

/// Whether `expr` has a display-like shape that protects its line.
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
        let lines = ProtectedLines::find(&SyntaxNode::new_root(parsed.root));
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
    fn newlines_inside_actions_do_not_end_a_line() {
        assert_eq!(protected("{{\n  .Value\n}}\n"), [0]);
        assert_eq!(protected("prose {{print\n1\n}}{{$x := 1}}\n{{$y := 2}}"), [0]);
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

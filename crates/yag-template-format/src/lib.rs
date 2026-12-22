//! A formatter for YAG templates.
//!
//! Invalid input is always returned unchanged. The current lowering stages
//! format delimiter padding, parsed block indentation, and ordinary expression
//! layout. Function-specific layouts are derived from the supplied EnvDefs.
//!
//! `{{/* fmt: skip */}}` keeps the next action as written, and
//! `{{/* fmt: off */}}` keeps everything up to `{{/* fmt: on */}}`.

use yag_template_envdefs::EnvDefs;
use yag_template_syntax::SyntaxNode;

pub mod config;

mod line_protection;
mod lower;
mod pretty;
mod rules;

/// Indentation used for template blocks or expression continuations.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Indent {
    Tabs,
    Spaces(u8),
}

/// Padding between ordinary action delimiters and their body.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum DelimiterPadding {
    None,
    Spaces,
}

/// Formatter configuration.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormatOptions {
    pub indent: Indent,
    pub continuation_indent: Indent,
    pub max_width: usize,
    pub delimiter_padding: DelimiterPadding,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            indent: Indent::Tabs,
            continuation_indent: Indent::Tabs,
            max_width: 100,
            delimiter_padding: DelimiterPadding::Spaces,
        }
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum FormatDiagnosticKind {
    ParseError,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormatDiagnostic {
    pub kind: FormatDiagnosticKind,
    pub message: String,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormatResult {
    pub text: String,
    pub diagnostics: Vec<FormatDiagnostic>,
}

/// Format `source` according to `envdefs` and `options`.
pub fn format(source: &str, envdefs: &EnvDefs, options: &FormatOptions) -> FormatResult {
    let parsed = yag_template_syntax::parser::parse(source);
    let diagnostics = parsed
        .errors
        .iter()
        .map(|error| FormatDiagnostic {
            kind: FormatDiagnosticKind::ParseError,
            message: error.to_string(),
        })
        .collect::<Vec<_>>();
    if parsed.errors.is_empty() {
        let root = SyntaxNode::new_root(parsed.root.clone());
        let doc = lower::lower(&root, source, envdefs, options);
        let mut text = pretty::render(&doc, options.max_width);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        FormatResult { text, diagnostics }
    } else {
        FormatResult {
            text: source.to_owned(),
            diagnostics,
        }
    }
}

#[cfg(test)]
mod tests {
    use yag_template_envdefs::bundled_envdefs;

    use super::{FormatDiagnosticKind, FormatOptions, format};

    #[test]
    fn invalid_input_is_returned_unchanged_with_diagnostics() {
        let source = "  {{.Value}}  \n{{if  .Show}}\n";
        let result = format(source, bundled_envdefs::load(), &FormatOptions::default());

        assert_eq!(result.text, source);
        assert!(!result.diagnostics.is_empty());
        for diagnostic in &result.diagnostics {
            assert_eq!(diagnostic.kind, FormatDiagnosticKind::ParseError);
        }
    }

    #[test]
    fn formatting_adds_a_terminal_newline() {
        let envdefs = bundled_envdefs::load();
        let result = format("{{.Value}}", envdefs, &FormatOptions::default());

        assert_eq!(result.text, "{{ .Value }}\n");
    }
}

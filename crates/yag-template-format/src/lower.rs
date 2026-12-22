use yag_template_envdefs::EnvDefs;
use yag_template_syntax::SyntaxNode;
use yag_template_syntax::ast::{AstNode, Root};

use crate::FormatOptions;
use crate::line_protection::ProtectedLines;
use crate::pretty::{Doc, indent, text};

/// Lower a successfully parsed root into a renderable document.
pub(super) fn lower(root: &SyntaxNode, source: &str, envdefs: &EnvDefs, options: &FormatOptions) -> Doc {
    let Some(typed_root) = Root::cast(root.clone()) else {
        return text(source);
    };
    let formatter = Formatter {
        source,
        envdefs,
        options,
        protected_lines: ProtectedLines::find(root, source),
    };
    formatter.root(&typed_root)
}

/// Formatting context shared by the typed AST rules.
pub(crate) struct Formatter<'a> {
    pub(crate) source: &'a str,
    pub(crate) envdefs: &'a EnvDefs,
    pub(crate) options: &'a FormatOptions,
    pub(crate) protected_lines: ProtectedLines,
}

impl Formatter<'_> {
    pub(crate) fn indent_if_broken(&self, doc: Doc) -> Doc {
        indent(self.options.continuation_indent, doc)
    }
}

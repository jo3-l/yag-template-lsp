//! Declarative document rules for expressions.

use yag_template_syntax::ast::{AstNode, AstToken, Expr, ExprFieldChain, Pipeline};

use crate::lower::Formatter;
use crate::pretty::{Doc, concat, group, soft_line, space, text, try_concat};

mod call;

impl Formatter<'_> {
    /// Format an explicit expression as a document fragment.
    pub(super) fn expr(&self, expr: Expr) -> Option<Doc> {
        match expr {
            Expr::FuncCall(expr) => self.func_call(expr),
            Expr::ExprCall(expr) => self.expr_call(expr),
            Expr::Parenthesized(expr) => {
                let inner = self.expr(expr.inner_expr()?)?;
                Some(concat([text("("), inner, text(")")]))
            }
            Expr::Pipeline(expr) => self.pipeline(expr),
            Expr::ContextAccess(expr) => Some(text(expr.syntax().text().to_owned())),
            Expr::ContextFieldChain(expr) => Some(concat(
                expr.fields().map(|field| text(field.syntax().text().to_owned())),
            )),
            Expr::ExprFieldChain(expr) => self.expr_field_chain(expr),
            Expr::VarAccess(expr) => Some(text(expr.var()?.name())),
            Expr::VarDecl(expr) => {
                self.assignment(":=", expr.var().map(|var| var.name().to_owned()), expr.initializer())
            }
            Expr::VarAssign(expr) => {
                self.assignment("=", expr.var().map(|var| var.name().to_owned()), expr.assign_expr())
            }
            Expr::Literal(expr) => Some(text(expr.syntax().text().to_owned())),
        }
    }

    /// Format an expression after a keyword, assignment operator, or other
    /// prefix. It starts on the row of that prefix and owns its internal breaks.
    pub(super) fn prefixed_expr(&self, expr: Expr) -> Option<Doc> {
        Some(concat([space(), self.expr(expr)?]))
    }
}

impl Formatter<'_> {
    fn pipeline(&self, pipe: Pipeline) -> Option<Doc> {
        let initial = self.expr(pipe.init_expr()?)?;
        let stages = try_concat(
            pipe.stages()
                .map(|stage| Some(concat([soft_line(), text("| "), self.expr(stage.call_expr()?)?]))),
        )?;
        Some(group(concat([initial, self.indent_if_broken(stages)])))
    }

    fn expr_field_chain(&self, chain: ExprFieldChain) -> Option<Doc> {
        let base = self.expr(chain.base_expr()?)?;
        let fields = chain.fields().map(|field| text(field.syntax().text().to_owned()));
        Some(concat([base, concat(fields)]))
    }

    fn assignment(&self, op: &str, var: Option<String>, value: Option<Expr>) -> Option<Doc> {
        let value = self.prefixed_expr(value?)?;
        Some(concat([text(var?), space(), text(op), value]))
    }
}

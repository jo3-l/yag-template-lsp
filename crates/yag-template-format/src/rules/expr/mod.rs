//! Declarative document rules for expressions.

use yag_template_syntax::ast::{AstNode, AstToken, Expr, ExprFieldChain, Pipeline};

use crate::lower::Formatter;
use crate::pretty::{Doc, concat, group, soft_break, soft_line, space, text, try_concat};

mod call;

impl Formatter<'_> {
    /// Format an explicit expression as a document fragment.
    pub(super) fn expr(&self, expr: Expr) -> Option<Doc> {
        match expr {
            Expr::FuncCall(expr) => self.func_call(expr),
            Expr::ExprCall(expr) => self.expr_call(expr),
            Expr::Parenthesized(expr) => {
                let inner = self.expr(expr.inner_expr()?)?;
                Some(group(concat([text("("), inner, soft_break(), text(")")])))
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

    /// Lower an expression following a keyword, assignment operator, or other
    /// prefix. Calls and opening parentheses stay with that prefix and own
    /// their internal breaks.
    pub(super) fn prefixed_expr(&self, expr: Expr) -> Option<Doc> {
        // Calls and parentheses own their first possible break, so their opening
        // head stays beside the prefix. Other expressions may break before the
        // entire expression.
        let stays_with_prefix = matches!(expr, Expr::FuncCall(_) | Expr::ExprCall(_) | Expr::Parenthesized(_));
        let expr = self.expr(expr)?;
        Some(if stays_with_prefix {
            concat([space(), expr])
        } else {
            self.indent_if_broken(concat([soft_line(), expr]))
        })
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
        Some(group(concat([text(var?), space(), text(op), value])))
    }
}

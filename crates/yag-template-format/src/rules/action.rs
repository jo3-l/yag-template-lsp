//! Declarative document rules for template actions.

use yag_template_syntax::ast::{
    Action, ActionList, ActionOrText, AstNode, AstToken, ElseBranch, EndClause, Expr, IfAction, LeftDelim, RangeLoop,
    RightDelim, TemplateBlock, TemplateDefinition, TemplateInvocation, TryCatchAction, WhileLoop, WithAction,
};
use yag_template_syntax::{SyntaxKind, SyntaxNode};

use crate::lower::Formatter;
use crate::pretty::{Doc, concat, text, try_concat};

impl Formatter<'_> {
    /// Format an action atomically. A rule that cannot construct a complete
    /// document leaves the original typed action untouched.
    pub(super) fn action(&self, action: &Action) -> Doc {
        let compact = is_compact(action.syntax());
        self.try_action(action, compact)
            .unwrap_or_else(|| text(action.syntax().text().to_owned()))
            .group_if(compact)
    }

    fn try_action(&self, action: &Action, compact: bool) -> Option<Doc> {
        match action {
            Action::Comment(comment) => Some(text(comment.syntax().text().to_owned())),
            Action::TemplateDefinition(define) => self.template_definition(define, compact),
            Action::TemplateBlock(block) => self.template_block(block, compact),
            Action::TemplateInvocation(invocation) => self.template_invocation(invocation),
            Action::Return(return_) => self.clause(return_.delims()?, "return", return_.expr()),
            Action::If(if_) => self.if_action(if_, compact),
            Action::With(with) => self.with_action(with, compact),
            Action::Range(range) => self.range_action(range, compact),
            Action::While(while_) => self.while_action(while_, compact),
            Action::Break(break_) => self.clause(break_.delims()?, "break", None),
            Action::Continue(continue_) => self.clause(continue_.delims()?, "continue", None),
            Action::TryCatch(try_catch) => self.try_catch_action(try_catch, compact),
            Action::ExprAction(action) => Some(self.delimited(action.delims()?, self.expr(action.expr()?)?)),
        }
    }

    fn template_definition(&self, define: &TemplateDefinition, compact: bool) -> Option<Doc> {
        let clause = define.clause()?;
        let head = format!("define {}", clause.template_name()?.syntax().text());
        Some(concat([
            self.clause(clause.delims()?, &head, None)?,
            self.body(define.template_body()?, compact),
            self.end_clause(define.end_clause()?)?,
        ]))
    }

    fn template_block(&self, block: &TemplateBlock, compact: bool) -> Option<Doc> {
        let clause = block.clause()?;
        let head = format!("block {}", clause.template_name()?.syntax().text());
        Some(concat([
            self.clause(clause.delims()?, &head, clause.context_data())?,
            self.body(block.template_body()?, compact),
            self.end_clause(block.end_clause()?)?,
        ]))
    }

    fn template_invocation(&self, invocation: &TemplateInvocation) -> Option<Doc> {
        let head = format!("template {}", invocation.template_name()?.syntax().text());
        self.clause(invocation.delims()?, &head, invocation.context_data())
    }

    fn if_action(&self, if_: &IfAction, compact: bool) -> Option<Doc> {
        let clause = if_.clause()?;
        Some(concat([
            self.clause(clause.delims()?, "if", clause.condition())?,
            self.body(if_.body()?, compact),
            self.else_branches(if_.else_branches(), compact)?,
            self.end_clause(if_.end_clause()?)?,
        ]))
    }

    fn with_action(&self, with: &WithAction, compact: bool) -> Option<Doc> {
        let clause = with.clause()?;
        Some(concat([
            self.clause(clause.delims()?, "with", clause.condition())?,
            self.body(with.body()?, compact),
            self.else_branches(with.else_branches(), compact)?,
            self.end_clause(with.end_clause()?)?,
        ]))
    }

    fn range_action(&self, range: &RangeLoop, compact: bool) -> Option<Doc> {
        let clause = range.clause()?;
        let variables = clause.iteration_vars().map(|variable| variable.name().to_owned());
        let variables = variables.collect::<Vec<_>>().join(", ");
        let head = if clause.declares_vars() {
            format!("range {variables} :=")
        } else if clause.assigns_vars() {
            format!("range {variables} =")
        } else {
            "range".to_owned()
        };
        Some(concat([
            self.clause(clause.delims()?, &head, clause.expr())?,
            self.body(range.body()?, compact),
            self.else_branches(range.else_branch(), compact)?,
            self.end_clause(range.end_clause()?)?,
        ]))
    }

    fn while_action(&self, while_: &WhileLoop, compact: bool) -> Option<Doc> {
        let clause = while_.clause()?;
        Some(concat([
            self.clause(clause.delims()?, "while", clause.condition())?,
            self.body(while_.body()?, compact),
            self.else_branches(while_.else_branch(), compact)?,
            self.end_clause(while_.end_clause()?)?,
        ]))
    }

    fn try_catch_action(&self, try_catch: &TryCatchAction, compact: bool) -> Option<Doc> {
        Some(concat([
            self.clause(try_catch.try_clause()?.delims()?, "try", None)?,
            self.body(try_catch.try_body()?, compact),
            self.clause(try_catch.catch_clause()?.delims()?, "catch", None)?,
            self.body(try_catch.catch_body()?, compact),
            self.end_clause(try_catch.end_clause()?)?,
        ]))
    }

    fn else_branches(&self, branches: impl IntoIterator<Item = ElseBranch>, compact: bool) -> Option<Doc> {
        try_concat(branches.into_iter().map(|branch| {
            let clause = branch.clause()?;
            let condition = clause.condition();
            let head = if condition.is_some() { "else if" } else { "else" };
            Some(concat([
                self.clause(clause.delims()?, head, condition)?,
                self.body(branch.body()?, compact),
            ]))
        }))
    }

    fn end_clause(&self, end: EndClause) -> Option<Doc> {
        self.clause(end.delims()?, "end", None)
    }

    /// Format `head`, such as `if` or `define "name"`, and the expression that
    /// follows it, if any, between action delimiters.
    fn clause(&self, delims: (LeftDelim, RightDelim), head: &str, expr: Option<Expr>) -> Option<Doc> {
        let content = match expr {
            Some(expr) => concat([text(head), self.prefixed_expr(expr)?]),
            None => text(head),
        };
        Some(self.delimited(delims, content))
    }
}

/// Whether an action may be laid out on one line: it has no multiline comment,
/// each of its bodies is written on one line or has at most one action and no
/// literal text, and all actions in them are compact.
fn is_compact(action: &SyntaxNode) -> bool {
    if action.kind() == SyntaxKind::CommentAction {
        return !action.text().contains_char('\n');
    }
    action.children().all(|child| {
        if ElseBranch::can_cast(child.kind()) {
            is_compact(&child)
        } else if let Some(body) = ActionList::cast(child.clone()) {
            is_compact_body(&body)
        } else {
            true
        }
    })
}

fn is_compact_body(body: &ActionList) -> bool {
    let has_literal_text = body.actions_with_text().any(|element| match element {
        ActionOrText::Text(text) => !text.get().trim().is_empty(),
        ActionOrText::Action(_) => false,
    });
    let has_compact_shape = if has_literal_text {
        body.actions_with_text().all(|element| match element {
            ActionOrText::Text(text) => !text.get().contains('\n'),
            ActionOrText::Action(_) => true,
        })
    } else {
        body.actions().count() <= 1
    };
    has_compact_shape && body.actions().all(|action| is_compact(action.syntax()))
}

#[cfg(test)]
mod tests {
    use yag_template_syntax::SyntaxNode;
    use yag_template_syntax::ast::{AstNode, Root};

    use super::is_compact;

    fn compact(source: &str) -> bool {
        let parsed = yag_template_syntax::parser::parse(source);
        assert!(parsed.errors.is_empty(), "source did not parse: {:?}", parsed.errors);
        let root = Root::cast(SyntaxNode::new_root(parsed.root)).unwrap();
        is_compact(root.actions().next().unwrap().syntax())
    }

    #[test]
    fn compound_compactness_follows_direct_body_actions_recursively() {
        assert!(compact("{{if .Enabled}} {{ $name := .Name }} {{end}}"));
        assert!(!compact(
            "{{if .Enabled}} {{ $name := .Name }} {{ $value := .Value }} {{end}}"
        ));
        assert!(compact(
            "{{if .Enabled}} {{ $name := .Name }} {{else}} {{ $value := .Value }} {{end}}"
        ));
        assert!(!compact(
            "{{range .Items}}{{if .Enabled}}{{ $name := .Name}}{{ $value := .Value}}{{end}}{{end}}"
        ));
    }
}
